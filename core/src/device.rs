use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::protocol::{
    DecodedFrame, DeviceCapabilities, FeatureSupport, ProtocolCommand, ProtocolType,
};

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceOrigin {
    Discovered,
    Manual,
    Demo,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CatalogMatchKind {
    ExactModel,
    GenericUgreen,
    Manual,
    Demo,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AdapterState {
    pub available: bool,
    pub powered: bool,
    pub backend_name: String,
    pub demo_mode: bool,
    pub detail: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LogEntry {
    pub ts: String,
    pub level: String,
    pub message: String,
    pub details: Value,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StateSnapshot {
    pub scanning: bool,
    pub connected: bool,
    pub demo_mode: bool,
    pub adapter: AdapterState,
    pub discovered_devices: Vec<DeviceSnapshot>,
    pub active_device: Option<DeviceSnapshot>,
    pub logs: Vec<LogEntry>,
}

#[derive(Clone, Debug)]
pub struct Device {
    pub id: String,
    pub device_name: String,
    pub device_unique_code: String,
    pub product_serial_no: String,
    pub mac_address: String,
    pub box_mac: Option<String>,
    pub protocol_type: ProtocolType,
    pub rfcomm_channel: u8,
    pub rfcomm_channel_overridden: bool,
    pub origin: DeviceOrigin,
    pub match_kind: CatalogMatchKind,
    pub connected_in_os: bool,
    pub state_synced: bool,
    pub firmware_version: String,
    pub hardware_version: String,
    pub battery_left: Option<u8>,
    pub battery_right: Option<u8>,
    pub battery_box: Option<u8>,
    pub has_box: bool,
    pub in_box: Option<bool>,
    pub is_over_ear_headphones: bool,
    pub anc_mode: String,
    pub anc_depth: u8,
    pub anc_depth_label: String,
    pub eq_mode: String,
    pub prompt_language: String,
    pub prompt_volume: u8,
    pub wear_detection: bool,
    pub game_mode: bool,
    pub spatial_audio: bool,
    pub dual_link: bool,
    pub high_quality: bool,
    pub wind_noise: bool,
    pub audio_share: bool,
    pub ai_enabled: bool,
    pub features: FeatureSupport,
}

impl Device {
    #[allow(clippy::too_many_arguments)]
    pub fn from_runtime(
        id: String,
        device_name: String,
        protocol_type: ProtocolType,
        mac_address: String,
        product_serial_no: impl Into<String>,
        device_unique_code: impl Into<String>,
        has_box: bool,
        is_over_ear_headphones: bool,
        origin: DeviceOrigin,
        match_kind: CatalogMatchKind,
        rfcomm_channel: u8,
        connected_in_os: bool,
    ) -> Self {
        let definition = protocol_type.definition();
        Self {
            id,
            device_name,
            device_unique_code: device_unique_code.into(),
            product_serial_no: product_serial_no.into(),
            mac_address,
            box_mac: None,
            protocol_type,
            rfcomm_channel,
            rfcomm_channel_overridden: origin == DeviceOrigin::Manual,
            origin,
            match_kind,
            connected_in_os,
            state_synced: false,
            firmware_version: "unknown".into(),
            hardware_version: "unknown".into(),
            battery_left: None,
            battery_right: None,
            battery_box: None,
            has_box,
            in_box: None,
            is_over_ear_headphones,
            anc_mode: "off".into(),
            anc_depth: 0,
            anc_depth_label: "off".into(),
            eq_mode: "classic".into(),
            prompt_language: "Unknown".into(),
            prompt_volume: 8,
            wear_detection: false,
            game_mode: false,
            spatial_audio: false,
            dual_link: false,
            high_quality: false,
            wind_noise: false,
            audio_share: false,
            ai_enabled: false,
            features: definition.supports,
        }
    }

    pub fn capabilities(&self) -> DeviceCapabilities {
        self.protocol_type.capabilities()
    }

    pub fn snapshot(&self, connected: bool) -> DeviceSnapshot {
        let primary_battery = if self.is_over_ear_headphones {
            self.battery_right.or(self.battery_left)
        } else {
            None
        };

        DeviceSnapshot {
            id: self.id.clone(),
            device_name: self.device_name.clone(),
            device_unique_code: self.device_unique_code.clone(),
            product_serial_no: self.product_serial_no.clone(),
            mac_address: self.mac_address.clone(),
            box_mac: self.box_mac.clone(),
            protocol_type: self.protocol_type.id(),
            protocol_name: self.protocol_type.name().to_string(),
            rfcomm_channel: self.rfcomm_channel,
            origin: self.origin,
            match_kind: self.match_kind,
            connected_in_os: self.connected_in_os,
            state_synced: self.state_synced,
            connected,
            firmware_version: self.firmware_version.clone(),
            hardware_version: self.hardware_version.clone(),
            battery_left: self.battery_left,
            battery_right: self.battery_right,
            battery_box: self.battery_box,
            battery_primary: primary_battery,
            has_box: self.has_box,
            in_box: self.in_box,
            is_over_ear_headphones: self.is_over_ear_headphones,
            anc_mode: self.anc_mode.clone(),
            anc_depth: self.anc_depth,
            anc_depth_label: self.anc_depth_label.clone(),
            eq_mode: self.eq_mode.clone(),
            prompt_language: self.prompt_language.clone(),
            prompt_volume: self.prompt_volume,
            wear_detection: self.wear_detection,
            game_mode: self.game_mode,
            spatial_audio: self.spatial_audio,
            dual_link: self.dual_link,
            high_quality: self.high_quality,
            wind_noise: self.wind_noise,
            audio_share: self.audio_share,
            ai_enabled: self.ai_enabled,
            features: self.features.clone(),
            capabilities: self.capabilities(),
        }
    }

    pub fn factory_reset(&mut self) {
        self.anc_mode = "off".into();
        self.anc_depth = 0;
        self.anc_depth_label = "off".into();
        self.eq_mode = "classic".into();
        self.prompt_language = "English".into();
        self.prompt_volume = 8;
        self.wear_detection = false;
        self.game_mode = false;
        self.spatial_audio = false;
        self.dual_link = false;
        self.high_quality = false;
        self.wind_noise = false;
        self.audio_share = false;
        self.ai_enabled = false;
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DeviceSnapshot {
    pub id: String,
    pub device_name: String,
    pub device_unique_code: String,
    pub product_serial_no: String,
    pub mac_address: String,
    pub box_mac: Option<String>,
    pub protocol_type: u8,
    pub protocol_name: String,
    pub rfcomm_channel: u8,
    pub origin: DeviceOrigin,
    pub match_kind: CatalogMatchKind,
    pub connected_in_os: bool,
    pub state_synced: bool,
    pub connected: bool,
    pub firmware_version: String,
    pub hardware_version: String,
    pub battery_left: Option<u8>,
    pub battery_right: Option<u8>,
    pub battery_box: Option<u8>,
    pub battery_primary: Option<u8>,
    pub has_box: bool,
    pub in_box: Option<bool>,
    pub is_over_ear_headphones: bool,
    pub anc_mode: String,
    pub anc_depth: u8,
    pub anc_depth_label: String,
    pub eq_mode: String,
    pub prompt_language: String,
    pub prompt_volume: u8,
    pub wear_detection: bool,
    pub game_mode: bool,
    pub spatial_audio: bool,
    pub dual_link: bool,
    pub high_quality: bool,
    pub wind_noise: bool,
    pub audio_share: bool,
    pub ai_enabled: bool,
    pub features: FeatureSupport,
    pub capabilities: DeviceCapabilities,
}

/// Applies decoded state fields from either a command response or an unsolicited hardware report
/// (such as UG1 `0x85 0x86 0x87` physical button pushes) into `device`.
pub fn apply_frame_fields_to_device(device: &mut Device, response: &DecodedFrame) {
    if let Some(name) = response.data.get("deviceName").and_then(Value::as_str)
        && !name.is_empty()
    {
        device.device_name = name.to_string();
    }
    if let Some(version) = response.data.get("firmwareVersion").and_then(Value::as_str) {
        device.firmware_version = version.to_string();
    }
    if let Some(anc_mode) = response.data.get("ancMode").and_then(Value::as_str)
        && anc_mode != "unknown"
    {
        device.anc_mode = anc_mode.to_string();
        device.features.anc = true;
        if anc_mode == "off" || anc_mode == "transparent" {
            device.anc_depth = 0;
            device.anc_depth_label = anc_mode.to_string();
        }
    }
    if let Some(anc_depth) = response.data.get("ancDepth").and_then(Value::as_str)
        && anc_depth != "unknown"
        && device.anc_mode == "adaptive"
    {
        device.anc_depth = anc_depth_label_to_u8(anc_depth);
        device.anc_depth_label = anc_depth.to_string();
    }
    if let Some(eq_mode) = response.data.get("eqMode").and_then(Value::as_str) {
        device.eq_mode = eq_mode.to_string();
        device.features.eq = true;
    }
    if let Some(language) = response.data.get("promptLanguage").and_then(Value::as_str) {
        device.prompt_language = language.to_string();
    }
    if let Some(volume) = response.data.get("promptVolume").and_then(Value::as_u64) {
        device.prompt_volume = volume as u8;
    }
    if let Some(in_box) = response.data.get("inBox").and_then(Value::as_bool) {
        // Track live case presence separately without mutating static `has_box`.
        device.in_box = Some(in_box);
    }
    if let Some(dual_link) = response.data.get("dualLink").and_then(Value::as_bool) {
        device.dual_link = dual_link;
        device.features.dual_link = true;
    }
    if let Some(spatial) = response.data.get("spatialAudio").and_then(Value::as_bool) {
        device.spatial_audio = spatial;
        device.features.spatial_audio = true;
    }
    if let Some(game_mode) = response.data.get("gameMode").and_then(Value::as_bool) {
        device.game_mode = game_mode;
        device.features.game_mode = true;
    }
    if let Some(high_quality) = response.data.get("highQuality").and_then(Value::as_bool) {
        device.high_quality = high_quality;
        device.features.high_quality = true;
    }
    if let Some(audio_share) = response.data.get("audioShare").and_then(Value::as_bool) {
        device.audio_share = audio_share;
        device.features.audio_share = true;
    }
    if let Some(wear_detection) = response.data.get("wearDetection").and_then(Value::as_bool) {
        device.wear_detection = wear_detection;
        device.features.wear_detection = true;
    }
    if let Some(wind_noise) = response.data.get("windNoise").and_then(Value::as_bool) {
        device.wind_noise = wind_noise;
        device.features.wind_noise = true;
    }
    if let Some(box_mac) = response.data.get("boxMac").and_then(Value::as_str) {
        // Store charging-case MAC separately so RFCOMM target `mac_address` is never overwritten.
        device.box_mac = Some(box_mac.to_string());
    }
    if let Some(battery) = response.data.get("battery").and_then(Value::as_object) {
        if let Some(left) = battery.get("left").and_then(Value::as_u64) {
            device.battery_left = Some(left as u8);
        }
        if let Some(right) = battery.get("right").and_then(Value::as_u64) {
            device.battery_right = Some(right as u8);
        }
        if let Some(box_level) = battery.get("box").and_then(Value::as_u64) {
            device.battery_box = Some(box_level as u8);
        }
    }
    if response.data.get("findLeft").is_some() || response.data.get("findRight").is_some() {
        device.features.find = true;
    }
}

/// Applies an unsolicited hardware notification frame to `device` and returns the parsed delta.
pub fn apply_unsolicited_frame_to_device(device: &mut Device, frame: &DecodedFrame) -> Value {
    apply_frame_fields_to_device(device, frame);
    device.state_synced = true;
    frame.data.clone()
}

pub fn apply_response_to_device(
    device: &mut Device,
    command: &ProtocolCommand,
    response: &DecodedFrame,
) -> Value {
    apply_frame_fields_to_device(device, response);

    match command {
        ProtocolCommand::QueryInfo { .. } => {
            if response.success {
                device.state_synced = true;
            }
            response.data.clone()
        }
        ProtocolCommand::QueryFirmware => response.data.clone(),
        ProtocolCommand::SetAnc { mode, depth } => {
            if response.data.get("ancMode").is_none() {
                device.anc_mode = mode.as_str().to_string();
            }
            if let Some(depth_value) = depth {
                device.anc_mode = "adaptive".to_string();
                device.anc_depth = depth_value.level();
                device.anc_depth_label = depth_value.as_str().to_string();
            } else if response.data.get("ancDepth").is_none() {
                device.anc_depth = 0;
                device.anc_depth_label = mode.as_str().to_string();
            }
            json!({
                "ancMode": device.anc_mode,
                "ancDepth": device.anc_depth,
                "ancDepthLabel": device.anc_depth_label,
                "success": response.success
            })
        }
        ProtocolCommand::SetEq { mode } => {
            if response.data.get("eqMode").is_none() {
                device.eq_mode = mode.as_str().to_string();
            }
            json!({ "eqMode": device.eq_mode, "success": response.success })
        }
        ProtocolCommand::SetPromptLanguage { value } => {
            if response.data.get("promptLanguage").is_none() {
                device.prompt_language = value.as_str().to_string();
            }
            json!({ "promptLanguage": device.prompt_language, "success": response.success })
        }
        ProtocolCommand::SetPromptVolume { value } => {
            if response.data.get("promptVolume").is_none() {
                device.prompt_volume = *value;
            }
            json!({ "promptVolume": device.prompt_volume, "success": response.success })
        }
        ProtocolCommand::SetWearDetection { enabled } => {
            if response.data.get("wearDetection").is_none() {
                device.wear_detection = *enabled;
            }
            json!({ "wearDetection": device.wear_detection, "success": response.success })
        }
        ProtocolCommand::SetGameMode { enabled } => {
            if response.data.get("gameMode").is_none() {
                device.game_mode = *enabled;
            }
            if *enabled && device.high_quality {
                device.high_quality = false;
            }
            json!({
                "gameMode": device.game_mode,
                "highQuality": device.high_quality,
                "success": response.success
            })
        }
        ProtocolCommand::SetDualConnect { enabled } => {
            if response.data.get("dualLink").is_none() {
                device.dual_link = *enabled;
            }
            if *enabled && device.high_quality {
                device.high_quality = false;
            }
            json!({
                "dualLink": device.dual_link,
                "highQuality": device.high_quality,
                "success": response.success
            })
        }
        ProtocolCommand::SetSpatialAudio { enabled } => {
            if response.data.get("spatialAudio").is_none() {
                device.spatial_audio = *enabled;
            }
            json!({ "spatialAudio": device.spatial_audio, "success": response.success })
        }
        ProtocolCommand::SetHighQuality { enabled } => {
            device.high_quality = *enabled;
            if *enabled {
                device.dual_link = false;
                device.game_mode = false;
            }
            json!({
                "highQuality": device.high_quality,
                "dualLink": device.dual_link,
                "gameMode": device.game_mode,
                "success": response.success
            })
        }
        ProtocolCommand::FactoryReset => {
            device.factory_reset();
            json!({ "status": "factory_reset", "success": response.success })
        }
    }
}

pub fn anc_depth_label_to_u8(label: &str) -> u8 {
    match label.to_ascii_lowercase().as_str() {
        "light" => 1,
        "medium" => 2,
        "deep" => 3,
        _ => 0,
    }
}
