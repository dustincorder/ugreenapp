use serde::Serialize;

#[derive(Copy, Clone, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    BluetoothUnavailable,
    DeviceNotFound,
    NotConnected,
    UnsupportedProtocol,
    UnsupportedFeature,
    TransportError,
    ValidationError,
    ConfirmationRequired,
    InternalError,
}

#[derive(Clone, Debug, Serialize)]
pub struct AppError {
    pub code: ErrorCode,
    pub message: String,
    pub detail: Option<String>,
}

impl AppError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            detail: None,
        }
    }

    pub fn from_anyhow(err: anyhow::Error) -> Self {
        let msg = err.to_string();
        let lower = msg.to_ascii_lowercase();
        let code = if lower.contains("not yet supported") || lower.contains("ug3") {
            ErrorCode::UnsupportedProtocol
        } else if lower.contains("not implemented yet") {
            ErrorCode::UnsupportedFeature
        } else if lower.contains("no active device") {
            ErrorCode::NotConnected
        } else if lower.contains("not found") || lower.contains("disappeared") {
            ErrorCode::DeviceNotFound
        } else if lower.contains("confirmation") || lower.contains("destructive") {
            ErrorCode::ConfirmationRequired
        } else if lower.contains("invalid") || lower.contains("must be between") {
            ErrorCode::ValidationError
        } else if lower.contains("bluetoothctl") || lower.contains("no active windows bluetooth") {
            ErrorCode::BluetoothUnavailable
        } else if lower.contains("transport") || lower.contains("rfcomm") || lower.contains("rcsp")
        {
            ErrorCode::TransportError
        } else {
            ErrorCode::InternalError
        };

        Self {
            code,
            message: msg,
            detail: None,
        }
    }
}
