use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter};
use tokio::sync::mpsc;
use ugreen_core::{DecodedFrame, DeviceService, ServiceEvent, StateSnapshot};

use crate::error::{AppError, ErrorCode};

#[derive(Clone)]
pub struct SharedAppState {
    service: Arc<Mutex<DeviceService>>,
    scan_cancel: Arc<AtomicBool>,
    scan_generation: Arc<AtomicU64>,
    unsolicited_tx: mpsc::UnboundedSender<(String, DecodedFrame)>,
}

impl SharedAppState {
    /// Initializes app state purely in memory (<1 ms) with zero blocking Bluetooth/subprocess I/O
    /// so the GTK/WebKit main event loop starts immediately without triggering "Not Responding".
    pub fn new(app: AppHandle) -> Self {
        let mut service = DeviceService::new();

        service.set_event_sink(Box::new(move |event| match event {
            ServiceEvent::AdapterStateChanged(adapter) => {
                let _ = app.emit("bluetooth.adapter_state_changed", adapter);
            }
            ServiceEvent::DeviceDiscovered(device) => {
                let _ = app.emit("bluetooth.device_discovered", device);
            }
            ServiceEvent::ConnectionChanged {
                connected,
                active_device_id,
                device,
            } => {
                let _ = app.emit(
                    "bluetooth.connection_changed",
                    serde_json::json!({
                        "connected": connected,
                        "active_device_id": active_device_id,
                        "device": device,
                    }),
                );
            }
            ServiceEvent::DataReceived {
                command,
                raw_hex,
                data,
                ts,
            } => {
                let _ = app.emit(
                    "bluetooth.data_received",
                    serde_json::json!({
                        "command": command,
                        "raw_hex": raw_hex,
                        "data": data,
                        "ts": ts,
                    }),
                );
            }
            ServiceEvent::LogEntry(entry) => {
                let _ = app.emit("app.log_entry", entry);
            }
            ServiceEvent::StateUpdated(snapshot) => {
                let _ = app.emit("app.state_updated", snapshot);
            }
        }));

        let service = Arc::new(Mutex::new(service));
        let (unsolicited_tx, mut unsolicited_rx) =
            mpsc::unbounded_channel::<(String, DecodedFrame)>();

        // Dedicated non-blocking consumer for unsolicited hardware button frames (0x85 0x86 0x87).
        // Decoupling via channel guarantees the RFCOMM reader thread can never deadlock with outbound commands.
        let service_for_push = Arc::clone(&service);
        tauri::async_runtime::spawn(async move {
            while let Some((device_id, frame)) = unsolicited_rx.recv().await {
                let svc = Arc::clone(&service_for_push);
                let _ = tokio::task::spawn_blocking(move || {
                    if let Ok(mut guard) = svc.lock() {
                        guard.apply_unsolicited_frame(&device_id, frame);
                    }
                })
                .await;
            }
        });

        Self {
            service,
            scan_cancel: Arc::new(AtomicBool::new(false)),
            scan_generation: Arc::new(AtomicU64::new(0)),
            unsolicited_tx,
        }
    }

    /// Creates a non-blocking callback for `DeviceService::start_live_session`.
    pub fn unsolicited_callback(&self, device_id: String) -> ugreen_core::UnsolicitedCallback {
        let tx = self.unsolicited_tx.clone();
        Arc::new(move |frame: DecodedFrame| {
            let _ = tx.send((device_id.clone(), frame));
        })
    }

    /// Runs a blocking protocol operation on Tokio's blocking pool while serializing `DeviceService`.
    pub async fn run_blocking<F, T>(&self, op: F) -> Result<T, AppError>
    where
        F: FnOnce(&mut DeviceService) -> Result<T, AppError> + Send + 'static,
        T: Send + 'static,
    {
        let service = Arc::clone(&self.service);
        tokio::task::spawn_blocking(move || {
            let mut guard = service.lock().map_err(|_| {
                AppError::new(ErrorCode::InternalError, "device service lock poisoned")
            })?;
            op(&mut guard)
        })
        .await
        .map_err(|err| {
            AppError::new(
                ErrorCode::InternalError,
                format!("worker task failed: {err}"),
            )
        })?
    }

    /// Runs Bluetooth discovery completely OUTSIDE `Mutex<DeviceService>` with an `AtomicBool`
    /// cancellation token so `scan_stop` (and all other commands) remain immediately responsive.
    pub async fn scan_start(&self) -> Result<StateSnapshot, AppError> {
        let my_gen = self.scan_generation.fetch_add(1, Ordering::SeqCst) + 1;
        self.scan_cancel.store(false, Ordering::SeqCst);

        let probe = self
            .run_blocking(|svc| {
                let (_, probe) = svc.begin_scan();
                Ok(probe)
            })
            .await?;

        let cancel = Arc::clone(&self.scan_cancel);
        let (adapter, discovered) = tokio::task::spawn_blocking(move || {
            let adapter = probe.adapter_state(&cancel);
            if cancel.load(Ordering::SeqCst) {
                return (adapter, Err(anyhow::anyhow!("scan cancelled")));
            }
            let discovered = probe.discover_devices(&cancel);
            (adapter, discovered)
        })
        .await
        .map_err(|err| {
            AppError::new(
                ErrorCode::InternalError,
                format!("discovery task failed: {err}"),
            )
        })?;

        // If cancelled or superseded by a newer scan, avoid clobbering state or surfacing an error.
        if self.scan_cancel.load(Ordering::SeqCst)
            || self.scan_generation.load(Ordering::SeqCst) != my_gen
        {
            return self.run_blocking(|svc| Ok(svc.snapshot())).await;
        }

        self.run_blocking(move |svc| {
            svc.finish_scan(adapter, discovered)
                .map_err(AppError::from_anyhow)
        })
        .await
    }

    /// Cancels any in-flight scan immediately (killing subprocesses via the `AtomicBool` flag)
    /// without waiting for the scan to finish.
    pub async fn scan_stop(&self) -> Result<StateSnapshot, AppError> {
        self.scan_cancel.store(true, Ordering::SeqCst);
        self.scan_generation.fetch_add(1, Ordering::SeqCst);
        self.run_blocking(|svc| Ok(svc.scan_stop())).await
    }
}
