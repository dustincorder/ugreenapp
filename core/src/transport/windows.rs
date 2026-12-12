use anyhow::{Result, anyhow};
use std::io::{self, Read, Write};
use std::mem::{size_of, zeroed};
use std::ptr::null_mut;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;
use windows_sys::Win32::Devices::Bluetooth::{
    AF_BTH, BLUETOOTH_DEVICE_INFO, BLUETOOTH_DEVICE_SEARCH_PARAMS, BLUETOOTH_FIND_RADIO_PARAMS,
    BTHPROTO_RFCOMM, BluetoothFindDeviceClose, BluetoothFindFirstDevice, BluetoothFindFirstRadio,
    BluetoothFindNextDevice, BluetoothFindRadioClose, NS_BTH,
};
use windows_sys::Win32::Foundation::{CloseHandle, FALSE, GetLastError, HANDLE, TRUE};
use windows_sys::Win32::Networking::WinSock::{
    FD_SET, INVALID_SOCKET, LUP_FLUSHCACHE, LUP_RETURN_ADDR, SO_RCVTIMEO, SO_SNDTIMEO,
    SOCK_STREAM, SOCKET, SOCKET_ERROR, SOL_SOCKET, TIMEVAL, WSA_E_NO_MORE, WSADATA,
    WSAETIMEDOUT, WSAGetLastError, WSALookupServiceBeginW, WSALookupServiceEnd,
    WSALookupServiceNextW, WSAQUERYSETW, WSAStartup, closesocket, connect, recv, select, send,
    setsockopt, socket,
};
use windows_sys::core::GUID;

use crate::device::AdapterState;
use crate::transport::{
    BluetoothBackend, DiscoveredBluetoothDevice, DiscoveryProbe, RfcommStream, format_mac_u64,
    parse_mac_u64,
};

/// Standard Bluetooth Serial Port Profile (SPP) Service Class UUID:
/// `{00001101-0000-1000-8000-00805F9B34FB}`.
const SERIAL_PORT_SERVICE_CLASS_UUID: GUID = GUID {
    data1: 0x0000_1101,
    data2: 0x0000,
    data3: 0x1000,
    data4: [0x80, 0x00, 0x00, 0x80, 0x5F, 0x9B, 0x34, 0xFB],
};

const GUID_ZERO: GUID = GUID {
    data1: 0,
    data2: 0,
    data3: 0,
    data4: [0; 8],
};

/// Exact Win32 `ws2bth.h` packed `SOCKADDR_BTH` layout (30 bytes total).
#[repr(C, packed(1))]
#[derive(Copy, Clone)]
struct SockAddrBth {
    address_family: u16,
    bt_addr: u64,
    service_class_id: GUID,
    port: u32,
}

static WINSOCK_INIT: OnceLock<Result<(), i32>> = OnceLock::new();

fn ensure_winsock() -> Result<()> {
    let res = *WINSOCK_INIT.get_or_init(|| unsafe {
        let mut data: WSADATA = zeroed();
        let rc = WSAStartup(0x0202, &mut data);
        if rc == 0 { Ok(()) } else { Err(rc) }
    });
    res.map_err(|code| anyhow!("WSAStartup failed with Winsock error {code}"))
}

pub struct WindowsBackend;

impl Default for WindowsBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl WindowsBackend {
    pub fn new() -> Self {
        Self
    }

    fn discover_with_cancel(
        &self,
        cancel: Option<&AtomicBool>,
    ) -> Result<Vec<DiscoveredBluetoothDevice>> {
        if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
            return Err(anyhow!("scan cancelled"));
        }

        let mut search: BLUETOOTH_DEVICE_SEARCH_PARAMS = unsafe { zeroed() };
        search.dwSize = size_of::<BLUETOOTH_DEVICE_SEARCH_PARAMS>() as u32;
        search.fReturnAuthenticated = TRUE;
        search.fReturnRemembered = TRUE;
        search.fReturnConnected = TRUE;
        search.fReturnUnknown = FALSE;
        search.fIssueInquiry = FALSE;
        search.cTimeoutMultiplier = 1;
        search.hRadio = null_mut();

        let mut info: BLUETOOTH_DEVICE_INFO = unsafe { zeroed() };
        info.dwSize = size_of::<BLUETOOTH_DEVICE_INFO>() as u32;

        let handle = unsafe { BluetoothFindFirstDevice(&search, &mut info) };
        if handle.is_null() {
            let err = unsafe { GetLastError() };
            if err == 259 {
                return Ok(Vec::new());
            }
            return Err(anyhow!(
                "BluetoothFindFirstDevice failed with Win32 error {err}"
            ));
        }

        let mut devices = Vec::new();
        let mut cancelled = false;
        loop {
            if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                cancelled = true;
                break;
            }

            let mac = format_mac_u64(unsafe { info.Address.Anonymous.ullLong });
            let name = utf16_cstr_to_string(&info.szName);
            if !name.is_empty() {
                devices.push(DiscoveredBluetoothDevice {
                    mac_address: mac,
                    name,
                    connected_in_os: info.fConnected != 0,
                    paired: info.fAuthenticated != 0 || info.fRemembered != 0,
                });
            }

            info = unsafe { zeroed() };
            info.dwSize = size_of::<BLUETOOTH_DEVICE_INFO>() as u32;
            let has_next = unsafe { BluetoothFindNextDevice(handle, &mut info) };
            if has_next == 0 {
                break;
            }
        }

        unsafe {
            BluetoothFindDeviceClose(handle);
        }

        if cancelled {
            return Err(anyhow!("scan cancelled"));
        }

        devices.sort_by(|a, b| {
            b.connected_in_os
                .cmp(&a.connected_in_os)
                .then_with(|| a.name.cmp(&b.name))
        });
        Ok(devices)
    }
}

impl DiscoveryProbe for WindowsBackend {
    fn adapter_state(&self, _cancel: &AtomicBool) -> AdapterState {
        BluetoothBackend::adapter_state(self)
    }

    fn discover_devices(&self, cancel: &AtomicBool) -> Result<Vec<DiscoveredBluetoothDevice>> {
        self.discover_with_cancel(Some(cancel))
    }
}

impl BluetoothBackend for WindowsBackend {
    fn adapter_state(&self) -> AdapterState {
        let mut params: BLUETOOTH_FIND_RADIO_PARAMS = unsafe { zeroed() };
        params.dwSize = size_of::<BLUETOOTH_FIND_RADIO_PARAMS>() as u32;
        let mut radio: HANDLE = null_mut();
        let find = unsafe { BluetoothFindFirstRadio(&params, &mut radio) };

        if find.is_null() {
            let err = unsafe { GetLastError() };
            return AdapterState {
                available: false,
                powered: false,
                backend_name: "Windows Bluetooth Classic (Winsock2 RFCOMM)".to_string(),
                demo_mode: false,
                detail: Some(format!(
                    "No active Windows Bluetooth radio found (Win32 error {err})"
                )),
            };
        }

        unsafe {
            if !radio.is_null() {
                CloseHandle(radio);
            }
            BluetoothFindRadioClose(find);
        }

        AdapterState {
            available: true,
            powered: true,
            backend_name: "Windows Bluetooth Classic (Winsock2 RFCOMM)".to_string(),
            demo_mode: false,
            detail: None,
        }
    }

    fn discover_devices(&self) -> Result<Vec<DiscoveredBluetoothDevice>> {
        self.discover_with_cancel(None)
    }

    fn discover_devices_cancellable(
        &self,
        cancel: &AtomicBool,
    ) -> Result<Vec<DiscoveredBluetoothDevice>> {
        self.discover_with_cancel(Some(cancel))
    }

    fn discovery_probe(&self) -> Box<dyn DiscoveryProbe> {
        Box::new(WindowsBackend::new())
    }

    fn lookup_rfcomm_channel(&self, mac_address: &str) -> Result<Option<u8>> {
        ensure_winsock()?;

        // Format target MAC as "(AA:BB:CC:DD:EE:FF)" UTF-16 string expected by WSALookupServiceBeginW.
        let mut context_wide: Vec<u16> = format!("({mac_address})")
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let mut service_uuid = SERIAL_PORT_SERVICE_CLASS_UUID;

        let mut query: WSAQUERYSETW = unsafe { zeroed() };
        query.dwSize = size_of::<WSAQUERYSETW>() as u32;
        query.dwNameSpace = NS_BTH;
        query.lpServiceClassId = &mut service_uuid;
        query.lpszContext = context_wide.as_mut_ptr();

        let flags = LUP_FLUSHCACHE | LUP_RETURN_ADDR;
        let mut lookup_handle: HANDLE = null_mut();
        let rc = unsafe { WSALookupServiceBeginW(&query, flags, &mut lookup_handle) };
        if rc != 0 {
            return Ok(None);
        }

        let mut found_channel: Option<u8> = None;
        let mut buffer = vec![0u8; 4096];
        loop {
            let mut buf_len = buffer.len() as u32;
            let next_rc = unsafe {
                WSALookupServiceNextW(
                    lookup_handle,
                    flags,
                    &mut buf_len,
                    buffer.as_mut_ptr() as *mut WSAQUERYSETW,
                )
            };
            if next_rc != 0 {
                let err = unsafe { WSAGetLastError() };
                if err == WSA_E_NO_MORE {
                    break;
                }
                break;
            }

            let result = unsafe { &*(buffer.as_ptr() as *const WSAQUERYSETW) };
            if !result.lpcsaBuffer.is_null() && result.dwNumberOfCsAddrs > 0 {
                let csa = unsafe { &*result.lpcsaBuffer };
                if !csa.RemoteAddr.lpSockaddr.is_null()
                    && (csa.RemoteAddr.iSockaddrLength as usize) >= size_of::<SockAddrBth>()
                {
                    let bth = unsafe { &*(csa.RemoteAddr.lpSockaddr as *const SockAddrBth) };
                    let port = bth.port;
                    if (1..=30).contains(&port) {
                        found_channel = Some(port as u8);
                        break;
                    }
                }
            }
        }

        unsafe {
            WSALookupServiceEnd(lookup_handle);
        }

        Ok(found_channel)
    }

    fn open_rfcomm(
        &self,
        mac_address: &str,
        channel: u8,
        timeout: Duration,
    ) -> Result<Box<dyn RfcommStream>> {
        ensure_winsock()?;
        let sock = connect_rfcomm_windows(mac_address, channel, timeout)?;
        Ok(Box::new(WindowsRfcommStream { sock }))
    }
}

pub struct WindowsRfcommStream {
    sock: SOCKET,
}

impl Drop for WindowsRfcommStream {
    fn drop(&mut self) {
        if self.sock != INVALID_SOCKET {
            unsafe {
                closesocket(self.sock);
            }
            self.sock = INVALID_SOCKET;
        }
    }
}

impl Read for WindowsRfcommStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let len = buf.len().min(i32::MAX as usize) as i32;
        let rc = unsafe { recv(self.sock, buf.as_mut_ptr(), len, 0) };
        if rc == SOCKET_ERROR {
            let err = unsafe { WSAGetLastError() };
            if err == WSAETIMEDOUT {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "Winsock RFCOMM recv timed out",
                ));
            }
            return Err(io::Error::from_raw_os_error(err));
        }
        Ok(rc as usize)
    }
}

impl Write for WindowsRfcommStream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let len = buf.len().min(i32::MAX as usize) as i32;
        let rc = unsafe { send(self.sock, buf.as_ptr(), len, 0) };
        if rc == SOCKET_ERROR {
            let err = unsafe { WSAGetLastError() };
            return Err(io::Error::from_raw_os_error(err));
        }
        Ok(rc as usize)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl RfcommStream for WindowsRfcommStream {
    fn read_with_timeout(&mut self, buf: &mut [u8], timeout: Duration) -> io::Result<usize> {
        let mut read_set: FD_SET = unsafe { zeroed() };
        read_set.fd_count = 1;
        read_set.fd_array[0] = self.sock;

        let tv = TIMEVAL {
            tv_sec: timeout.as_secs().min(i32::MAX as u64) as i32,
            tv_usec: timeout.subsec_micros() as i32,
        };

        let ready = unsafe { select(0, &mut read_set, null_mut(), null_mut(), &tv) };
        if ready == SOCKET_ERROR {
            let err = unsafe { WSAGetLastError() };
            return Err(io::Error::from_raw_os_error(err));
        }
        if ready == 0 {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "Winsock RFCOMM select timed out",
            ));
        }
        self.read(buf)
    }
}

fn connect_rfcomm_windows(mac_address: &str, channel: u8, timeout: Duration) -> Result<SOCKET> {
    let bt_addr = parse_mac_u64(mac_address)?;
    let mut last_error = None;

    for attempt in 0..3 {
        let sock = unsafe { socket(AF_BTH as i32, SOCK_STREAM, BTHPROTO_RFCOMM as i32) };
        if sock == INVALID_SOCKET {
            let err = unsafe { WSAGetLastError() };
            last_error = Some(anyhow!("failed to create Winsock RFCOMM socket (WSA {err})"));
            continue;
        }

        let timeout_ms: u32 = timeout.as_millis().min(u32::MAX as u128) as u32;
        unsafe {
            let _ = setsockopt(
                sock,
                SOL_SOCKET,
                SO_RCVTIMEO,
                &timeout_ms as *const u32 as *const u8,
                size_of::<u32>() as i32,
            );
            let _ = setsockopt(
                sock,
                SOL_SOCKET,
                SO_SNDTIMEO,
                &timeout_ms as *const u32 as *const u8,
                size_of::<u32>() as i32,
            );
        }

        let addr = SockAddrBth {
            address_family: AF_BTH,
            bt_addr,
            service_class_id: GUID_ZERO,
            port: u32::from(channel),
        };

        let rc = unsafe {
            connect(
                sock,
                &addr as *const SockAddrBth as *const _,
                size_of::<SockAddrBth>() as i32,
            )
        };

        if rc == 0 {
            return Ok(sock);
        }

        let err = unsafe { WSAGetLastError() };
        unsafe {
            closesocket(sock);
        }

        last_error = Some(anyhow!(
            "Windows RFCOMM connect to {mac_address} channel {channel} failed (WSA error {err})"
        ));
        if attempt < 2 {
            thread::sleep(Duration::from_millis(350));
        }
    }

    Err(last_error.unwrap_or_else(|| anyhow!("Windows RFCOMM connect failed")))
}

fn utf16_cstr_to_string(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end]).trim().to_string()
}
