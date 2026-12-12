use serde::Deserialize;
use std::str::FromStr;
use tauri::State;
use ugreen_core::{
    AncDepth, AncMode, EqPreset, LogEntry, ManualConnectOptions, PromptLanguage, ProtocolType,
    RawCommandResult, StateSnapshot,
};

use crate::error::{AppError, ErrorCode};
use crate::state::SharedAppState;

#[derive(Deserialize)]
pub struct ManualConnectRequest {
    pub mac_address: String,
    pub protocol: String,
    pub rfcomm_channel: Option<u8>,
    pub name: Option<String>,
}

#[tauri::command]
pub async fn app_get_state(state: State<'_, SharedAppState>) -> Result<StateSnapshot, AppError> {
    state.run_blocking(|svc| Ok(svc.snapshot())).await
}

#[tauri::command]
pub async fn app_set_demo_mode(
    state: State<'_, SharedAppState>,
    enabled: bool,
) -> Result<StateSnapshot, AppError> {
    state
        .run_blocking(move |svc| Ok(svc.set_demo_mode(enabled)))
        .await
}

#[tauri::command]
pub async fn bluetooth_scan_start(
    state: State<'_, SharedAppState>,
) -> Result<StateSnapshot, AppError> {
    state.scan_start().await
}

#[tauri::command]
pub async fn bluetooth_scan_stop(
    state: State<'_, SharedAppState>,
) -> Result<StateSnapshot, AppError> {
    state.scan_stop().await
}

#[tauri::command]
pub async fn bluetooth_connect(
    state: State<'_, SharedAppState>,
    device_id: String,
) -> Result<StateSnapshot, AppError> {
    let cb_factory = state.inner().clone();
    state
        .run_blocking(move |svc| {
            let snap = svc.connect(&device_id).map_err(AppError::from_anyhow)?;
            // Start persistent RFCOMM session so physical button pushes (0x85 0x86 0x87) update live.
            if snap.capabilities.can_query_info {
                svc.start_live_session(cb_factory.unsolicited_callback(snap.id.clone()));
                let _ = svc.query_info(None);
                let _ = svc.query_firmware();
            }
            Ok(svc.snapshot())
        })
        .await
}

#[tauri::command]
pub async fn bluetooth_connect_manual(
    state: State<'_, SharedAppState>,
    request: ManualConnectRequest,
) -> Result<StateSnapshot, AppError> {
    let cb_factory = state.inner().clone();
    state
        .run_blocking(move |svc| {
            let protocol =
                ProtocolType::from_str(&request.protocol).map_err(AppError::from_anyhow)?;
            let snap = svc
                .connect_manual(ManualConnectOptions {
                    mac_address: request.mac_address,
                    protocol,
                    rfcomm_channel: request.rfcomm_channel,
                    name: request.name,
                })
                .map_err(AppError::from_anyhow)?;
            if snap.capabilities.can_query_info {
                svc.start_live_session(cb_factory.unsolicited_callback(snap.id.clone()));
                let _ = svc.query_info(None);
                let _ = svc.query_firmware();
            }
            Ok(svc.snapshot())
        })
        .await
}

#[tauri::command]
pub async fn bluetooth_disconnect(
    state: State<'_, SharedAppState>,
) -> Result<StateSnapshot, AppError> {
    state.run_blocking(|svc| Ok(svc.disconnect())).await
}

#[tauri::command]
pub async fn bluetooth_send_raw(
    state: State<'_, SharedAppState>,
    hex_payload: String,
) -> Result<RawCommandResult, AppError> {
    state
        .run_blocking(move |svc| {
            svc.send_raw_hex(&hex_payload)
                .map_err(AppError::from_anyhow)
        })
        .await
}

#[tauri::command]
pub async fn device_query_info(
    state: State<'_, SharedAppState>,
    include_max_packet_length: Option<bool>,
) -> Result<StateSnapshot, AppError> {
    state
        .run_blocking(move |svc| {
            svc.query_info(include_max_packet_length)
                .map_err(AppError::from_anyhow)
        })
        .await
}

#[tauri::command]
pub async fn device_query_firmware(
    state: State<'_, SharedAppState>,
) -> Result<StateSnapshot, AppError> {
    state
        .run_blocking(|svc| svc.query_firmware().map_err(AppError::from_anyhow))
        .await
}

#[tauri::command]
pub async fn device_set_anc_mode(
    state: State<'_, SharedAppState>,
    mode: AncMode,
    depth: Option<AncDepth>,
) -> Result<StateSnapshot, AppError> {
    state
        .run_blocking(move |svc| {
            svc.set_anc_mode(mode, depth)
                .map_err(AppError::from_anyhow)
        })
        .await
}

#[tauri::command]
pub async fn device_set_eq_mode(
    state: State<'_, SharedAppState>,
    mode: EqPreset,
) -> Result<StateSnapshot, AppError> {
    state
        .run_blocking(move |svc| svc.set_eq_mode(mode).map_err(AppError::from_anyhow))
        .await
}

#[tauri::command]
pub async fn device_set_prompt_language(
    state: State<'_, SharedAppState>,
    value: PromptLanguage,
) -> Result<StateSnapshot, AppError> {
    state
        .run_blocking(move |svc| {
            svc.set_prompt_language(value)
                .map_err(AppError::from_anyhow)
        })
        .await
}

#[tauri::command]
pub async fn device_set_prompt_volume(
    state: State<'_, SharedAppState>,
    value: u8,
) -> Result<StateSnapshot, AppError> {
    state
        .run_blocking(move |svc| {
            svc.set_prompt_volume(value)
                .map_err(AppError::from_anyhow)
        })
        .await
}

#[tauri::command]
pub async fn device_set_wear_detection(
    state: State<'_, SharedAppState>,
    enabled: bool,
) -> Result<StateSnapshot, AppError> {
    state
        .run_blocking(move |svc| {
            svc.set_wear_detection(enabled)
                .map_err(AppError::from_anyhow)
        })
        .await
}

#[tauri::command]
pub async fn device_set_game_mode(
    state: State<'_, SharedAppState>,
    enabled: bool,
) -> Result<StateSnapshot, AppError> {
    state
        .run_blocking(move |svc| {
            svc.set_game_mode(enabled)
                .map_err(AppError::from_anyhow)
        })
        .await
}

#[tauri::command]
pub async fn device_set_dual_connect(
    state: State<'_, SharedAppState>,
    enabled: bool,
) -> Result<StateSnapshot, AppError> {
    state
        .run_blocking(move |svc| {
            svc.set_dual_connect(enabled)
                .map_err(AppError::from_anyhow)
        })
        .await
}

#[tauri::command]
pub async fn device_set_spatial_audio(
    state: State<'_, SharedAppState>,
    enabled: bool,
) -> Result<StateSnapshot, AppError> {
    state
        .run_blocking(move |svc| {
            svc.set_spatial_audio(enabled)
                .map_err(AppError::from_anyhow)
        })
        .await
}

#[tauri::command]
pub async fn device_set_high_quality(
    state: State<'_, SharedAppState>,
    enabled: bool,
) -> Result<StateSnapshot, AppError> {
    state
        .run_blocking(move |svc| {
            svc.set_high_quality(enabled)
                .map_err(AppError::from_anyhow)
        })
        .await
}

#[tauri::command]
pub async fn device_factory_reset(
    state: State<'_, SharedAppState>,
    confirm: bool,
) -> Result<StateSnapshot, AppError> {
    if !confirm {
        return Err(AppError::new(
            ErrorCode::ConfirmationRequired,
            "Factory reset requires explicit confirmation",
        ));
    }
    state
        .run_blocking(|svc| svc.factory_reset(true).map_err(AppError::from_anyhow))
        .await
}

#[tauri::command]
pub async fn logs_get_all(state: State<'_, SharedAppState>) -> Result<Vec<LogEntry>, AppError> {
    state.run_blocking(|svc| Ok(svc.all_logs())).await
}

#[tauri::command]
pub async fn logs_clear(state: State<'_, SharedAppState>) -> Result<(), AppError> {
    state
        .run_blocking(|svc| {
            svc.clear_logs();
            Ok(())
        })
        .await
}
