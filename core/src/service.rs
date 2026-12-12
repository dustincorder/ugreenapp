use anyhow::{Result, anyhow};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::sync::atomic::AtomicBool;

use crate::catalog::{
    DEFAULT_RFCOMM_CHANNEL, catalog_device_for_name, demo_devices, manual_device,
    resolve_device_selector,
};
use crate::device::{
    AdapterState, Device, DeviceOrigin, DeviceSnapshot, LogEntry, StateSnapshot,
    apply_response_to_device, apply_unsolicited_frame_to_device,
};
use crate::protocol::{
    AncDepth, AncMode, DecodedFrame, EqPreset, PromptLanguage, ProtocolCommand, ProtocolType,
    hex_decode, hex_encode,
};
use crate::transport::{
    DiscoveredBluetoothDevice, DiscoveryProbe, Transport, TransportTarget, UnsolicitedCallback,
    default_platform_backend_name, default_platform_transport, mock::MockTransport,
};

pub const MAX_LOGS: usize = 200;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ManualConnectOptions {
    pub mac_address: String,
    pub protocol: ProtocolType,
    pub rfcomm_channel: Option<u8>,
    pub name: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RawCommandResult {
    pub sent_hex: String,
    pub received_hex: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "event", content = "payload", rename_all = "snake_case")]
pub enum ServiceEvent {
    AdapterStateChanged(AdapterState),
    DeviceDiscovered(DeviceSnapshot),
    ConnectionChanged {
        connected: bool,
        active_device_id: Option<String>,
        device: Option<DeviceSnapshot>,
    },
    DataReceived {
        command: String,
        raw_hex: String,
        data: Value,
        ts: String,
    },
    LogEntry(LogEntry),
    StateUpdated(StateSnapshot),
}

pub type EventSink = Box<dyn Fn(ServiceEvent) + Send + Sync>;

pub struct DeviceService {
    devices: Vec<Device>,
    scanning: bool,
    connected: bool,
    demo_mode: bool,
    active_device_id: Option<String>,
    cached_adapter: AdapterState,
    logs: VecDeque<LogEntry>,
    transport: Box<dyn Transport>,
    event_sink: Option<EventSink>,
}

impl DeviceService {
    /// Constructs a `DeviceService` purely in memory with zero blocking Bluetooth/subprocess I/O.
    pub fn new() -> Self {
        let initial_adapter = AdapterState {
            available: true,
            powered: true,
            backend_name: default_platform_backend_name().to_string(),
            demo_mode: false,
            detail: None,
        };
        Self::with_transport_and_adapter(default_platform_transport(), false, initial_adapter)
    }

    pub fn new_demo() -> Self {
        let transport = MockTransport::new();
        let adapter = transport.adapter_state();
        let mut svc = Self::with_transport_and_adapter(Box::new(transport), true, adapter);
        svc.devices = demo_devices();
        svc
    }

    pub fn with_transport(transport: Box<dyn Transport>, demo_mode: bool) -> Self {
        let adapter = transport.adapter_state();
        Self::with_transport_and_adapter(transport, demo_mode, adapter)
    }

    fn with_transport_and_adapter(
        transport: Box<dyn Transport>,
        demo_mode: bool,
        cached_adapter: AdapterState,
    ) -> Self {
        Self {
            devices: Vec::new(),
            scanning: false,
            connected: false,
            demo_mode,
            active_device_id: None,
            cached_adapter,
            logs: VecDeque::with_capacity(MAX_LOGS),
            transport,
            event_sink: None,
        }
    }

    pub fn set_event_sink(&mut self, sink: EventSink) {
        self.event_sink = Some(sink);
    }

    pub fn is_demo_mode(&self) -> bool {
        self.demo_mode
    }

    pub fn is_scanning(&self) -> bool {
        self.scanning
    }

    pub fn set_demo_mode(&mut self, enabled: bool) -> StateSnapshot {
        if self.demo_mode == enabled {
            return self.snapshot();
        }
        self.transport.stop_session();
        self.demo_mode = enabled;
        self.active_device_id = None;
        self.connected = false;
        self.scanning = false;

        if enabled {
            let mock = MockTransport::new();
            self.cached_adapter = mock.adapter_state();
            self.transport = Box::new(mock);
            self.devices = demo_devices();
            self.log(
                "info",
                "demo_mode_enabled",
                json!({ "devices": self.devices.len() }),
            );
        } else {
            self.transport = default_platform_transport();
            self.cached_adapter = AdapterState {
                available: true,
                powered: true,
                backend_name: default_platform_backend_name().to_string(),
                demo_mode: false,
                detail: None,
            };
            self.devices.clear();
            self.log("info", "demo_mode_disabled", json!({}));
        }

        self.emit(ServiceEvent::AdapterStateChanged(self.cached_adapter.clone()));
        self.emit_connection_changed();
        let snap = self.snapshot();
        self.emit(ServiceEvent::StateUpdated(snap.clone()));
        snap
    }

    pub fn adapter_state(&self) -> AdapterState {
        self.cached_adapter.clone()
    }

    pub fn devices(&self) -> &[Device] {
        &self.devices
    }

    pub fn active_device(&self) -> Option<&Device> {
        self.active_device_id
            .as_ref()
            .and_then(|id| self.devices.iter().find(|d| d.id == *id))
    }

    pub fn active_device_id(&self) -> Option<&str> {
        self.active_device_id.as_deref()
    }

    pub fn is_connected(&self) -> bool {
        self.connected
    }

    pub fn all_logs(&self) -> Vec<LogEntry> {
        self.logs.iter().cloned().collect()
    }

    pub fn clear_logs(&mut self) {
        self.logs.clear();
        let snap = self.snapshot();
        self.emit(ServiceEvent::StateUpdated(snap));
    }

    /// Marks scanning active and returns a lock-free `DiscoveryProbe` so callers (such as Tauri)
    /// can execute Bluetooth discovery completely outside `Mutex<DeviceService>`.
    pub fn begin_scan(&mut self) -> (bool, Box<dyn DiscoveryProbe>) {
        self.scanning = true;
        let snap = self.snapshot();
        self.emit(ServiceEvent::StateUpdated(snap));
        (self.demo_mode, self.transport.discovery_probe())
    }

    /// Merges results from an external `DiscoveryProbe` run and clears `scanning`.
    /// Never invokes `sdptool` during scans; UGREEN models are matched immediately by name.
    pub fn finish_scan(
        &mut self,
        adapter: AdapterState,
        discovered: Result<Vec<DiscoveredBluetoothDevice>>,
    ) -> Result<StateSnapshot> {
        self.cached_adapter = adapter.clone();
        self.scanning = false;
        self.emit(ServiceEvent::AdapterStateChanged(adapter));

        match discovered {
            Ok(raw_discovered) => {
                if self.demo_mode {
                    if self.devices.is_empty() {
                        self.devices = demo_devices();
                    }
                } else {
                    self.merge_discovered_devices(raw_discovered);
                }

                self.log(
                    "info",
                    "scan_complete",
                    json!({ "count": self.devices.len() }),
                );
                for device in &self.devices {
                    let is_active = self.active_device_id.as_deref() == Some(device.id.as_str());
                    self.emit(ServiceEvent::DeviceDiscovered(device.snapshot(is_active)));
                }
                let snap = self.snapshot();
                self.emit(ServiceEvent::StateUpdated(snap.clone()));
                Ok(snap)
            }
            Err(err) => {
                self.log("error", "scan_failed", json!({ "error": err.to_string() }));
                let snap = self.snapshot();
                self.emit(ServiceEvent::StateUpdated(snap));
                Err(err)
            }
        }
    }

    /// Synchronous scan helper used by the CLI and unit tests. Always resets `scanning = false`.
    pub fn scan_start(&mut self) -> Result<StateSnapshot> {
        let (_, probe) = self.begin_scan();
        let cancel = AtomicBool::new(false);
        let adapter = probe.adapter_state(&cancel);
        let discovered = probe.discover_devices(&cancel);
        self.finish_scan(adapter, discovered)
    }

    pub fn scan_stop(&mut self) -> StateSnapshot {
        self.scanning = false;
        self.log("info", "scan_stop", json!({}));
        let snap = self.snapshot();
        self.emit(ServiceEvent::StateUpdated(snap.clone()));
        snap
    }

    pub fn refresh_devices(&mut self) -> Result<usize> {
        if self.demo_mode {
            if self.devices.is_empty() {
                self.devices = demo_devices();
            }
            return Ok(self.devices.len());
        }

        let cancel = AtomicBool::new(false);
        let probe = self.transport.discovery_probe();
        self.cached_adapter = probe.adapter_state(&cancel);
        let raw_discovered = probe.discover_devices(&cancel)?;
        self.merge_discovered_devices(raw_discovered);
        Ok(self.devices.len())
    }

    fn merge_discovered_devices(&mut self, raw_discovered: Vec<DiscoveredBluetoothDevice>) {
        let existing_by_id: Vec<Device> = self.devices.clone();
        let mut merged: Vec<Device> = Vec::new();

        for item in raw_discovered {
            // Filter by UGREEN name FIRST — never run blocking SDP queries during scan.
            if let Some(mut cataloged) = catalog_device_for_name(
                &item.name,
                &item.mac_address,
                None,
                item.connected_in_os,
            ) {
                if let Some(prev) = existing_by_id
                    .iter()
                    .find(|d| d.mac_address.eq_ignore_ascii_case(&cataloged.mac_address))
                {
                    let mut preserved = prev.clone();
                    preserved.device_name = cataloged.device_name;
                    preserved.connected_in_os = item.connected_in_os;
                    cataloged = preserved;
                }
                merged.push(cataloged);
            }
        }

        for prev in existing_by_id {
            if prev.origin == DeviceOrigin::Manual
                && !merged
                    .iter()
                    .any(|d| d.mac_address.eq_ignore_ascii_case(&prev.mac_address))
            {
                merged.push(prev);
            }
        }

        merged.sort_by(|a, b| {
            b.connected_in_os
                .cmp(&a.connected_in_os)
                .then_with(|| a.device_name.cmp(&b.device_name))
        });
        self.devices = merged;

        if let Some(active_id) = &self.active_device_id
            && !self.devices.iter().any(|d| &d.id == active_id)
        {
            self.transport.stop_session();
            self.active_device_id = None;
            self.connected = false;
        }
    }

    pub fn connect(&mut self, selector: &str) -> Result<DeviceSnapshot> {
        let device_id = resolve_device_selector(&self.devices, selector)?.id.clone();
        self.transport.stop_session();
        self.active_device_id = Some(device_id.clone());
        self.connected = true;
        self.log("info", "connect", json!({ "deviceId": device_id }));
        self.emit_connection_changed();
        let snap = self.snapshot();
        self.emit(ServiceEvent::StateUpdated(snap));
        Ok(self
            .active_device()
            .expect("active device must exist")
            .snapshot(true))
    }

    pub fn connect_manual(&mut self, options: ManualConnectOptions) -> Result<DeviceSnapshot> {
        self.transport.stop_session();
        let channel = options.rfcomm_channel.unwrap_or(DEFAULT_RFCOMM_CHANNEL);
        let mut device = manual_device(
            &options.mac_address,
            options.protocol,
            Some(channel),
            options.name.as_deref(),
        )?;
        device.rfcomm_channel_overridden = options.rfcomm_channel.is_some();

        let device_id = device.id.clone();
        if let Some(existing) = self
            .devices
            .iter_mut()
            .find(|d| d.mac_address.eq_ignore_ascii_case(&device.mac_address))
        {
            existing.protocol_type = device.protocol_type;
            existing.rfcomm_channel = device.rfcomm_channel;
            existing.rfcomm_channel_overridden = device.rfcomm_channel_overridden;
            if let Some(custom_name) = options
                .name
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                existing.device_name = custom_name.to_string();
            }
        } else {
            self.devices.push(device);
        }

        self.active_device_id = Some(device_id.clone());
        self.connected = true;
        self.log(
            "info",
            "connect_manual",
            json!({
                "deviceId": device_id,
                "protocol": options.protocol.name(),
                "rfcommChannel": channel,
            }),
        );
        self.emit_connection_changed();
        let snap = self.snapshot();
        self.emit(ServiceEvent::StateUpdated(snap));
        Ok(self
            .active_device()
            .expect("active manual device must exist")
            .snapshot(true))
    }

    /// Starts a persistent RFCOMM listener for the active device so unsolicited hardware button
    /// notifications (`0x85 0x86 0x87`) are delivered in real time.
    pub fn start_live_session(&mut self, on_unsolicited: UnsolicitedCallback) {
        let Some(device) = self.active_device() else {
            return;
        };
        if self.demo_mode || device.protocol_type == ProtocolType::Ug3 {
            return;
        }
        let target = TransportTarget {
            mac_address: device.mac_address.clone(),
            protocol: device.protocol_type,
            rfcomm_channel: device.rfcomm_channel,
            channel_overridden: device.rfcomm_channel_overridden,
        };
        self.transport.start_session(target, on_unsolicited);
    }

    pub fn stop_live_session(&mut self) {
        self.transport.stop_session();
    }

    /// Applies an unsolicited hardware frame pushed by the active headset (such as pressing the
    /// physical ANC/Listening Mode button on HiTune Max5c) and emits live UI updates.
    pub fn apply_unsolicited_frame(&mut self, device_id: &str, frame: DecodedFrame) -> bool {
        if self.active_device_id.as_deref() != Some(device_id) {
            return false;
        }
        let Some(device) = self.devices.iter_mut().find(|d| d.id == device_id) else {
            return false;
        };

        let delta = apply_unsolicited_frame_to_device(device, &frame);
        let raw_hex = hex_encode(&frame.raw);
        let ts = Utc::now().to_rfc3339();
        self.log(
            "info",
            "hardware_notification",
            json!({
                "command": frame.command,
                "raw": raw_hex,
                "data": delta,
            }),
        );
        self.emit(ServiceEvent::DataReceived {
            command: frame.command,
            raw_hex,
            data: frame.data,
            ts,
        });
        let snap = self.snapshot();
        self.emit(ServiceEvent::StateUpdated(snap));
        true
    }

    pub fn disconnect(&mut self) -> StateSnapshot {
        self.transport.stop_session();
        let disconnected = self.active_device_id.take();
        self.connected = false;
        self.log("info", "disconnect", json!({ "deviceId": disconnected }));
        self.emit_connection_changed();
        let snap = self.snapshot();
        self.emit(ServiceEvent::StateUpdated(snap.clone()));
        snap
    }

    pub fn auto_select_if_single(&mut self) -> Result<Option<String>> {
        if self.active_device_id.is_some() {
            return Ok(None);
        }
        if self.devices.is_empty() {
            let _ = self.refresh_devices();
        }
        if self.devices.len() == 1 {
            let device = self.devices[0].clone();
            self.active_device_id = Some(device.id.clone());
            self.connected = true;
            self.log("info", "auto_connect", json!({ "deviceId": device.id }));
            return Ok(Some(device.device_name));
        }
        Ok(None)
    }

    pub fn send_command(&mut self, command: ProtocolCommand) -> Result<StateSnapshot> {
        let (protocol_type, target) = {
            let device = self.require_active_device()?;
            if device.protocol_type == ProtocolType::Ug3 {
                return Err(anyhow!(
                    "protocol UG3 is not yet supported for `{}`",
                    device.device_name
                ));
            }
            (
                device.protocol_type,
                TransportTarget {
                    mac_address: device.mac_address.clone(),
                    protocol: device.protocol_type,
                    rfcomm_channel: device.rfcomm_channel,
                    channel_overridden: device.rfcomm_channel_overridden,
                },
            )
        };

        let payload = command.payload(protocol_type);
        self.log(
            "info",
            "protocol_command",
            json!({
                "command": command.name(),
                "protocol": protocol_type.name(),
                "channel": target.rfcomm_channel,
                "payload": payload,
            }),
        );

        let response = match self.transport.send(&target, &command, &payload) {
            Ok(frame) => frame,
            Err(error) => {
                self.log(
                    "error",
                    "transport_error",
                    json!({
                        "command": command.name(),
                        "error": error.to_string(),
                    }),
                );
                let snap = self.snapshot();
                self.emit(ServiceEvent::StateUpdated(snap));
                return Err(anyhow!("transport failed: {error}"));
            }
        };

        let details = {
            let device = self.require_active_device_mut()?;
            apply_response_to_device(device, &command, &response)
        };

        let raw_hex = hex_encode(&response.raw);
        let ts = Utc::now().to_rfc3339();
        self.log(
            if response.success { "info" } else { "warn" },
            "protocol_response",
            json!({
                "command": response.command,
                "status": if response.success { "ok" } else { "error" },
                "raw": raw_hex,
                "data": response.data,
                "details": details,
            }),
        );
        self.emit(ServiceEvent::DataReceived {
            command: response.command,
            raw_hex,
            data: response.data,
            ts,
        });

        let snap = self.snapshot();
        self.emit(ServiceEvent::StateUpdated(snap.clone()));
        Ok(snap)
    }

    pub fn send_raw_hex(&mut self, hex_payload: &str) -> Result<RawCommandResult> {
        let bytes = hex_decode(hex_payload)?;
        let target = {
            let device = self.require_active_device()?;
            TransportTarget {
                mac_address: device.mac_address.clone(),
                protocol: device.protocol_type,
                rfcomm_channel: device.rfcomm_channel,
                channel_overridden: device.rfcomm_channel_overridden,
            }
        };

        let sent_hex = hex_encode(&bytes);
        self.log("info", "raw_send", json!({ "hex": sent_hex }));
        let received = self.transport.send_raw(&target, &bytes)?;
        let received_hex = hex_encode(&received);
        self.log("info", "raw_recv", json!({ "hex": received_hex }));

        let snap = self.snapshot();
        self.emit(ServiceEvent::StateUpdated(snap));
        Ok(RawCommandResult {
            sent_hex,
            received_hex,
        })
    }

    pub fn query_info(&mut self, include_max_packet_length: Option<bool>) -> Result<StateSnapshot> {
        self.send_command(ProtocolCommand::QueryInfo {
            include_max_packet_length,
        })
    }

    pub fn query_firmware(&mut self) -> Result<StateSnapshot> {
        self.send_command(ProtocolCommand::QueryFirmware)
    }

    pub fn set_anc_mode(&mut self, mode: AncMode, depth: Option<AncDepth>) -> Result<StateSnapshot> {
        self.send_command(ProtocolCommand::SetAnc { mode, depth })
    }

    pub fn set_eq_mode(&mut self, mode: EqPreset) -> Result<StateSnapshot> {
        self.send_command(ProtocolCommand::SetEq { mode })
    }

    pub fn set_prompt_language(&mut self, value: PromptLanguage) -> Result<StateSnapshot> {
        self.send_command(ProtocolCommand::SetPromptLanguage { value })
    }

    pub fn set_prompt_volume(&mut self, value: u8) -> Result<StateSnapshot> {
        if !(1..=15).contains(&value) {
            return Err(anyhow!(
                "prompt volume must be between 1 and 15 (got {value})"
            ));
        }
        self.send_command(ProtocolCommand::SetPromptVolume { value })
    }

    pub fn set_wear_detection(&mut self, enabled: bool) -> Result<StateSnapshot> {
        self.send_command(ProtocolCommand::SetWearDetection { enabled })
    }

    pub fn set_game_mode(&mut self, enabled: bool) -> Result<StateSnapshot> {
        self.send_command(ProtocolCommand::SetGameMode { enabled })
    }

    pub fn set_dual_connect(&mut self, enabled: bool) -> Result<StateSnapshot> {
        self.send_command(ProtocolCommand::SetDualConnect { enabled })
    }

    pub fn set_spatial_audio(&mut self, enabled: bool) -> Result<StateSnapshot> {
        self.send_command(ProtocolCommand::SetSpatialAudio { enabled })
    }

    pub fn set_high_quality(&mut self, enabled: bool) -> Result<StateSnapshot> {
        self.send_command(ProtocolCommand::SetHighQuality { enabled })
    }

    pub fn factory_reset(&mut self, confirmed: bool) -> Result<StateSnapshot> {
        if !confirmed {
            return Err(anyhow!(
                "factory-reset is destructive and requires explicit confirmation"
            ));
        }
        self.send_command(ProtocolCommand::FactoryReset)
    }

    pub fn snapshot(&self) -> StateSnapshot {
        let logs = self
            .logs
            .iter()
            .rev()
            .take(50)
            .cloned()
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();

        StateSnapshot {
            scanning: self.scanning,
            connected: self.connected,
            demo_mode: self.demo_mode,
            adapter: self.cached_adapter.clone(),
            discovered_devices: self
                .devices
                .iter()
                .map(|device| {
                    let connected = self.active_device_id.as_deref() == Some(device.id.as_str());
                    device.snapshot(connected)
                })
                .collect(),
            active_device: self.active_device().map(|d| d.snapshot(true)),
            logs,
        }
    }

    fn require_active_device(&self) -> Result<&Device> {
        let id = self
            .active_device_id
            .as_ref()
            .ok_or_else(|| anyhow!("No active device selected"))?;
        self.devices
            .iter()
            .find(|device| &device.id == id)
            .ok_or_else(|| anyhow!("Active device `{id}` is no longer available"))
    }

    fn require_active_device_mut(&mut self) -> Result<&mut Device> {
        let id = self
            .active_device_id
            .as_ref()
            .ok_or_else(|| anyhow!("No active device selected"))?;
        self.devices
            .iter_mut()
            .find(|device| &device.id == id)
            .ok_or_else(|| anyhow!("Active device `{id}` is no longer available"))
    }

    fn log(&mut self, level: &'static str, message: &'static str, details: Value) {
        if self.logs.len() >= MAX_LOGS {
            self.logs.pop_front();
        }
        let entry = LogEntry {
            ts: Utc::now().to_rfc3339(),
            level: level.to_string(),
            message: message.to_string(),
            details,
        };
        self.logs.push_back(entry.clone());
        self.emit(ServiceEvent::LogEntry(entry));
    }

    fn emit(&self, event: ServiceEvent) {
        if let Some(sink) = &self.event_sink {
            sink(event);
        }
    }

    fn emit_connection_changed(&self) {
        let device = self.active_device().map(|d| d.snapshot(true));
        self.emit(ServiceEvent::ConnectionChanged {
            connected: self.connected,
            active_device_id: self.active_device_id.clone(),
            device,
        });
    }
}

impl Default for DeviceService {
    fn default() -> Self {
        Self::new()
    }
}
