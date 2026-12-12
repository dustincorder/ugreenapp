use anyhow::{Result, anyhow};
use serde_json::Value;
use std::collections::{HashMap, VecDeque};
use std::io::{self, Read, Write};
use std::sync::{Arc, Mutex};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use crate::device::AdapterState;
use crate::protocol::{
    DecodedFrame, EqPreset, ProtocolCommand, ProtocolFacade, ProtocolType, UG1_CMD_DEVICE_STATE,
    UG1_CMD_DUAL_CONNECT, UG1_CMD_EQ, UG1_CMD_FACTORY_RESET, UG1_CMD_GAME_MODE,
    UG1_CMD_HIGH_QUALITY, UG1_CMD_NOISE_REDUCTION, UG1_CMD_PROMPT_LANG, UG1_CMD_SOUND_VOLUME,
    UG1_CMD_SPATIAL_AUDIO, UG1_CMD_VERSION, UG1_CMD_WEAR_DETECTION, UG2_MAGIC_ANC,
    UG2_MAGIC_DEVICE_INFO, UG2_MAGIC_EQ, UG2_MAGIC_FACTORY_RESET, UG2_MAGIC_PROMPT,
    UG2_TAG_ANC_DEPTH, UG2_TAG_ANC_TYPE, UG2_TAG_BATTERY, UG2_TAG_BOX_MAC, UG2_TAG_DEVICE_NAME,
    UG2_TAG_EQ, UG2_TAG_FIRMWARE_VERSION, UG2_TAG_IN_BOX, UG2_TAG_PROMPT_SOUND_INFO,
    UgProtocolFacade, build_ug1_response_frame, map_ug1_anc_depth_value, map_ug1_anc_mode_value,
    map_ug2_anc_depth_value, map_ug2_anc_mode_value, unwrap_rcsp_custom, wrap_rcsp_custom_response,
};
use crate::transport::{
    BluetoothBackend, DiscoveredBluetoothDevice, DiscoveryProbe, RfcommStream, Transport,
    TransportTarget,
};

#[derive(Clone, Debug)]
struct SimulatedRegisters {
    anc_ug1: u8,
    anc_ug2_mode: u8,
    anc_ug2_depth: u8,
    eq: u8,
    dual_link: bool,
    game_mode: bool,
    high_quality: bool,
    spatial_audio: bool,
    wear_detection: bool,
    prompt_lang: u8,
    prompt_vol: u8,
}

impl Default for SimulatedRegisters {
    fn default() -> Self {
        Self {
            anc_ug1: 161, // deep
            anc_ug2_mode: 1, // adaptive
            anc_ug2_depth: 1, // medium
            eq: EqPreset::Classic.protocol_value(),
            dual_link: true,
            game_mode: false,
            high_quality: false,
            spatial_audio: false,
            wear_detection: false,
            prompt_lang: 0, // English
            prompt_vol: 8,
        }
    }
}

/// Deterministic mock transport used exclusively for explicit Demo Mode.
/// Encodes and decodes real UG1/UG2 binary protocol frames through `UgProtocolFacade`.
pub struct MockTransport {
    facade: UgProtocolFacade,
    state_by_mac: HashMap<String, SimulatedRegisters>,
    seq: u8,
}

impl Default for MockTransport {
    fn default() -> Self {
        Self::new()
    }
}

impl MockTransport {
    pub fn new() -> Self {
        let mut state_by_mac = HashMap::new();
        state_by_mac.insert("02:00:00:00:01:01".to_string(), SimulatedRegisters::default());
        let h6 = SimulatedRegisters {
            eq: EqPreset::Bass.protocol_value(),
            prompt_vol: 6,
            ..SimulatedRegisters::default()
        };
        state_by_mac.insert("02:00:00:00:02:02".to_string(), h6);
        Self {
            facade: UgProtocolFacade::new(),
            state_by_mac,
            seq: 0,
        }
    }

    fn simulate_ug1(
        &mut self,
        mac: &str,
        command: &ProtocolCommand,
        payload: &Value,
    ) -> Result<Vec<u8>> {
        let regs = self.state_by_mac.entry(mac.to_uppercase()).or_default();
        let frame = match command {
            ProtocolCommand::QueryInfo { .. } => {
                let mut state_bytes = vec![0u8; 26];
                state_bytes[0] = 0xFF; // over-ear single battery reported in right slot
                state_bytes[1] = 86;
                state_bytes[2] = 0xFF;
                state_bytes[3] = regs.anc_ug1;
                state_bytes[4] = regs.eq;
                state_bytes[5] = u8::from(regs.dual_link);
                state_bytes[6] = u8::from(regs.game_mode);
                state_bytes[7] = u8::from(regs.high_quality);
                state_bytes[16] = regs.prompt_lang;
                state_bytes[19] = regs.prompt_vol;
                state_bytes[20] = u8::from(regs.spatial_audio);
                state_bytes[21] = u8::from(regs.wear_detection);
                build_ug1_response_frame(UG1_CMD_DEVICE_STATE, 1, &state_bytes)
            }
            ProtocolCommand::QueryFirmware => {
                build_ug1_response_frame(UG1_CMD_VERSION, 1, &[1, 2, 4, 0, 0, 0])
            }
            ProtocolCommand::SetAnc { mode, depth } => {
                let val = if let Some(d) = depth {
                    map_ug1_anc_depth_value(d.as_str())
                } else {
                    map_ug1_anc_mode_value(mode.as_str())
                };
                regs.anc_ug1 = val;
                build_ug1_response_frame(UG1_CMD_NOISE_REDUCTION, 1, &[val])
            }
            ProtocolCommand::SetEq { mode } => {
                regs.eq = mode.protocol_value();
                build_ug1_response_frame(UG1_CMD_EQ, 1, &[regs.eq])
            }
            ProtocolCommand::SetPromptLanguage { value } => {
                regs.prompt_lang = value.protocol_value();
                build_ug1_response_frame(UG1_CMD_PROMPT_LANG, 1, &[regs.prompt_lang])
            }
            ProtocolCommand::SetPromptVolume { value } => {
                regs.prompt_vol = *value;
                build_ug1_response_frame(UG1_CMD_SOUND_VOLUME, 1, &[regs.prompt_vol])
            }
            ProtocolCommand::SetWearDetection { enabled } => {
                regs.wear_detection = *enabled;
                build_ug1_response_frame(UG1_CMD_WEAR_DETECTION, 1, &[u8::from(*enabled)])
            }
            ProtocolCommand::SetGameMode { enabled } => {
                regs.game_mode = *enabled;
                if *enabled {
                    regs.high_quality = false;
                }
                build_ug1_response_frame(UG1_CMD_GAME_MODE, 1, &[u8::from(*enabled)])
            }
            ProtocolCommand::SetDualConnect { enabled } => {
                regs.dual_link = *enabled;
                if *enabled {
                    regs.high_quality = false;
                }
                build_ug1_response_frame(UG1_CMD_DUAL_CONNECT, 1, &[u8::from(*enabled)])
            }
            ProtocolCommand::SetSpatialAudio { enabled } => {
                regs.spatial_audio = *enabled;
                build_ug1_response_frame(UG1_CMD_SPATIAL_AUDIO, 1, &[u8::from(*enabled)])
            }
            ProtocolCommand::SetHighQuality { enabled } => {
                regs.high_quality = *enabled;
                if *enabled {
                    regs.dual_link = false;
                    regs.game_mode = false;
                }
                build_ug1_response_frame(UG1_CMD_HIGH_QUALITY, 1, &[u8::from(*enabled)])
            }
            ProtocolCommand::FactoryReset => {
                *regs = SimulatedRegisters {
                    anc_ug1: 208,
                    eq: EqPreset::Classic.protocol_value(),
                    dual_link: false,
                    game_mode: false,
                    high_quality: false,
                    spatial_audio: false,
                    wear_detection: false,
                    prompt_lang: 0,
                    prompt_vol: 8,
                    ..SimulatedRegisters::default()
                };
                build_ug1_response_frame(UG1_CMD_FACTORY_RESET, 1, &[1])
            }
        };
        let _ = payload;
        Ok(frame)
    }

    fn simulate_ug2(
        &mut self,
        mac: &str,
        command: &ProtocolCommand,
        seq: u8,
    ) -> Result<Vec<u8>> {
        let regs = self.state_by_mac.entry(mac.to_uppercase()).or_default();
        let (cmd_id, body): (u8, Vec<u8>) = match command {
            ProtocolCommand::QueryInfo { .. } => {
                let mut tlv = Vec::new();
                // Battery L=78, R=82, Box=94
                tlv.extend_from_slice(&[UG2_TAG_BATTERY, 3, 78, 82, 94]);
                // FW "2.0.3"
                tlv.extend_from_slice(&[UG2_TAG_FIRMWARE_VERSION, 5]);
                tlv.extend_from_slice(b"2.0.3");
                // Device name
                let name = b"UGREEN HiTune H6 Pro";
                tlv.push(UG2_TAG_DEVICE_NAME);
                tlv.push(name.len() as u8);
                tlv.extend_from_slice(name);
                // EQ
                tlv.extend_from_slice(&[UG2_TAG_EQ, 1, regs.eq]);
                // Prompt sound info
                tlv.extend_from_slice(&[UG2_TAG_PROMPT_SOUND_INFO, 2, regs.prompt_lang, regs.prompt_vol]);
                // ANC mode & depth
                tlv.extend_from_slice(&[UG2_TAG_ANC_TYPE, 1, regs.anc_ug2_mode]);
                tlv.extend_from_slice(&[UG2_TAG_ANC_DEPTH, 1, regs.anc_ug2_depth]);
                // Box MAC (must NOT overwrite device MAC!)
                tlv.extend_from_slice(&[UG2_TAG_BOX_MAC, 6, 0x02, 0x00, 0x00, 0x00, 0x02, 0xFF]);
                // inBox = false
                tlv.extend_from_slice(&[UG2_TAG_IN_BOX, 1, 0]);
                (UG2_MAGIC_DEVICE_INFO, tlv)
            }
            ProtocolCommand::QueryFirmware => {
                let mut tlv = Vec::new();
                tlv.extend_from_slice(&[UG2_TAG_FIRMWARE_VERSION, 5]);
                tlv.extend_from_slice(b"2.0.3");
                (UG2_MAGIC_DEVICE_INFO, tlv)
            }
            ProtocolCommand::SetAnc { mode, depth } => {
                if let Some(d) = depth {
                    let mapped = map_ug2_anc_depth_value(d.as_str());
                    regs.anc_ug2_mode = 1;
                    regs.anc_ug2_depth = mapped;
                    (UG2_MAGIC_ANC, vec![2, mapped, 0])
                } else {
                    let mapped = map_ug2_anc_mode_value(mode.as_str());
                    regs.anc_ug2_mode = mapped;
                    (UG2_MAGIC_ANC, vec![1, mapped, 0])
                }
            }
            ProtocolCommand::SetEq { mode } => {
                regs.eq = mode.protocol_value();
                (UG2_MAGIC_EQ, vec![regs.eq, 0])
            }
            ProtocolCommand::SetPromptLanguage { value } => {
                regs.prompt_lang = value.protocol_value();
                (UG2_MAGIC_PROMPT, vec![1, regs.prompt_lang, 0])
            }
            ProtocolCommand::SetPromptVolume { value } => {
                regs.prompt_vol = *value;
                (UG2_MAGIC_PROMPT, vec![2, regs.prompt_vol, 0])
            }
            ProtocolCommand::FactoryReset => {
                regs.anc_ug2_mode = 0;
                regs.eq = EqPreset::Classic.protocol_value();
                regs.prompt_lang = 0;
                regs.prompt_vol = 8;
                (UG2_MAGIC_FACTORY_RESET, vec![0])
            }
            _ => {
                return Err(anyhow!(
                    "UG2 command `{}` is not implemented yet",
                    command.name()
                ));
            }
        };

        let mut inner = vec![cmd_id, 0, 0, body.len() as u8];
        inner.extend_from_slice(&body);
        Ok(wrap_rcsp_custom_response(&inner, seq, 0))
    }
}

struct StaticDiscoveryProbe {
    adapter: AdapterState,
    devices: Result<Vec<DiscoveredBluetoothDevice>, String>,
}

impl DiscoveryProbe for StaticDiscoveryProbe {
    fn adapter_state(&self, _cancel: &AtomicBool) -> AdapterState {
        self.adapter.clone()
    }

    fn discover_devices(&self, _cancel: &AtomicBool) -> Result<Vec<DiscoveredBluetoothDevice>> {
        match &self.devices {
            Ok(list) => Ok(list.clone()),
            Err(err) => Err(anyhow!("{err}")),
        }
    }
}

impl Transport for MockTransport {
    fn adapter_state(&self) -> AdapterState {
        AdapterState {
            available: true,
            powered: true,
            backend_name: "Demo Simulator".to_string(),
            demo_mode: true,
            detail: Some("Explicit Demo Mode active — simulated UG1/UG2 binary frames".to_string()),
        }
    }

    fn discovery_probe(&self) -> Box<dyn DiscoveryProbe> {
        Box::new(StaticDiscoveryProbe {
            adapter: self.adapter_state(),
            devices: self.discover_devices().map_err(|e| e.to_string()),
        })
    }

    fn discover_devices(&self) -> Result<Vec<DiscoveredBluetoothDevice>> {
        Ok(vec![
            DiscoveredBluetoothDevice {
                mac_address: "02:00:00:00:01:01".to_string(),
                name: "UGREEN HiTune Max5c".to_string(),
                connected_in_os: true,
                paired: true,
            },
            DiscoveredBluetoothDevice {
                mac_address: "02:00:00:00:02:02".to_string(),
                name: "UGREEN HiTune H6 Pro".to_string(),
                connected_in_os: true,
                paired: true,
            },
            DiscoveredBluetoothDevice {
                mac_address: "02:00:00:00:03:03".to_string(),
                name: "UGREEN HiTune Max6".to_string(),
                connected_in_os: true,
                paired: true,
            },
        ])
    }

    fn lookup_rfcomm_channel(&self, _mac_address: &str) -> Result<Option<u8>> {
        Ok(Some(1))
    }

    fn send(
        &mut self,
        target: &TransportTarget,
        command: &ProtocolCommand,
        payload: &Value,
    ) -> Result<DecodedFrame> {
        let seq = self.seq;
        self.seq = self.seq.wrapping_add(1) % 16;
        // Validate encoding path with real UgProtocolFacade first!
        let _encoded = self
            .facade
            .encode_inner(target.protocol, command, payload, seq)?;

        match target.protocol {
            ProtocolType::Ug1 => {
                let raw = self.simulate_ug1(&target.mac_address, command, payload)?;
                let mut decoded = self.facade.decode_inner(ProtocolType::Ug1, &raw)?;
                decoded.raw = raw;
                Ok(decoded)
            }
            ProtocolType::Ug2 => {
                let rcsp_raw = self.simulate_ug2(&target.mac_address, command, seq)?;
                let inner = unwrap_rcsp_custom(&rcsp_raw)?;
                let mut decoded = self.facade.decode_inner(ProtocolType::Ug2, &inner)?;
                decoded.raw = rcsp_raw;
                Ok(decoded)
            }
            ProtocolType::Ug3 => Err(anyhow!("protocol UG3 is not implemented yet")),
        }
    }

    fn send_raw(&mut self, _target: &TransportTarget, bytes: &[u8]) -> Result<Vec<u8>> {
        // Echo back a synthetic UG1 OK ack in demo mode for raw inspector testing.
        Ok(build_ug1_response_frame(
            bytes.get(3).copied().unwrap_or(4),
            1,
            &[0],
        ))
    }
}

pub struct UnavailableTransport {
    reason: String,
}

impl UnavailableTransport {
    pub fn new(reason: impl Into<String>) -> Self {
        Self {
            reason: reason.into(),
        }
    }
}

impl Transport for UnavailableTransport {
    fn adapter_state(&self) -> AdapterState {
        AdapterState {
            available: false,
            powered: false,
            backend_name: "Unavailable".to_string(),
            demo_mode: false,
            detail: Some(self.reason.clone()),
        }
    }

    fn discovery_probe(&self) -> Box<dyn DiscoveryProbe> {
        Box::new(StaticDiscoveryProbe {
            adapter: self.adapter_state(),
            devices: Err(self.reason.clone()),
        })
    }

    fn discover_devices(&self) -> Result<Vec<DiscoveredBluetoothDevice>> {
        Err(anyhow!("{}", self.reason))
    }

    fn lookup_rfcomm_channel(&self, _mac_address: &str) -> Result<Option<u8>> {
        Ok(None)
    }

    fn send(
        &mut self,
        _target: &TransportTarget,
        _command: &ProtocolCommand,
        _payload: &Value,
    ) -> Result<DecodedFrame> {
        Err(anyhow!("{}", self.reason))
    }

    fn send_raw(&mut self, _target: &TransportTarget, _bytes: &[u8]) -> Result<Vec<u8>> {
        Err(anyhow!("{}", self.reason))
    }
}

type ResponderFn = Box<dyn FnMut(&[u8]) -> Option<Vec<u8>> + Send>;

/// In-memory `BluetoothBackend` for deterministic transport/framing/push unit tests.
pub struct ScriptedBluetoothBackend {
    responder: Arc<Mutex<ResponderFn>>,
    written: Arc<Mutex<Vec<Vec<u8>>>>,
    injected_rx: Arc<Mutex<VecDeque<u8>>>,
    devices: Vec<DiscoveredBluetoothDevice>,
    sdp_channel: Option<u8>,
}

impl ScriptedBluetoothBackend {
    pub fn new<F>(responder: F) -> (Self, Arc<Mutex<Vec<Vec<u8>>>>)
    where
        F: FnMut(&[u8]) -> Option<Vec<u8>> + Send + 'static,
    {
        let written = Arc::new(Mutex::new(Vec::new()));
        let injected_rx = Arc::new(Mutex::new(VecDeque::new()));
        let backend = Self {
            responder: Arc::new(Mutex::new(Box::new(responder))),
            written: Arc::clone(&written),
            injected_rx,
            devices: Vec::new(),
            sdp_channel: Some(1),
        };
        (backend, written)
    }

    pub fn push_handle(&self) -> Arc<Mutex<VecDeque<u8>>> {
        Arc::clone(&self.injected_rx)
    }

    pub fn with_devices(mut self, devices: Vec<DiscoveredBluetoothDevice>) -> Self {
        self.devices = devices;
        self
    }

    pub fn with_sdp_channel(mut self, channel: Option<u8>) -> Self {
        self.sdp_channel = channel;
        self
    }
}

impl BluetoothBackend for ScriptedBluetoothBackend {
    fn adapter_state(&self) -> AdapterState {
        AdapterState {
            available: true,
            powered: true,
            backend_name: "Scripted Test Backend".to_string(),
            demo_mode: false,
            detail: None,
        }
    }

    fn discover_devices(&self) -> Result<Vec<DiscoveredBluetoothDevice>> {
        Ok(self.devices.clone())
    }

    fn discovery_probe(&self) -> Box<dyn DiscoveryProbe> {
        Box::new(StaticDiscoveryProbe {
            adapter: self.adapter_state(),
            devices: Ok(self.devices.clone()),
        })
    }

    fn lookup_rfcomm_channel(&self, _mac_address: &str) -> Result<Option<u8>> {
        Ok(self.sdp_channel)
    }

    fn open_rfcomm(
        &self,
        _mac_address: &str,
        _channel: u8,
        _timeout: Duration,
    ) -> Result<Box<dyn RfcommStream>> {
        Ok(Box::new(ScriptedStream {
            responder: Arc::clone(&self.responder),
            written: Arc::clone(&self.written),
            rx: Arc::clone(&self.injected_rx),
        }))
    }
}

struct ScriptedStream {
    responder: Arc<Mutex<ResponderFn>>,
    written: Arc<Mutex<Vec<Vec<u8>>>>,
    rx: Arc<Mutex<VecDeque<u8>>>,
}

impl Write for ScriptedStream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.written.lock().unwrap().push(buf.to_vec());
        if let Some(reply) = (self.responder.lock().unwrap())(buf) {
            self.rx.lock().unwrap().extend(reply);
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Read for ScriptedStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let mut rx = self.rx.lock().unwrap();
        if rx.is_empty() {
            return Err(io::Error::new(io::ErrorKind::TimedOut, "no scripted data"));
        }
        let mut count = 0;
        while count < buf.len() {
            if let Some(byte) = rx.pop_front() {
                buf[count] = byte;
                count += 1;
            } else {
                break;
            }
        }
        Ok(count)
    }
}

impl RfcommStream for ScriptedStream {
    fn read_with_timeout(&mut self, buf: &mut [u8], timeout: Duration) -> io::Result<usize> {
        match self.read(buf) {
            Ok(n) => Ok(n),
            Err(err) if err.kind() == io::ErrorKind::TimedOut => {
                std::thread::sleep(timeout.min(Duration::from_millis(15)));
                self.read(buf)
            }
            Err(err) => Err(err),
        }
    }
}
