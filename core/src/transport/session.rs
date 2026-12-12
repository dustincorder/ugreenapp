use anyhow::{Context, Result, anyhow};
use serde_json::Value;
use std::io;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, SyncSender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::protocol::{
    DecodedFrame, ProtocolCommand, ProtocolFacade, ProtocolType, UgProtocolFacade,
    extract_next_rcsp_frame, extract_next_ug1_frame, find_complete_ug2_direct_frame, hex_encode,
    is_ug1_hardware_frame, unwrap_rcsp_custom, wrap_rcsp_custom,
};
use crate::transport::{
    BluetoothBackend, FramingMode, RfcommStream, TransportTarget, UnsolicitedCallback,
    is_peer_disconnect,
};

enum SessionRequest {
    SendCommand {
        command: ProtocolCommand,
        payload: Value,
        reply: SyncSender<Result<DecodedFrame>>,
    },
    SendRaw {
        bytes: Vec<u8>,
        reply: SyncSender<Result<Vec<u8>>>,
    },
    Shutdown,
}

/// Persistent single-owner RFCOMM session thread.
///
/// Keeps one RFCOMM socket open while a device is connected so unsolicited UG1 hardware push
/// frames (`0x85 0x86 0x87`, e.g. physical ANC button presses on HiTune Max5c) are received and
/// dispatched in real time without conflicting with outbound commands.
pub struct PersistentSession {
    mac_address: String,
    protocol: ProtocolType,
    tx: Sender<SessionRequest>,
    handle: Option<JoinHandle<()>>,
}

impl PersistentSession {
    pub fn start(
        backend: Arc<dyn BluetoothBackend>,
        target: TransportTarget,
        on_unsolicited: UnsolicitedCallback,
        connect_timeout: Duration,
        read_timeout: Duration,
    ) -> Self {
        let mac_address = target.mac_address.to_uppercase();
        let protocol = target.protocol;
        let (tx, rx) = mpsc::channel::<SessionRequest>();

        let handle = thread::Builder::new()
            .name(format!("rfcomm-{}", mac_address.replace(':', "")))
            .spawn(move || {
                run_session_loop(
                    backend,
                    target,
                    on_unsolicited,
                    connect_timeout,
                    read_timeout,
                    rx,
                );
            })
            .expect("failed to spawn RFCOMM session thread");

        Self {
            mac_address,
            protocol,
            tx,
            handle: Some(handle),
        }
    }

    pub fn matches(&self, target: &TransportTarget) -> bool {
        self.mac_address.eq_ignore_ascii_case(&target.mac_address)
            && self.protocol == target.protocol
    }

    pub fn send_command(
        &self,
        command: ProtocolCommand,
        payload: Value,
    ) -> Result<DecodedFrame> {
        let (reply_tx, reply_rx) = mpsc::sync_channel(1);
        self.tx
            .send(SessionRequest::SendCommand {
                command,
                payload,
                reply: reply_tx,
            })
            .map_err(|_| anyhow!("RFCOMM session is closed"))?;
        reply_rx
            .recv_timeout(Duration::from_secs(12))
            .map_err(|_| anyhow!("timed out waiting for RFCOMM session command"))?
    }

    pub fn send_raw(&self, bytes: Vec<u8>) -> Result<Vec<u8>> {
        let (reply_tx, reply_rx) = mpsc::sync_channel(1);
        self.tx
            .send(SessionRequest::SendRaw {
                bytes,
                reply: reply_tx,
            })
            .map_err(|_| anyhow!("RFCOMM session is closed"))?;
        reply_rx
            .recv_timeout(Duration::from_secs(12))
            .map_err(|_| anyhow!("timed out waiting for RFCOMM raw response"))?
    }

    pub fn shutdown(&mut self) {
        let _ = self.tx.send(SessionRequest::Shutdown);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for PersistentSession {
    fn drop(&mut self) {
        self.shutdown();
    }
}

struct SessionState {
    backend: Arc<dyn BluetoothBackend>,
    target: TransportTarget,
    on_unsolicited: UnsolicitedCallback,
    facade: UgProtocolFacade,
    stream: Option<Box<dyn RfcommStream>>,
    rx_buffer: Vec<u8>,
    framing_mode: Option<FramingMode>,
    sequence: u8,
    connect_timeout: Duration,
    read_timeout: Duration,
    sdp_checked: bool,
    reconnect_backoff: Duration,
    next_reconnect_at: Option<Instant>,
}

impl SessionState {
    fn next_sequence(&mut self) -> u8 {
        let seq = self.sequence;
        self.sequence = self.sequence.wrapping_add(1) % 16;
        seq
    }

    fn ensure_connected(&mut self) -> Result<()> {
        if self.stream.is_some() {
            return Ok(());
        }

        match self.backend.open_rfcomm(
            &self.target.mac_address,
            self.target.rfcomm_channel,
            self.connect_timeout,
        ) {
            Ok(stream) => {
                self.stream = Some(stream);
                self.rx_buffer.clear();
                self.reconnect_backoff = Duration::from_secs(2);
                self.next_reconnect_at = None;
                Ok(())
            }
            Err(first_err) => {
                // Lazy single bounded-timeout SDP lookup ONLY if direct channel failed and channel was not manually overridden.
                if !self.sdp_checked && !self.target.channel_overridden {
                    self.sdp_checked = true;
                    if let Ok(Some(sdp_channel)) =
                        self.backend.lookup_rfcomm_channel(&self.target.mac_address)
                        && sdp_channel != self.target.rfcomm_channel
                    {
                        self.target.rfcomm_channel = sdp_channel;
                        if let Ok(stream) = self.backend.open_rfcomm(
                            &self.target.mac_address,
                            sdp_channel,
                            self.connect_timeout,
                        ) {
                            self.stream = Some(stream);
                            self.rx_buffer.clear();
                            self.reconnect_backoff = Duration::from_secs(2);
                            self.next_reconnect_at = None;
                            return Ok(());
                        }
                    }
                }
                Err(first_err)
            }
        }
    }

    fn drop_connection(&mut self) {
        self.stream = None;
        self.rx_buffer.clear();
        self.next_reconnect_at = Some(Instant::now() + self.reconnect_backoff);
        self.reconnect_backoff = (self.reconnect_backoff * 2).min(Duration::from_secs(10));
    }

    fn poll_unsolicited(&mut self) {
        let Some(stream) = self.stream.as_mut() else {
            return;
        };

        let mut chunk = [0u8; 256];
        match stream.read_with_timeout(&mut chunk, Duration::from_millis(60)) {
            Ok(0) => {
                self.drop_connection();
            }
            Ok(n) => {
                self.rx_buffer.extend_from_slice(&chunk[..n]);
                self.drain_unsolicited_frames();
            }
            Err(err)
                if err.kind() == io::ErrorKind::TimedOut
                    || err.kind() == io::ErrorKind::WouldBlock => {}
            Err(_) => {
                self.drop_connection();
            }
        }
    }

    fn drain_unsolicited_frames(&mut self) {
        match self.target.protocol {
            ProtocolType::Ug1 => {
                while let Some(raw) = extract_next_ug1_frame(&mut self.rx_buffer) {
                    if let Ok(mut decoded) = self.facade.decode_inner(ProtocolType::Ug1, &raw) {
                        decoded.raw = raw;
                        (self.on_unsolicited)(decoded);
                    }
                }
            }
            ProtocolType::Ug2 => {
                while let Some(raw) = extract_next_rcsp_frame(&mut self.rx_buffer) {
                    if let Ok(inner) = unwrap_rcsp_custom(&raw)
                        && let Ok(mut decoded) = self.facade.decode_inner(ProtocolType::Ug2, &inner)
                    {
                        decoded.raw = raw;
                        (self.on_unsolicited)(decoded);
                    }
                }
            }
            ProtocolType::Ug3 => {}
        }

        // Prevent unbounded buffer growth on unrecognized trailing noise.
        if self.rx_buffer.len() > 4096 {
            let drain = self.rx_buffer.len() - 512;
            self.rx_buffer.drain(..drain);
        }
    }

    fn handle_send_command(
        &mut self,
        command: &ProtocolCommand,
        payload: &Value,
    ) -> Result<DecodedFrame> {
        let seq = self.next_sequence();
        let inner = self
            .facade
            .encode_inner(self.target.protocol, command, payload, seq)
            .context("failed to encode protocol packet")?;

        // Attempt once on the persistent stream; if the idle link had dropped, reconnect once cleanly.
        for attempt in 0..2 {
            self.ensure_connected()?;

            let preferred = self.framing_mode.unwrap_or(FramingMode::Direct);
            let fallback = match preferred {
                FramingMode::Direct => FramingMode::Rcsp,
                FramingMode::Rcsp => FramingMode::Direct,
            };

            match self.exchange_with_mode(command, &inner, seq, preferred) {
                Ok(frame) => {
                    self.framing_mode = Some(preferred);
                    return Ok(frame);
                }
                Err(primary_err) => {
                    if attempt == 0 && is_peer_disconnect(&primary_err) {
                        self.drop_connection();
                        continue;
                    }

                    // For UG1, direct is native; try fallback only if protocol is non-UG1 or direct failed without disconnect.
                    let second_res = self.exchange_with_mode(command, &inner, seq, fallback);
                    match second_res {
                        Ok(frame) => {
                            self.framing_mode = Some(fallback);
                            return Ok(frame);
                        }
                        Err(fallback_err) => {
                            if is_peer_disconnect(&fallback_err) {
                                self.drop_connection();
                            }
                            return Err(anyhow!(
                                "{preferred:?} failed: {primary_err}; {fallback:?} failed: {fallback_err}"
                            ));
                        }
                    }
                }
            }
        }

        Err(anyhow!("RFCOMM command failed after reconnect retry"))
    }

    fn exchange_with_mode(
        &mut self,
        command: &ProtocolCommand,
        inner: &[u8],
        seq: u8,
        mode: FramingMode,
    ) -> Result<DecodedFrame> {
        match mode {
            FramingMode::Direct => self.exchange_direct(command, inner),
            FramingMode::Rcsp => self.exchange_rcsp(command, inner, seq),
        }
    }

    fn exchange_direct(
        &mut self,
        command: &ProtocolCommand,
        inner: &[u8],
    ) -> Result<DecodedFrame> {
        // Flush any stale unsolicited bytes already queued before sending.
        self.drain_unsolicited_frames();

        {
            let stream = self
                .stream
                .as_mut()
                .ok_or_else(|| anyhow!("RFCOMM stream not connected"))?;
            stream
                .write_all(inner)
                .context("failed to write direct protocol packet")?;
            stream.flush().ok();
        }

        match self.read_direct_response() {
            Ok(raw_response) => {
                let mut decoded = self
                    .facade
                    .decode_inner(self.target.protocol, &raw_response)
                    .context("failed to decode direct device response")?;
                decoded.raw = raw_response;
                Ok(decoded)
            }
            Err(err) => {
                if matches!(command, ProtocolCommand::FactoryReset)
                    && self.target.protocol == ProtocolType::Ug1
                    && is_peer_disconnect(&err)
                {
                    self.drop_connection();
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

    fn exchange_rcsp(
        &mut self,
        command: &ProtocolCommand,
        inner: &[u8],
        seq: u8,
    ) -> Result<DecodedFrame> {
        let rcsp = wrap_rcsp_custom(inner, seq);
        {
            let stream = self
                .stream
                .as_mut()
                .ok_or_else(|| anyhow!("RFCOMM stream not connected"))?;
            stream
                .write_all(&rcsp)
                .context("failed to write RFCOMM RCSP packet")?;
            stream.flush().ok();
        }

        match self.read_rcsp_response() {
            Ok(raw_response) => {
                let inner_response = unwrap_rcsp_custom(&raw_response)?;
                let mut decoded = self
                    .facade
                    .decode_inner(self.target.protocol, &inner_response)
                    .context("failed to decode RCSP device response")?;
                decoded.raw = raw_response;
                Ok(decoded)
            }
            Err(err) => {
                if matches!(command, ProtocolCommand::FactoryReset) && is_peer_disconnect(&err) {
                    self.drop_connection();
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

    /// Reads until a command response frame arrives. If unsolicited UG1 hardware push frames
    /// (`0x85 0x86 0x87`) arrive before the command reply (`0xDD 0xEE 0xFF`), dispatches them to
    /// `on_unsolicited` and keeps waiting for the matching reply.
    fn read_direct_response(&mut self) -> Result<Vec<u8>> {
        let mut chunk = [0u8; 256];
        let deadline = Instant::now() + self.read_timeout;

        while Instant::now() < deadline {
            if let Some(frame) = self.try_take_direct_reply() {
                return Ok(frame);
            }

            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                break;
            }

            let read_res = {
                let stream = self
                    .stream
                    .as_mut()
                    .ok_or_else(|| anyhow!("RFCOMM stream not connected"))?;
                stream.read_with_timeout(&mut chunk, remaining.min(Duration::from_millis(250)))
            };

            match read_res {
                Ok(0) => {
                    return Err(anyhow!(
                        "peer closed RFCOMM connection before direct response"
                    ));
                }
                Ok(n) => {
                    self.rx_buffer.extend_from_slice(&chunk[..n]);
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

        if let Some(frame) = self.try_take_direct_reply() {
            return Ok(frame);
        }

        Err(anyhow!(
            "device did not send a complete direct response; partial={}",
            hex_encode(&self.rx_buffer)
        ))
    }

    fn try_take_direct_reply(&mut self) -> Option<Vec<u8>> {
        match self.target.protocol {
            ProtocolType::Ug1 => {
                while let Some(frame) = extract_next_ug1_frame(&mut self.rx_buffer) {
                    if is_ug1_hardware_frame(&frame) {
                        if let Ok(mut decoded) =
                            self.facade.decode_inner(ProtocolType::Ug1, &frame)
                        {
                            decoded.raw = frame;
                            (self.on_unsolicited)(decoded);
                        }
                        continue;
                    }
                    return Some(frame);
                }
                None
            }
            ProtocolType::Ug2 => {
                let frame = find_complete_ug2_direct_frame(&self.rx_buffer)?;
                self.rx_buffer.drain(..frame.len());
                Some(frame)
            }
            ProtocolType::Ug3 => None,
        }
    }

    fn read_rcsp_response(&mut self) -> Result<Vec<u8>> {
        let mut chunk = [0u8; 256];
        let deadline = Instant::now() + self.read_timeout;

        while Instant::now() < deadline {
            if let Some(frame) = extract_next_rcsp_frame(&mut self.rx_buffer) {
                return Ok(frame);
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                break;
            }
            let read_res = {
                let stream = self
                    .stream
                    .as_mut()
                    .ok_or_else(|| anyhow!("RFCOMM stream not connected"))?;
                stream.read_with_timeout(&mut chunk, remaining.min(Duration::from_millis(250)))
            };
            match read_res {
                Ok(0) => {
                    return Err(anyhow!("peer closed RFCOMM connection before RCSP response"));
                }
                Ok(n) => {
                    self.rx_buffer.extend_from_slice(&chunk[..n]);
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

        if let Some(frame) = extract_next_rcsp_frame(&mut self.rx_buffer) {
            return Ok(frame);
        }

        Err(anyhow!(
            "device did not send a complete RCSP response; partial={}",
            hex_encode(&self.rx_buffer)
        ))
    }

    fn handle_send_raw(&mut self, bytes: &[u8]) -> Result<Vec<u8>> {
        self.ensure_connected()?;
        {
            let stream = self
                .stream
                .as_mut()
                .ok_or_else(|| anyhow!("RFCOMM stream not connected"))?;
            stream
                .write_all(bytes)
                .context("failed to write raw RFCOMM payload")?;
            stream.flush().ok();
        }

        let mut buffer = Vec::with_capacity(256);
        let mut chunk = [0u8; 256];
        let deadline = Instant::now() + self.read_timeout;
        while Instant::now() < deadline {
            let remaining = deadline.saturating_duration_since(Instant::now());
            let read_res = {
                let stream = self
                    .stream
                    .as_mut()
                    .ok_or_else(|| anyhow!("RFCOMM stream not connected"))?;
                stream.read_with_timeout(&mut chunk, remaining.min(Duration::from_millis(250)))
            };
            match read_res {
                Ok(0) => break,
                Ok(n) => {
                    buffer.extend_from_slice(&chunk[..n]);
                    if crate::protocol::find_complete_ug1_frame(&buffer).is_some()
                        || crate::protocol::find_complete_rcsp_frame(&buffer).is_some()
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

fn run_session_loop(
    backend: Arc<dyn BluetoothBackend>,
    target: TransportTarget,
    on_unsolicited: UnsolicitedCallback,
    connect_timeout: Duration,
    read_timeout: Duration,
    rx: Receiver<SessionRequest>,
) {
    let mut state = SessionState {
        backend,
        target,
        on_unsolicited,
        facade: UgProtocolFacade::new(),
        stream: None,
        rx_buffer: Vec::with_capacity(512),
        framing_mode: None,
        sequence: 0,
        connect_timeout,
        read_timeout,
        sdp_checked: false,
        reconnect_backoff: Duration::from_secs(2),
        next_reconnect_at: None,
    };

    // Proactively establish the RFCOMM link so unsolicited button reports arrive immediately.
    if state.ensure_connected().is_err() {
        state.drop_connection();
    }

    loop {
        // 1. Drain all pending outbound requests first for low-latency UI responsiveness.
        loop {
            match rx.try_recv() {
                Ok(SessionRequest::Shutdown) | Err(mpsc::TryRecvError::Disconnected) => return,
                Ok(SessionRequest::SendCommand {
                    command,
                    payload,
                    reply,
                }) => {
                    let res = state.handle_send_command(&command, &payload);
                    let _ = reply.send(res);
                }
                Ok(SessionRequest::SendRaw { bytes, reply }) => {
                    let res = state.handle_send_raw(&bytes);
                    let _ = reply.send(res);
                }
                Err(mpsc::TryRecvError::Empty) => break,
            }
        }

        // 2. If connected, poll for unsolicited hardware frames (60 ms kernel sleep, ~0% CPU).
        if state.stream.is_some() {
            state.poll_unsolicited();
            continue;
        }

        // 3. If disconnected, wait for a request or reconnect window without busy-spinning.
        let wait = state
            .next_reconnect_at
            .map(|t| t.saturating_duration_since(Instant::now()))
            .unwrap_or(Duration::from_millis(200))
            .min(Duration::from_millis(120));

        match rx.recv_timeout(wait) {
            Ok(SessionRequest::Shutdown) | Err(RecvTimeoutError::Disconnected) => return,
            Ok(SessionRequest::SendCommand {
                command,
                payload,
                reply,
            }) => {
                let res = state.handle_send_command(&command, &payload);
                let _ = reply.send(res);
            }
            Ok(SessionRequest::SendRaw { bytes, reply }) => {
                let res = state.handle_send_raw(&bytes);
                let _ = reply.send(res);
            }
            Err(RecvTimeoutError::Timeout) => {
                if state
                    .next_reconnect_at
                    .is_some_and(|t| Instant::now() >= t)
                    && state.ensure_connected().is_err()
                {
                    state.drop_connection();
                }
            }
        }
    }
}
