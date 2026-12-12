use anyhow::{Context, Result, anyhow};
use serde_json::Value;
use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use crate::device::AdapterState;
use crate::protocol::{
    DecodedFrame, ProtocolCommand, ProtocolFacade, ProtocolType, UgProtocolFacade,
    extract_next_ug1_frame, find_complete_rcsp_frame, find_complete_ug1_frame,
    find_complete_ug2_direct_frame, hex_encode, is_ug1_hardware_frame, unwrap_rcsp_custom,
    wrap_rcsp_custom,
};

#[cfg(target_os = "linux")]
pub mod linux;
pub mod mock;
pub mod session;
#[cfg(target_os = "windows")]
pub mod windows;

use session::PersistentSession;

pub type UnsolicitedCallback = Arc<dyn Fn(DecodedFrame) + Send + Sync>;

#[derive(Clone, Debug)]
pub struct TransportTarget {
    pub mac_address: String,
    pub protocol: ProtocolType,
    pub rfcomm_channel: u8,
    pub channel_overridden: bool,
}

#[derive(Clone, Debug)]
pub struct DiscoveredBluetoothDevice {
    pub mac_address: String,
    pub name: String,
    pub connected_in_os: bool,
    pub paired: bool,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum FramingMode {
    Direct,
    Rcsp,
}

pub trait RfcommStream: Read + Write + Send {
    fn read_with_timeout(&mut self, buf: &mut [u8], timeout: Duration) -> io::Result<usize>;
}

/// Lightweight, lock-free discovery handle that can execute Bluetooth enumeration outside
/// `Mutex<DeviceService>` and be cancelled immediately via `AtomicBool`.
pub trait DiscoveryProbe: Send {
    fn adapter_state(&self, cancel: &AtomicBool) -> AdapterState;
    fn discover_devices(&self, cancel: &AtomicBool) -> Result<Vec<DiscoveredBluetoothDevice>>;
}

pub trait BluetoothBackend: Send + Sync {
    fn adapter_state(&self) -> AdapterState;
    fn discover_devices(&self) -> Result<Vec<DiscoveredBluetoothDevice>>;
    fn discover_devices_cancellable(
        &self,
        _cancel: &AtomicBool,
    ) -> Result<Vec<DiscoveredBluetoothDevice>> {
        self.discover_devices()
    }
    fn discovery_probe(&self) -> Box<dyn DiscoveryProbe>;
    fn lookup_rfcomm_channel(&self, mac_address: &str) -> Result<Option<u8>>;
    fn open_rfcomm(
        &self,
        mac_address: &str,
        channel: u8,
        timeout: Duration,
    ) -> Result<Box<dyn RfcommStream>>;
}

pub trait Transport: Send {
    fn adapter_state(&self) -> AdapterState;
    fn discovery_probe(&self) -> Box<dyn DiscoveryProbe>;
    fn discover_devices(&self) -> Result<Vec<DiscoveredBluetoothDevice>>;
    fn lookup_rfcomm_channel(&self, mac_address: &str) -> Result<Option<u8>>;
    fn send(
        &mut self,
        target: &TransportTarget,
        command: &ProtocolCommand,
        payload: &Value,
    ) -> Result<DecodedFrame>;
    fn send_raw(&mut self, target: &TransportTarget, bytes: &[u8]) -> Result<Vec<u8>>;

    /// Starts a persistent RFCOMM session for receiving unsolicited hardware notifications
    /// (e.g. UG1 `0x85 0x86 0x87` button pushes). No-op for transports without live sockets.
    fn start_session(
        &mut self,
        _target: TransportTarget,
        _on_unsolicited: UnsolicitedCallback,
    ) {
    }

    fn stop_session(&mut self) {}
}

pub struct ProtocolTransport {
    backend: Arc<dyn BluetoothBackend>,
    facade: Box<dyn ProtocolFacade>,
    sequence: u8,
    framing_cache: HashMap<String, FramingMode>,
    connect_timeout: Duration,
    read_timeout: Duration,
    active_session: Option<PersistentSession>,
}

impl ProtocolTransport {
    pub fn new(backend: Box<dyn BluetoothBackend>) -> Self {
        Self {
            backend: Arc::from(backend),
            facade: Box::new(UgProtocolFacade::new()),
            sequence: 0,
            framing_cache: HashMap::new(),
            connect_timeout: Duration::from_secs(3),
            read_timeout: Duration::from_millis(1800),
            active_session: None,
        }
    }

    pub fn with_timeouts(mut self, connect_timeout: Duration, read_timeout: Duration) -> Self {
        self.connect_timeout = connect_timeout;
        self.read_timeout = read_timeout;
        self
    }

    pub fn cached_framing(&self, mac_address: &str) -> Option<FramingMode> {
        self.framing_cache.get(&mac_address.to_uppercase()).copied()
    }

    fn next_sequence(&mut self) -> u8 {
        let seq = self.sequence;
        self.sequence = self.sequence.wrapping_add(1) % 16;
        seq
    }

    fn send_with_mode(
        &mut self,
        stream: &mut dyn RfcommStream,
        target: &TransportTarget,
        command: &ProtocolCommand,
        inner: &[u8],
        seq: u8,
        mode: FramingMode,
    ) -> Result<DecodedFrame> {
        match mode {
            FramingMode::Direct => self.send_direct(stream, target, command, inner),
            FramingMode::Rcsp => self.send_rcsp(stream, target, command, inner, seq),
        }
    }

    fn send_direct(
        &self,
        stream: &mut dyn RfcommStream,
        target: &TransportTarget,
        command: &ProtocolCommand,
        inner: &[u8],
    ) -> Result<DecodedFrame> {
        stream
            .write_all(inner)
            .context("failed to write direct protocol packet")?;
        stream.flush().ok();

        match read_complete_direct_frame(stream, target.protocol, self.read_timeout) {
            Ok(raw_response) => {
                let mut decoded = self
                    .facade
                    .decode_inner(target.protocol, &raw_response)
                    .context("failed to decode direct device response")?;
                decoded.raw = raw_response;
                Ok(decoded)
            }
            Err(err) => {
                if matches!(command, ProtocolCommand::FactoryReset)
                    && target.protocol == ProtocolType::Ug1
                    && is_peer_disconnect(&err)
                {
                    return Ok(DecodedFrame {
                        success: true,
                        command: "FACTORY_RESET".to_string(),
                        raw: inner.to_vec(),
                        data: serde_json::json!({ "status": "reset_disconnected", "success": true }),
                    });
                }
                Err(err)
            }
        }
    }

    fn send_rcsp(
        &self,
        stream: &mut dyn RfcommStream,
        target: &TransportTarget,
        command: &ProtocolCommand,
        inner: &[u8],
        seq: u8,
    ) -> Result<DecodedFrame> {
        let rcsp = wrap_rcsp_custom(inner, seq);
        stream
            .write_all(&rcsp)
            .context("failed to write RFCOMM RCSP packet")?;
        stream.flush().ok();

        match read_complete_rcsp_frame(stream, self.read_timeout) {
            Ok(raw_response) => {
                let inner_response = unwrap_rcsp_custom(&raw_response)?;
                let mut decoded = self
                    .facade
                    .decode_inner(target.protocol, &inner_response)
                    .context("failed to decode RCSP device response")?;
                decoded.raw = raw_response;
                Ok(decoded)
            }
            Err(err) => {
                if matches!(command, ProtocolCommand::FactoryReset) && is_peer_disconnect(&err) {
                    return Ok(DecodedFrame {
                        success: true,
                        command: "FACTORY_RESET".to_string(),
                        raw: rcsp,
                        data: serde_json::json!({ "status": "reset_disconnected", "success": true }),
                    });
                }
                Err(err)
            }
        }
    }
}

impl Transport for ProtocolTransport {
    fn adapter_state(&self) -> AdapterState {
        self.backend.adapter_state()
    }

    fn discovery_probe(&self) -> Box<dyn DiscoveryProbe> {
        self.backend.discovery_probe()
    }

    fn discover_devices(&self) -> Result<Vec<DiscoveredBluetoothDevice>> {
        self.backend.discover_devices()
    }

    fn lookup_rfcomm_channel(&self, mac_address: &str) -> Result<Option<u8>> {
        self.backend.lookup_rfcomm_channel(mac_address)
    }

    fn start_session(
        &mut self,
        target: TransportTarget,
        on_unsolicited: UnsolicitedCallback,
    ) {
        self.stop_session();
        if target.protocol == ProtocolType::Ug3 {
            return;
        }
        let session = PersistentSession::start(
            Arc::clone(&self.backend),
            target,
            on_unsolicited,
            self.connect_timeout,
            self.read_timeout,
        );
        self.active_session = Some(session);
    }

    fn stop_session(&mut self) {
        if let Some(mut session) = self.active_session.take() {
            session.shutdown();
        }
    }

    fn send(
        &mut self,
        target: &TransportTarget,
        command: &ProtocolCommand,
        payload: &Value,
    ) -> Result<DecodedFrame> {
        // Route through the open persistent session if active for this device.
        if let Some(session) = &self.active_session
            && session.matches(target)
        {
            return session.send_command(command.clone(), payload.clone());
        }

        let seq = self.next_sequence();
        let inner = self
            .facade
            .encode_inner(target.protocol, command, payload, seq)
            .context("failed to encode protocol packet")?;

        let cache_key = target.mac_address.to_uppercase();
        let preferred = self
            .framing_cache
            .get(&cache_key)
            .copied()
            .unwrap_or(FramingMode::Direct);
        let fallback = match preferred {
            FramingMode::Direct => FramingMode::Rcsp,
            FramingMode::Rcsp => FramingMode::Direct,
        };

        let mut stream = self.backend.open_rfcomm(
            &target.mac_address,
            target.rfcomm_channel,
            self.connect_timeout,
        )?;

        match self.send_with_mode(&mut *stream, target, command, &inner, seq, preferred) {
            Ok(frame) => {
                self.framing_cache.insert(cache_key, preferred);
                Ok(frame)
            }
            Err(primary_err) => {
                let fallback_result = match self.send_with_mode(
                    &mut *stream,
                    target,
                    command,
                    &inner,
                    seq,
                    fallback,
                ) {
                    Ok(frame) => Ok(frame),
                    Err(second_err) if is_peer_disconnect(&second_err) => {
                        let mut fresh = self.backend.open_rfcomm(
                            &target.mac_address,
                            target.rfcomm_channel,
                            self.connect_timeout,
                        )?;
                        self.send_with_mode(&mut *fresh, target, command, &inner, seq, fallback)
                    }
                    Err(second_err) => Err(second_err),
                };

                match fallback_result {
                    Ok(frame) => {
                        self.framing_cache.insert(cache_key, fallback);
                        Ok(frame)
                    }
                    Err(fallback_err) => Err(anyhow!(
                        "{preferred:?} failed: {primary_err}; {fallback:?} failed: {fallback_err}"
                    )),
                }
            }
        }
    }

    fn send_raw(&mut self, target: &TransportTarget, bytes: &[u8]) -> Result<Vec<u8>> {
        if let Some(session) = &self.active_session
            && session.matches(target)
        {
            return session.send_raw(bytes.to_vec());
        }

        let mut stream = self.backend.open_rfcomm(
            &target.mac_address,
            target.rfcomm_channel,
            self.connect_timeout,
        )?;
        stream
            .write_all(bytes)
            .context("failed to write raw RFCOMM payload")?;
        stream.flush().ok();

        let mut buffer = Vec::with_capacity(256);
        let mut chunk = [0u8; 256];
        let deadline = Instant::now() + self.read_timeout;
        while Instant::now() < deadline {
            let remaining = deadline.saturating_duration_since(Instant::now());
            match stream.read_with_timeout(&mut chunk, remaining.min(Duration::from_millis(400))) {
                Ok(0) => break,
                Ok(n) => {
                    buffer.extend_from_slice(&chunk[..n]);
                    if find_complete_ug1_frame(&buffer).is_some()
                        || find_complete_rcsp_frame(&buffer).is_some()
                    {
                        break;
                    }
                }
                Err(err)
                    if err.kind() == io::ErrorKind::TimedOut
                        || err.kind() == io::ErrorKind::WouldBlock =>
                {
                    if !buffer.is_empty() {
                        break;
                    }
                }
                Err(err) => return Err(err.into()),
            }
        }
        Ok(buffer)
    }
}

pub(crate) fn is_peer_disconnect(err: &anyhow::Error) -> bool {
    let text = err.to_string().to_ascii_lowercase();
    text.contains("unexpected eof")
        || text.contains("broken pipe")
        || text.contains("connection reset")
        || text.contains("peer closed")
}

fn read_complete_rcsp_frame(stream: &mut dyn RfcommStream, timeout: Duration) -> Result<Vec<u8>> {
    let mut buffer = Vec::with_capacity(512);
    let mut chunk = [0u8; 256];
    let deadline = Instant::now() + timeout;

    while Instant::now() < deadline {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            break;
        }
        match stream.read_with_timeout(&mut chunk, remaining.min(Duration::from_millis(500))) {
            Ok(0) => {
                if buffer.is_empty() {
                    return Err(anyhow!("peer closed RFCOMM connection before RCSP response"));
                }
                break;
            }
            Ok(read) => {
                buffer.extend_from_slice(&chunk[..read]);
                if let Some(frame) = find_complete_rcsp_frame(&buffer) {
                    return Ok(frame);
                }
            }
            Err(err)
                if err.kind() == io::ErrorKind::TimedOut
                    || err.kind() == io::ErrorKind::WouldBlock =>
            {
                continue;
            }
            Err(err) => return Err(err).context("failed to read RFCOMM RCSP data"),
        }
    }

    Err(anyhow!(
        "device did not send a complete RCSP response; partial={}",
        hex_encode(&buffer)
    ))
}

fn read_complete_direct_frame(
    stream: &mut dyn RfcommStream,
    protocol: ProtocolType,
    timeout: Duration,
) -> Result<Vec<u8>> {
    let mut buffer = Vec::with_capacity(256);
    let mut chunk = [0u8; 256];
    let deadline = Instant::now() + timeout;

    while Instant::now() < deadline {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            break;
        }
        match stream.read_with_timeout(&mut chunk, remaining.min(Duration::from_millis(500))) {
            Ok(0) => {
                if buffer.is_empty() {
                    return Err(anyhow!(
                        "peer closed RFCOMM connection before direct response"
                    ));
                }
                break;
            }
            Ok(read) => {
                buffer.extend_from_slice(&chunk[..read]);
                match protocol {
                    ProtocolType::Ug1 => {
                        // Skip any unsolicited 0x85 0x86 0x87 push frames while waiting for a command reply.
                        while let Some(frame) = extract_next_ug1_frame(&mut buffer) {
                            if !is_ug1_hardware_frame(&frame) {
                                return Ok(frame);
                            }
                        }
                    }
                    ProtocolType::Ug2 => {
                        if let Some(frame) = find_complete_ug2_direct_frame(&buffer) {
                            return Ok(frame);
                        }
                    }
                    ProtocolType::Ug3 => {
                        return Err(anyhow!("UG3 direct framing is not implemented yet"));
                    }
                }
            }
            Err(err)
                if err.kind() == io::ErrorKind::TimedOut
                    || err.kind() == io::ErrorKind::WouldBlock =>
            {
                continue;
            }
            Err(err) => return Err(err).context("failed to read direct protocol data"),
        }
    }

    Err(anyhow!(
        "device did not send a complete direct response; partial={}",
        hex_encode(&buffer)
    ))
}

pub fn parse_mac_bytes_be(value: &str) -> Result<[u8; 6]> {
    let cleaned = value.trim().replace('-', ":");
    let parts: Vec<&str> = cleaned.split(':').collect();
    if parts.len() != 6 {
        return Err(anyhow!("invalid bluetooth address `{value}`"));
    }
    let mut out = [0u8; 6];
    for (idx, part) in parts.iter().enumerate() {
        out[idx] = u8::from_str_radix(part, 16)
            .with_context(|| format!("invalid bluetooth address `{value}`"))?;
    }
    Ok(out)
}

pub fn parse_mac_bytes_le(value: &str) -> Result<[u8; 6]> {
    let mut be = parse_mac_bytes_be(value)?;
    be.reverse();
    Ok(be)
}

pub fn parse_mac_u64(value: &str) -> Result<u64> {
    let be = parse_mac_bytes_be(value)?;
    let mut addr = 0u64;
    for byte in be {
        addr = (addr << 8) | u64::from(byte);
    }
    Ok(addr)
}

pub fn format_mac_u64(addr: u64) -> String {
    format!(
        "{:02X}:{:02X}:{:02X}:{:02X}:{:02X}:{:02X}",
        (addr >> 40) & 0xFF,
        (addr >> 32) & 0xFF,
        (addr >> 24) & 0xFF,
        (addr >> 16) & 0xFF,
        (addr >> 8) & 0xFF,
        addr & 0xFF,
    )
}

pub fn default_platform_backend_name() -> &'static str {
    #[cfg(target_os = "linux")]
    {
        "Linux BlueZ (RFCOMM)"
    }
    #[cfg(target_os = "windows")]
    {
        "Windows Bluetooth Classic (Winsock2 RFCOMM)"
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        "Unavailable"
    }
}

pub fn default_platform_transport() -> Box<dyn Transport> {
    #[cfg(target_os = "linux")]
    {
        Box::new(ProtocolTransport::new(Box::new(linux::LinuxBackend::new())))
    }
    #[cfg(target_os = "windows")]
    {
        Box::new(ProtocolTransport::new(Box::new(
            windows::WindowsBackend::new(),
        )))
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        Box::new(mock::UnavailableTransport::new(
            "unsupported operating system (only Linux and Windows are supported)",
        ))
    }
}
