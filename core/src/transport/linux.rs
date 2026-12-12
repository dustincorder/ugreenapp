use anyhow::{Context, Result, anyhow};
use libc::{
    EINTR, POLLIN, SO_RCVTIMEO, SO_SNDTIMEO, SOCK_STREAM, SOL_SOCKET, c_void, pollfd, suseconds_t,
    time_t, timeval,
};
use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Read, Write};
use std::mem::size_of;
use std::os::fd::{AsRawFd, FromRawFd};
use std::process::{Command as ProcessCommand, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use crate::device::AdapterState;
use crate::transport::{
    BluetoothBackend, DiscoveredBluetoothDevice, DiscoveryProbe, RfcommStream, parse_mac_bytes_le,
};

const ADAPTER_CMD_TIMEOUT: Duration = Duration::from_millis(1500);
const DISCOVERY_CMD_TIMEOUT: Duration = Duration::from_millis(2500);
const SDP_CMD_TIMEOUT: Duration = Duration::from_millis(1800);

pub struct LinuxBackend;

impl Default for LinuxBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl LinuxBackend {
    pub fn new() -> Self {
        Self
    }

    fn query_adapter_state(&self, cancel: Option<&AtomicBool>) -> AdapterState {
        match run_command_cancellable("bluetoothctl", &["show"], ADAPTER_CMD_TIMEOUT, cancel) {
            Ok(out) if out.success => {
                let stdout = String::from_utf8_lossy(&out.stdout);
                let has_controller = stdout.contains("Controller ");
                let powered = stdout
                    .lines()
                    .any(|line| line.trim().eq_ignore_ascii_case("Powered: yes"));
                AdapterState {
                    available: has_controller,
                    powered,
                    backend_name: "Linux BlueZ (RFCOMM)".to_string(),
                    demo_mode: false,
                    detail: if !has_controller {
                        Some("No Bluetooth controller reported by bluetoothctl".to_string())
                    } else if !powered {
                        Some("Bluetooth adapter is powered off".to_string())
                    } else {
                        None
                    },
                }
            }
            Ok(out) => AdapterState {
                available: false,
                powered: false,
                backend_name: "Linux BlueZ (RFCOMM)".to_string(),
                demo_mode: false,
                detail: Some(format!(
                    "bluetoothctl show exited with code {:?}",
                    out.exit_code
                )),
            },
            Err(err) => AdapterState {
                available: false,
                powered: false,
                backend_name: "Linux BlueZ (RFCOMM)".to_string(),
                demo_mode: false,
                detail: Some(format!("bluetoothctl unavailable: {err}")),
            },
        }
    }

    fn query_devices(&self, cancel: Option<&AtomicBool>) -> Result<Vec<DiscoveredBluetoothDevice>> {
        if is_cancelled(cancel) {
            return Err(anyhow!("scan cancelled"));
        }

        let mut by_mac: HashMap<String, DiscoveredBluetoothDevice> = HashMap::new();

        // Query paired devices first (bounded timeout + cancellable), then overlay connected devices.
        if let Ok(output) = run_command_cancellable(
            "bluetoothctl",
            &["devices", "Paired"],
            DISCOVERY_CMD_TIMEOUT,
            cancel,
        ) && output.success
        {
            for (mac, name) in parse_bluetoothctl_output(&String::from_utf8_lossy(&output.stdout)) {
                let key = mac.to_uppercase();
                by_mac.insert(
                    key.clone(),
                    DiscoveredBluetoothDevice {
                        mac_address: key,
                        name,
                        connected_in_os: false,
                        paired: true,
                    },
                );
            }
        }

        if is_cancelled(cancel) {
            return Err(anyhow!("scan cancelled"));
        }

        let connected_output = run_command_cancellable(
            "bluetoothctl",
            &["devices", "Connected"],
            DISCOVERY_CMD_TIMEOUT,
            cancel,
        )
        .context("failed to invoke `bluetoothctl devices Connected`")?;

        if !connected_output.success && by_mac.is_empty() {
            return Err(anyhow!(
                "bluetoothctl devices Connected failed (exit {:?})",
                connected_output.exit_code
            ));
        }

        if connected_output.success {
            for (mac, name) in
                parse_bluetoothctl_output(&String::from_utf8_lossy(&connected_output.stdout))
            {
                let key = mac.to_uppercase();
                by_mac
                    .entry(key.clone())
                    .and_modify(|entry| {
                        entry.connected_in_os = true;
                        if !name.is_empty() {
                            entry.name = name.clone();
                        }
                    })
                    .or_insert(DiscoveredBluetoothDevice {
                        mac_address: key,
                        name,
                        connected_in_os: true,
                        paired: true,
                    });
            }
        }

        let mut devices: Vec<DiscoveredBluetoothDevice> = by_mac.into_values().collect();
        devices.sort_by(|a, b| {
            b.connected_in_os
                .cmp(&a.connected_in_os)
                .then_with(|| a.name.cmp(&b.name))
        });
        Ok(devices)
    }
}

impl DiscoveryProbe for LinuxBackend {
    fn adapter_state(&self, cancel: &AtomicBool) -> AdapterState {
        self.query_adapter_state(Some(cancel))
    }

    fn discover_devices(&self, cancel: &AtomicBool) -> Result<Vec<DiscoveredBluetoothDevice>> {
        self.query_devices(Some(cancel))
    }
}

impl BluetoothBackend for LinuxBackend {
    fn adapter_state(&self) -> AdapterState {
        self.query_adapter_state(None)
    }

    fn discover_devices(&self) -> Result<Vec<DiscoveredBluetoothDevice>> {
        self.query_devices(None)
    }

    fn discover_devices_cancellable(
        &self,
        cancel: &AtomicBool,
    ) -> Result<Vec<DiscoveredBluetoothDevice>> {
        self.query_devices(Some(cancel))
    }

    fn discovery_probe(&self) -> Box<dyn DiscoveryProbe> {
        Box::new(LinuxBackend::new())
    }

    /// Bounded-timeout single SDP lookup used lazily only when connecting to a UGREEN device
    /// whose default channel 1 fails (never called during device discovery scans).
    fn lookup_rfcomm_channel(&self, mac_address: &str) -> Result<Option<u8>> {
        match run_command_cancellable("sdptool", &["browse", mac_address], SDP_CMD_TIMEOUT, None) {
            Ok(out) if out.success => {
                let stdout = String::from_utf8_lossy(&out.stdout);
                if let Some(channel) = parse_sdptool_rfcomm_channel(&stdout) {
                    return Ok(Some(channel));
                }
            }
            Ok(_) => {
                // Only try `records` if `browse` exited quickly with non-zero status (not timeout).
                if let Ok(out) = run_command_cancellable(
                    "sdptool",
                    &["records", mac_address],
                    SDP_CMD_TIMEOUT,
                    None,
                ) && out.success
                {
                    let stdout = String::from_utf8_lossy(&out.stdout);
                    if let Some(channel) = parse_sdptool_rfcomm_channel(&stdout) {
                        return Ok(Some(channel));
                    }
                }
            }
            Err(_) => {
                // Timed out or sdptool unavailable; do not stall on a second call.
                return Ok(None);
            }
        }
        Ok(None)
    }

    fn open_rfcomm(
        &self,
        mac_address: &str,
        channel: u8,
        timeout: Duration,
    ) -> Result<Box<dyn RfcommStream>> {
        let file = connect_rfcomm_socket(mac_address, channel, timeout)?;
        Ok(Box::new(LinuxRfcommStream { file }))
    }
}

struct CmdOutput {
    success: bool,
    exit_code: Option<i32>,
    stdout: Vec<u8>,
}

fn is_cancelled(cancel: Option<&AtomicBool>) -> bool {
    cancel.is_some_and(|flag| flag.load(Ordering::Relaxed))
}

/// Spawns a subprocess with a hard timeout and immediate cancellation support (`child.kill()`).
/// Drains stdout on a helper thread so large outputs can never deadlock on pipe buffers.
fn run_command_cancellable(
    program: &str,
    args: &[&str],
    timeout: Duration,
    cancel: Option<&AtomicBool>,
) -> Result<CmdOutput> {
    if is_cancelled(cancel) {
        return Err(anyhow!("scan cancelled"));
    }

    let mut child = ProcessCommand::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .with_context(|| format!("failed to spawn `{program}`"))?;

    let mut stdout_pipe = child.stdout.take();
    let reader = thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(pipe) = stdout_pipe.as_mut() {
            let _ = pipe.read_to_end(&mut buf);
        }
        buf
    });

    let deadline = Instant::now() + timeout;
    loop {
        if is_cancelled(cancel) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = reader.join();
            return Err(anyhow!("scan cancelled"));
        }

        match child.try_wait() {
            Ok(Some(status)) => {
                let stdout = reader.join().unwrap_or_default();
                return Ok(CmdOutput {
                    success: status.success(),
                    exit_code: status.code(),
                    stdout,
                });
            }
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = reader.join();
                    return Err(anyhow!(
                        "`{program}` timed out after {} ms",
                        timeout.as_millis()
                    ));
                }
                thread::sleep(Duration::from_millis(20));
            }
            Err(err) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = reader.join();
                return Err(err.into());
            }
        }
    }
}

pub struct LinuxRfcommStream {
    file: File,
}

impl Read for LinuxRfcommStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.file.read(buf)
    }
}

impl Write for LinuxRfcommStream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.file.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

impl RfcommStream for LinuxRfcommStream {
    fn read_with_timeout(&mut self, buf: &mut [u8], timeout: Duration) -> io::Result<usize> {
        let fd = self.file.as_raw_fd();
        let timeout_ms = timeout.as_millis().min(i32::MAX as u128) as i32;

        loop {
            let mut poll = pollfd {
                fd,
                events: POLLIN,
                revents: 0,
            };
            let ready = unsafe { libc::poll(&mut poll, 1, timeout_ms) };
            if ready < 0 {
                let err = io::Error::last_os_error();
                if err.raw_os_error() == Some(EINTR) {
                    continue;
                }
                return Err(err);
            }
            if ready == 0 {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "RFCOMM poll timed out",
                ));
            }
            return self.file.read(buf);
        }
    }
}

fn connect_rfcomm_socket(mac_address: &str, channel: u8, timeout: Duration) -> Result<File> {
    const AF_BLUETOOTH: i32 = 31;
    const BTPROTO_RFCOMM: i32 = 3;
    const SOL_BLUETOOTH: i32 = 274;
    const SOL_RFCOMM: i32 = 18;
    const BT_SECURITY: i32 = 4;
    const BT_SECURITY_HIGH: u8 = 3;
    const RFCOMM_LM: i32 = 0x03;
    const RFCOMM_LM_AUTH: i32 = 0x0002;
    const RFCOMM_LM_ENCRYPT: i32 = 0x0004;
    const RFCOMM_LM_SECURE: i32 = 0x0020;

    #[repr(C)]
    struct SockAddrRc {
        rc_family: libc::sa_family_t,
        rc_bdaddr: [u8; 6],
        rc_channel: u8,
    }

    #[repr(C)]
    struct BtSecurity {
        level: u8,
        key_size: u8,
    }

    let bdaddr = parse_mac_bytes_le(mac_address)?;
    let mut last_error = None;

    for attempt in 0..3 {
        let fd = unsafe { libc::socket(AF_BLUETOOTH, SOCK_STREAM, BTPROTO_RFCOMM) };
        if fd < 0 {
            let err = io::Error::last_os_error();
            last_error = Some(anyhow!("failed to create RFCOMM socket: {err}"));
            continue;
        }

        let mut close_fd = true;
        let result = (|| {
            set_socket_timeout(fd, timeout)?;

            let security = BtSecurity {
                level: BT_SECURITY_HIGH,
                key_size: 0,
            };
            let _ = unsafe {
                libc::setsockopt(
                    fd,
                    SOL_BLUETOOTH,
                    BT_SECURITY,
                    &security as *const BtSecurity as *const c_void,
                    size_of::<BtSecurity>() as libc::socklen_t,
                )
            };

            let link_mode = RFCOMM_LM_AUTH | RFCOMM_LM_ENCRYPT | RFCOMM_LM_SECURE;
            let _ = unsafe {
                libc::setsockopt(
                    fd,
                    SOL_RFCOMM,
                    RFCOMM_LM,
                    &link_mode as *const i32 as *const c_void,
                    size_of::<i32>() as libc::socklen_t,
                )
            };

            let address = SockAddrRc {
                rc_family: AF_BLUETOOTH as libc::sa_family_t,
                rc_bdaddr: bdaddr,
                rc_channel: channel,
            };
            let rc = unsafe {
                libc::connect(
                    fd,
                    &address as *const SockAddrRc as *const libc::sockaddr,
                    size_of::<SockAddrRc>() as libc::socklen_t,
                )
            };
            if rc < 0 {
                let err = io::Error::last_os_error();
                return Err(anyhow!(
                    "RFCOMM connect to {mac_address} channel {channel} failed: {err}"
                ));
            }

            close_fd = false;
            Ok(unsafe { File::from_raw_fd(fd) })
        })();

        if close_fd {
            unsafe {
                libc::close(fd);
            }
        }

        match result {
            Ok(file) => return Ok(file),
            Err(error) => {
                last_error = Some(error);
                if attempt < 2 {
                    thread::sleep(Duration::from_millis(350));
                }
            }
        }
    }

    Err(last_error.unwrap_or_else(|| anyhow!("RFCOMM connect failed")))
}

fn set_socket_timeout(fd: i32, duration: Duration) -> Result<()> {
    let timeout = timeval {
        tv_sec: duration.as_secs() as time_t,
        tv_usec: duration.subsec_micros() as suseconds_t,
    };
    let result = unsafe {
        libc::setsockopt(
            fd,
            SOL_SOCKET,
            SO_RCVTIMEO,
            &timeout as *const timeval as *const c_void,
            size_of::<timeval>() as libc::socklen_t,
        )
    };
    if result < 0 {
        let err = io::Error::last_os_error();
        return Err(anyhow!("failed to set receive timeout: {err}"));
    }
    let result = unsafe {
        libc::setsockopt(
            fd,
            SOL_SOCKET,
            SO_SNDTIMEO,
            &timeout as *const timeval as *const c_void,
            size_of::<timeval>() as libc::socklen_t,
        )
    };
    if result < 0 {
        let err = io::Error::last_os_error();
        return Err(anyhow!("failed to set send timeout: {err}"));
    }
    Ok(())
}

pub fn parse_bluetoothctl_output(stdout: &str) -> Vec<(String, String)> {
    stdout
        .lines()
        .filter_map(parse_bluetoothctl_device_line)
        .collect()
}

pub fn parse_bluetoothctl_device_line(line: &str) -> Option<(String, String)> {
    let trimmed = line.trim();
    let remainder = trimmed.strip_prefix("Device ")?;
    let mut parts = remainder.splitn(2, ' ');
    let mac = parts.next()?.trim().to_string();
    let name = parts.next()?.trim().to_string();
    if mac.is_empty() || name.is_empty() {
        return None;
    }
    Some((mac, name))
}

pub fn parse_sdptool_rfcomm_channel(output: &str) -> Option<u8> {
    let mut spp_channel: Option<u8> = None;
    let mut fallback_channel: Option<u8> = None;

    for block in output.split("Service Name:") {
        let lower = block.to_ascii_lowercase();
        let is_spp = lower.contains("serial port")
            || lower.contains("0x1101")
            || lower.contains("ugreen")
            || lower.contains("spp");
        let is_voice_profile = lower.contains("handsfree")
            || lower.contains("headset")
            || lower.contains("0x111e")
            || lower.contains("0x1108")
            || lower.contains("pbap")
            || lower.contains("map");

        for line in block.lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix("Channel:")
                && let Ok(ch) = rest.trim().parse::<u8>()
                && (1..=30).contains(&ch)
            {
                if is_spp {
                    spp_channel = Some(ch);
                } else if !is_voice_profile && fallback_channel.is_none() {
                    fallback_channel = Some(ch);
                }
            }
        }
    }

    spp_channel.or(fallback_channel)
}
