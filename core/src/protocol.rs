use anyhow::{Result, anyhow};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::fmt;
use std::str::FromStr;

/// Protocol families discovered from the UGREEN Hermes bundle.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProtocolType {
    Ug1 = 1,
    Ug2 = 2,
    Ug3 = 3,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProtocolSupportLevel {
    Full,
    Partial,
    Unsupported,
}

impl ProtocolType {
    pub fn id(self) -> u8 {
        self as u8
    }

    pub fn name(self) -> &'static str {
        match self {
            ProtocolType::Ug1 => "UG1",
            ProtocolType::Ug2 => "UG2",
            ProtocolType::Ug3 => "UG3",
        }
    }

    /// Forgiving normalization matching Hermes `normalizeProtocolType`:
    /// `1 -> UG1`, `2 | 4 -> UG2` (legacy Zhongke Lanxun), `3 -> UG3`, fallback -> `UG1`.
    pub fn normalize_id(raw: u8) -> Self {
        match raw {
            1 => ProtocolType::Ug1,
            2 | 4 => ProtocolType::Ug2,
            3 => ProtocolType::Ug3,
            _ => ProtocolType::Ug1,
        }
    }

    pub fn normalize_name(name: &str) -> Self {
        Self::from_str(name).unwrap_or(ProtocolType::Ug1)
    }

    pub fn support_level(self) -> ProtocolSupportLevel {
        match self {
            ProtocolType::Ug1 => ProtocolSupportLevel::Full,
            ProtocolType::Ug2 => ProtocolSupportLevel::Partial,
            ProtocolType::Ug3 => ProtocolSupportLevel::Unsupported,
        }
    }

    pub fn definition(&self) -> ProtocolDefinition {
        match self {
            ProtocolType::Ug1 => ProtocolDefinition {
                name: "UG1",
                supports: FeatureSupport {
                    anc: true,
                    game_mode: true,
                    eq: true,
                    dual_link: true,
                    find: true,
                    spatial_audio: true,
                    wear_detection: false,
                    high_quality: true,
                    wind_noise: false,
                    audio_share: false,
                    ai: false,
                },
            },
            ProtocolType::Ug2 => ProtocolDefinition {
                name: "UG2",
                supports: FeatureSupport {
                    anc: true,
                    game_mode: true,
                    eq: true,
                    dual_link: true,
                    find: true,
                    spatial_audio: true,
                    wear_detection: false,
                    high_quality: true,
                    wind_noise: true,
                    audio_share: false,
                    ai: false,
                },
            },
            ProtocolType::Ug3 => ProtocolDefinition {
                name: "UG3",
                supports: FeatureSupport {
                    anc: true,
                    game_mode: true,
                    eq: true,
                    dual_link: true,
                    find: true,
                    spatial_audio: true,
                    wear_detection: true,
                    high_quality: true,
                    wind_noise: true,
                    audio_share: true,
                    ai: true,
                },
            },
        }
    }

    /// Capabilities actually implemented by `ugreen_core` for this protocol.
    pub fn capabilities(self) -> DeviceCapabilities {
        match self {
            ProtocolType::Ug1 => DeviceCapabilities {
                support_level: ProtocolSupportLevel::Full,
                can_query_info: true,
                can_query_firmware: true,
                can_set_anc: true,
                can_set_anc_depth: true,
                can_set_eq: true,
                can_set_prompt_language: true,
                can_set_prompt_volume: true,
                can_set_game_mode: true,
                can_set_dual_link: true,
                can_set_spatial_audio: true,
                can_set_high_quality: true,
                can_set_wear_detection: true,
                can_factory_reset: true,
            },
            ProtocolType::Ug2 => DeviceCapabilities {
                support_level: ProtocolSupportLevel::Partial,
                can_query_info: true,
                can_query_firmware: true,
                can_set_anc: true,
                can_set_anc_depth: true,
                can_set_eq: true,
                can_set_prompt_language: true,
                can_set_prompt_volume: true,
                can_set_game_mode: false,
                can_set_dual_link: false,
                can_set_spatial_audio: false,
                can_set_high_quality: false,
                can_set_wear_detection: false,
                can_factory_reset: true,
            },
            ProtocolType::Ug3 => DeviceCapabilities {
                support_level: ProtocolSupportLevel::Unsupported,
                can_query_info: false,
                can_query_firmware: false,
                can_set_anc: false,
                can_set_anc_depth: false,
                can_set_eq: false,
                can_set_prompt_language: false,
                can_set_prompt_volume: false,
                can_set_game_mode: false,
                can_set_dual_link: false,
                can_set_spatial_audio: false,
                can_set_high_quality: false,
                can_set_wear_detection: false,
                can_factory_reset: false,
            },
        }
    }
}

impl fmt::Display for ProtocolType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl FromStr for ProtocolType {
    type Err = anyhow::Error;

    fn from_str(s: &str) -> Result<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "1" | "ug1" | "universal" | "ugreen_universal" => Ok(ProtocolType::Ug1),
            "2" | "ug2" | "4" | "magic" | "zhongke_lanxun" => Ok(ProtocolType::Ug2),
            "3" | "ug3" | "standard" | "ug_universal_protocol" => Ok(ProtocolType::Ug3),
            other => Err(anyhow!(
                "invalid protocol `{other}`; expected ug1, ug2, or ug3"
            )),
        }
    }
}

pub struct ProtocolDefinition {
    pub name: &'static str,
    pub supports: FeatureSupport,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeatureSupport {
    pub anc: bool,
    pub game_mode: bool,
    pub eq: bool,
    pub dual_link: bool,
    pub find: bool,
    pub spatial_audio: bool,
    pub wear_detection: bool,
    pub high_quality: bool,
    pub wind_noise: bool,
    pub audio_share: bool,
    pub ai: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceCapabilities {
    pub support_level: ProtocolSupportLevel,
    pub can_query_info: bool,
    pub can_query_firmware: bool,
    pub can_set_anc: bool,
    pub can_set_anc_depth: bool,
    pub can_set_eq: bool,
    pub can_set_prompt_language: bool,
    pub can_set_prompt_volume: bool,
    pub can_set_game_mode: bool,
    pub can_set_dual_link: bool,
    pub can_set_spatial_audio: bool,
    pub can_set_high_quality: bool,
    pub can_set_wear_detection: bool,
    pub can_factory_reset: bool,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AncMode {
    Off,
    Transparent,
    Adaptive,
}

impl AncMode {
    pub fn as_str(self) -> &'static str {
        match self {
            AncMode::Off => "off",
            AncMode::Transparent => "transparent",
            AncMode::Adaptive => "adaptive",
        }
    }
}

impl fmt::Display for AncMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for AncMode {
    type Err = anyhow::Error;

    fn from_str(s: &str) -> Result<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "off" => Ok(AncMode::Off),
            "transparent" | "transparency" => Ok(AncMode::Transparent),
            "adaptive" | "anc" | "on" | "auto" => Ok(AncMode::Adaptive),
            other => Err(anyhow!(
                "invalid ANC mode `{other}`; expected off, transparency, or adaptive"
            )),
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AncDepth {
    Light = 1,
    Medium = 2,
    Deep = 3,
}

impl AncDepth {
    pub fn as_str(self) -> &'static str {
        match self {
            AncDepth::Light => "light",
            AncDepth::Medium => "medium",
            AncDepth::Deep => "deep",
        }
    }

    pub fn level(self) -> u8 {
        self as u8
    }

    pub fn from_u8(value: u8) -> Result<Self> {
        match value {
            1 => Ok(AncDepth::Light),
            2 => Ok(AncDepth::Medium),
            3 => Ok(AncDepth::Deep),
            other => Err(anyhow!(
                "invalid ANC depth `{other}`; expected 1 (light), 2 (medium), or 3 (deep)"
            )),
        }
    }
}

impl fmt::Display for AncDepth {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for AncDepth {
    type Err = anyhow::Error;

    fn from_str(s: &str) -> Result<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "1" | "light" => Ok(AncDepth::Light),
            "2" | "medium" => Ok(AncDepth::Medium),
            "3" | "deep" => Ok(AncDepth::Deep),
            other => Err(anyhow!(
                "invalid ANC depth `{other}`; expected light (1), medium (2), or deep (3)"
            )),
        }
    }
}

/// Parses CLI/user ANC inputs supporting both explicit `--depth 1|2|3` and
/// shorthand modes (`off`, `transparency`, `adaptive`, `light`, `medium`, `deep`).
pub fn parse_anc_input(mode: &str, depth: Option<u8>) -> Result<(AncMode, Option<AncDepth>)> {
    let normalized = mode.trim().to_ascii_lowercase();
    if let Some(depth_num) = depth {
        let parsed_depth = AncDepth::from_u8(depth_num)?;
        match normalized.as_str() {
            "anc" | "on" | "adaptive" | "auto" | "light" | "medium" | "deep" => {
                Ok((AncMode::Adaptive, Some(parsed_depth)))
            }
            "off" | "transparent" | "transparency" => Err(anyhow!(
                "cannot combine `--depth` with ANC mode `{normalized}`; use `anc adaptive --depth {depth_num}`"
            )),
            _ => Err(anyhow!(
                "invalid ANC mode `{mode}`; expected off, transparency, adaptive, light, medium, or deep"
            )),
        }
    } else {
        match normalized.as_str() {
            "off" => Ok((AncMode::Off, None)),
            "transparent" | "transparency" => Ok((AncMode::Transparent, None)),
            "anc" | "on" | "adaptive" | "auto" => Ok((AncMode::Adaptive, None)),
            "light" => Ok((AncMode::Adaptive, Some(AncDepth::Light))),
            "medium" => Ok((AncMode::Adaptive, Some(AncDepth::Medium))),
            "deep" => Ok((AncMode::Adaptive, Some(AncDepth::Deep))),
            _ => Err(anyhow!(
                "invalid ANC mode `{mode}`; expected off, transparency, adaptive, light, medium, or deep"
            )),
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EqPreset {
    Jazz = 1,
    Electronic = 2,
    Pop = 3,
    Classical = 4,
    Rock = 5,
    Bass = 6,
    Treble = 7,
    Classic = 8,
}

impl EqPreset {
    pub const ALL: [EqPreset; 8] = [
        EqPreset::Classic,
        EqPreset::Bass,
        EqPreset::Pop,
        EqPreset::Rock,
        EqPreset::Jazz,
        EqPreset::Electronic,
        EqPreset::Classical,
        EqPreset::Treble,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            EqPreset::Jazz => "jazz",
            EqPreset::Electronic => "electronic",
            EqPreset::Pop => "pop",
            EqPreset::Classical => "classical",
            EqPreset::Rock => "rock",
            EqPreset::Bass => "bass",
            EqPreset::Treble => "treble",
            EqPreset::Classic => "classic",
        }
    }

    pub fn protocol_value(self) -> u8 {
        self as u8
    }

    pub fn from_protocol_value(value: u8) -> Self {
        match value {
            1 => EqPreset::Jazz,
            2 => EqPreset::Electronic,
            3 => EqPreset::Pop,
            4 => EqPreset::Classical,
            5 => EqPreset::Rock,
            6 => EqPreset::Bass,
            7 => EqPreset::Treble,
            8 => EqPreset::Classic,
            _ => EqPreset::Classic,
        }
    }
}

impl fmt::Display for EqPreset {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for EqPreset {
    type Err = anyhow::Error;

    fn from_str(s: &str) -> Result<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "jazz" => Ok(EqPreset::Jazz),
            "electronic" => Ok(EqPreset::Electronic),
            "pop" | "popular" => Ok(EqPreset::Pop),
            "classical" => Ok(EqPreset::Classical),
            "rock" => Ok(EqPreset::Rock),
            "bass" => Ok(EqPreset::Bass),
            "treble" => Ok(EqPreset::Treble),
            "classic" | "balanced" | "default" => Ok(EqPreset::Classic),
            other => Err(anyhow!(
                "invalid EQ preset `{other}`; expected classic, bass, pop, rock, jazz, electronic, classical, or treble"
            )),
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PromptLanguage {
    English = 0,
    Chinese = 1,
}

impl PromptLanguage {
    pub fn as_str(self) -> &'static str {
        match self {
            PromptLanguage::English => "English",
            PromptLanguage::Chinese => "Chinese",
        }
    }

    pub fn protocol_value(self) -> u8 {
        self as u8
    }

    pub fn from_protocol_value(value: u8) -> &'static str {
        match value {
            0 => "English",
            1 => "Chinese",
            _ => "Unknown",
        }
    }
}

impl fmt::Display for PromptLanguage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for PromptLanguage {
    type Err = anyhow::Error;

    fn from_str(s: &str) -> Result<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "english" | "en" | "en-us" => Ok(PromptLanguage::English),
            "chinese" | "zh" | "zh-cn" => Ok(PromptLanguage::Chinese),
            other => Err(anyhow!(
                "invalid prompt language `{other}`; expected english or chinese"
            )),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProtocolCommand {
    QueryInfo {
        include_max_packet_length: Option<bool>,
    },
    QueryFirmware,
    SetAnc {
        mode: AncMode,
        depth: Option<AncDepth>,
    },
    SetEq {
        mode: EqPreset,
    },
    SetPromptLanguage {
        value: PromptLanguage,
    },
    SetPromptVolume {
        value: u8,
    },
    SetWearDetection {
        enabled: bool,
    },
    SetGameMode {
        enabled: bool,
    },
    SetDualConnect {
        enabled: bool,
    },
    SetSpatialAudio {
        enabled: bool,
    },
    SetHighQuality {
        enabled: bool,
    },
    FactoryReset,
}

impl ProtocolCommand {
    pub fn query_info() -> Self {
        Self::QueryInfo {
            include_max_packet_length: None,
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            ProtocolCommand::QueryInfo { .. } => "QueryInfo",
            ProtocolCommand::QueryFirmware => "QueryFirmware",
            ProtocolCommand::SetAnc { .. } => "SetAnc",
            ProtocolCommand::SetEq { .. } => "SetEq",
            ProtocolCommand::SetPromptLanguage { .. } => "SetPromptLanguage",
            ProtocolCommand::SetPromptVolume { .. } => "SetPromptVolume",
            ProtocolCommand::SetWearDetection { .. } => "SetWearDetection",
            ProtocolCommand::SetGameMode { .. } => "SetGameMode",
            ProtocolCommand::SetDualConnect { .. } => "SetDualConnect",
            ProtocolCommand::SetSpatialAudio { .. } => "SetSpatialAudio",
            ProtocolCommand::SetHighQuality { .. } => "SetHighQuality",
            ProtocolCommand::FactoryReset => "FactoryReset",
        }
    }

    pub fn payload(&self, protocol: ProtocolType) -> Value {
        match self {
            ProtocolCommand::QueryInfo {
                include_max_packet_length,
            } => {
                let include_max = include_max_packet_length.unwrap_or(protocol == ProtocolType::Ug1);
                let mut fields = info_fields(protocol);
                if !include_max {
                    fields.retain(|f| *f != "maxPacketLength");
                }
                json!({
                    "list": fields,
                    "includeMaxPacketLength": include_max,
                })
            }
            ProtocolCommand::QueryFirmware => json!({ "list": ["firmwareVersion"] }),
            ProtocolCommand::SetAnc { mode, depth } => {
                if let Some(depth_value) = depth {
                    json!({
                        "type": "ANCDepth",
                        "value": depth_value.as_str(),
                    })
                } else {
                    json!({
                        "type": "ANCType",
                        "value": mode.as_str(),
                    })
                }
            }
            ProtocolCommand::SetEq { mode } => json!({
                "mode": mode.as_str(),
                "value": mode.protocol_value(),
            }),
            ProtocolCommand::SetPromptLanguage { value } => {
                json!({ "lang": value.protocol_value() })
            }
            ProtocolCommand::SetPromptVolume { value } => json!({ "volume": value }),
            ProtocolCommand::SetWearDetection { enabled } => json!({ "enabled": enabled }),
            ProtocolCommand::SetGameMode { enabled } => json!({ "enabled": enabled }),
            ProtocolCommand::SetDualConnect { enabled } => json!({ "enabled": enabled }),
            ProtocolCommand::SetSpatialAudio { enabled } => json!({ "enabled": enabled }),
            ProtocolCommand::SetHighQuality { enabled } => json!({ "enabled": enabled }),
            ProtocolCommand::FactoryReset => json!({ "command": "FACTORY_RESET" }),
        }
    }
}

fn info_fields(protocol: ProtocolType) -> Vec<&'static str> {
    match protocol {
        ProtocolType::Ug1 | ProtocolType::Ug2 => vec![
            "maxPacketLength",
            "battery",
            "firmwareVersion",
            "ANCType",
            "ANCDepth",
            "equalizer",
            "gameMode",
            "deviceName",
            "boxMac",
            "windNoise",
            "highQualityDecoding",
            "inBox",
            "connectedDeviceInfo",
            "controlInfo",
            "spatialSoundEffects",
            "deviceDualConnection",
            "promptSoundInfo",
        ],
        ProtocolType::Ug3 => vec![
            "INFO_BATTERY",
            "INFO_VERSION",
            "INFO_BLE_NAME",
            "INFO_EQ",
            "INFO_BUTTONS",
            "INFO_GAME",
            "INFO_PROMPT",
            "INFO_ANC",
            "INFO_ANC_DEPTH",
            "INFO_SPATIAL",
            "INFO_DUAL",
            "INFO_HQ",
            "INFO_BOX_MAC",
            "INFO_WIND_NOISE",
            "INFO_WEAR",
            "INFO_AI",
            "INFO_IN_BOX",
            "INFO_CONNECTED",
            "INFO_CUSTOM_EQ",
            "INFO_TOUCH_SENSITIVITY",
        ],
    }
}

#[derive(Clone, Debug)]
pub struct DecodedFrame {
    pub success: bool,
    pub command: String,
    pub raw: Vec<u8>,
    pub data: Value,
}

pub trait ProtocolFacade: Send + Sync {
    fn encode_inner(
        &self,
        protocol: ProtocolType,
        command: &ProtocolCommand,
        payload: &Value,
        seq: u8,
    ) -> Result<Vec<u8>>;
    fn decode_inner(&self, protocol: ProtocolType, bytes: &[u8]) -> Result<DecodedFrame>;
}

#[derive(Default)]
pub struct UgProtocolFacade;

impl UgProtocolFacade {
    pub fn new() -> Self {
        Self
    }
}

impl ProtocolFacade for UgProtocolFacade {
    fn encode_inner(
        &self,
        protocol: ProtocolType,
        command: &ProtocolCommand,
        payload: &Value,
        seq: u8,
    ) -> Result<Vec<u8>> {
        match protocol {
            ProtocolType::Ug1 => encode_ug1(command, payload),
            ProtocolType::Ug2 => encode_ug2(command, payload, seq),
            ProtocolType::Ug3 => Err(anyhow!(
                "protocol UG3 (id {}) is not implemented yet",
                protocol.id()
            )),
        }
    }

    fn decode_inner(&self, protocol: ProtocolType, bytes: &[u8]) -> Result<DecodedFrame> {
        match protocol {
            ProtocolType::Ug1 => decode_ug1(bytes),
            ProtocolType::Ug2 => decode_ug2(bytes),
            ProtocolType::Ug3 => Err(anyhow!(
                "protocol UG3 (id {}) is not implemented yet",
                protocol.id()
            )),
        }
    }
}

pub const UG1_REQ_HEADER: [u8; 3] = [0xAA, 0xBB, 0xCC];
pub const UG1_RESP_HEADER: [u8; 3] = [0xDD, 0xEE, 0xFF];
pub const UG1_HW_HEADER: [u8; 3] = [0x85, 0x86, 0x87];

pub const UG1_CMD_VERSION: u8 = 1;
pub const UG1_CMD_DEVICE_STATE: u8 = 4;
pub const UG1_CMD_EQ: u8 = 5;
pub const UG1_CMD_DUAL_CONNECT: u8 = 6;
pub const UG1_CMD_GAME_MODE: u8 = 8;
pub const UG1_CMD_NOISE_REDUCTION: u8 = 9;
pub const UG1_CMD_HIGH_QUALITY: u8 = 11;
pub const UG1_CMD_PROMPT_LANG: u8 = 12;
pub const UG1_CMD_FACTORY_RESET: u8 = 14;
pub const UG1_CMD_SOUND_VOLUME: u8 = 17;
pub const UG1_CMD_SPATIAL_AUDIO: u8 = 18;
pub const UG1_CMD_WEAR_DETECTION: u8 = 19;

const UG2_CUSTOM_OPCODE: u8 = 0xFF;
pub const UG2_MAGIC_DEVICE_INFO: u8 = 39;
pub const UG2_MAGIC_PROMPT: u8 = 41;
pub const UG2_MAGIC_EQ: u8 = 32;
pub const UG2_MAGIC_FACTORY_RESET: u8 = 36;
pub const UG2_MAGIC_ANC: u8 = 53;

pub const UG2_TAG_BATTERY: u8 = 1;
pub const UG2_TAG_FIRMWARE_VERSION: u8 = 2;
pub const UG2_TAG_DEVICE_NAME: u8 = 3;
pub const UG2_TAG_EQ: u8 = 4;
pub const UG2_TAG_GAME_MODE: u8 = 8;
pub const UG2_TAG_PROMPT_SOUND_INFO: u8 = 10;
pub const UG2_TAG_ANC_TYPE: u8 = 12;
pub const UG2_TAG_SPATIAL_AUDIO: u8 = 24;
pub const UG2_TAG_DUAL_LINK: u8 = 25;
pub const UG2_TAG_CONNECTED_DEVICE_INFO: u8 = 26;
pub const UG2_TAG_BOX_MAC: u8 = 144;
pub const UG2_TAG_ANC_DEPTH: u8 = 145;
pub const UG2_TAG_IN_BOX: u8 = 148;
pub const UG2_TAG_WIND_NOISE: u8 = 149;
pub const UG2_TAG_MAX_PACKET_LENGTH: u8 = 255;

pub fn wrap_rcsp_custom(inner: &[u8], seq: u8) -> Vec<u8> {
    let mut body = Vec::with_capacity(inner.len() + 2);
    body.push(seq);
    body.push(UG2_CUSTOM_OPCODE);
    body.extend_from_slice(inner);

    let mut frame = Vec::with_capacity(body.len() + 8);
    frame.extend_from_slice(&[0xFE, 0xDC, 0xBA]);
    frame.push(0xC0);
    frame.push(UG2_CUSTOM_OPCODE);
    frame.push(((body.len() >> 8) & 0xFF) as u8);
    frame.push((body.len() & 0xFF) as u8);
    frame.extend_from_slice(&body);
    frame.push(0xEF);
    frame
}

pub fn wrap_rcsp_custom_response(inner: &[u8], seq: u8, status: u8) -> Vec<u8> {
    let mut body = Vec::with_capacity(inner.len() + 3);
    body.push(status);
    body.push(seq);
    body.push(UG2_CUSTOM_OPCODE);
    body.extend_from_slice(inner);

    let mut frame = Vec::with_capacity(body.len() + 8);
    frame.extend_from_slice(&[0xFE, 0xDC, 0xBA]);
    frame.push(0x00);
    frame.push(UG2_CUSTOM_OPCODE);
    frame.push(((body.len() >> 8) & 0xFF) as u8);
    frame.push((body.len() & 0xFF) as u8);
    frame.extend_from_slice(&body);
    frame.push(0xEF);
    frame
}

pub fn unwrap_rcsp_custom(frame: &[u8]) -> Result<Vec<u8>> {
    if frame.len() < 9 {
        return Err(anyhow!("RCSP frame is too short"));
    }
    if frame[0..3] != [0xFE, 0xDC, 0xBA] || *frame.last().unwrap_or(&0) != 0xEF {
        return Err(anyhow!("invalid RCSP framing: {}", hex_encode(frame)));
    }
    if frame[4] != UG2_CUSTOM_OPCODE {
        return Err(anyhow!(
            "unexpected RCSP opcode 0x{:02X}: {}",
            frame[4],
            hex_encode(frame)
        ));
    }
    let param_len = ((frame[5] as usize) << 8) | frame[6] as usize;
    if frame.len() != 8 + param_len {
        return Err(anyhow!("unexpected RCSP packet size: {}", hex_encode(frame)));
    }

    let flags = frame[3];
    let is_command = flags & 0x80 != 0;
    let body = &frame[7..frame.len() - 1];

    if is_command {
        if body.len() < 2 || body[1] != UG2_CUSTOM_OPCODE {
            return Err(anyhow!(
                "invalid RCSP custom command body: {}",
                hex_encode(frame)
            ));
        }
        return Ok(body[2..].to_vec());
    }

    if body.len() < 3 || body[2] != UG2_CUSTOM_OPCODE {
        return Err(anyhow!(
            "invalid RCSP custom response body: {}",
            hex_encode(frame)
        ));
    }

    Ok(body[3..].to_vec())
}

pub fn find_complete_rcsp_frame(buffer: &[u8]) -> Option<Vec<u8>> {
    let mut index = 0usize;
    while index + 8 <= buffer.len() {
        if buffer.get(index..index + 3) != Some(&[0xFE, 0xDC, 0xBA]) {
            index += 1;
            continue;
        }
        let param_len = ((buffer[index + 5] as usize) << 8) | buffer[index + 6] as usize;
        let total_len = 8 + param_len;
        if index + total_len > buffer.len() {
            return None;
        }
        if buffer[index + total_len - 1] == 0xEF {
            return Some(buffer[index..index + total_len].to_vec());
        }
        index += 1;
    }
    None
}

pub fn find_complete_ug1_frame(buffer: &[u8]) -> Option<Vec<u8>> {
    find_complete_ug1_frame_span(buffer).map(|(start, end)| buffer[start..end].to_vec())
}

/// Locates the byte span `(start, end)` of the first complete UG1 frame (`0x85 0x86 0x87` hardware
/// push report or `0xDD 0xEE 0xFF` response) inside `buffer`.
pub fn find_complete_ug1_frame_span(buffer: &[u8]) -> Option<(usize, usize)> {
    let mut index = 0usize;
    while index + 5 <= buffer.len() {
        if buffer.get(index..index + 3) == Some(&UG1_HW_HEADER) {
            let command_id = buffer[index + 4];
            let total_len = 5 + ug1_hardware_frame_data_length(command_id);
            if index + total_len <= buffer.len() {
                return Some((index, index + total_len));
            }
            return None;
        }

        if index + 8 > buffer.len() {
            return None;
        }

        if buffer.get(index..index + 3) != Some(&UG1_RESP_HEADER) {
            index += 1;
            continue;
        }
        let payload_len = buffer[index + 5] as usize;
        let declared_total = 8 + payload_len;
        if index + declared_total <= buffer.len() {
            return Some((index, index + declared_total));
        }

        let max_end = (buffer.len() - index).min(64);
        for total_len in 8..=max_end {
            let frame = &buffer[index..index + total_len];
            let expected_crc =
                u16::from(frame[frame.len() - 1]) << 8 | u16::from(frame[frame.len() - 2]);
            let actual_crc = crc16(&frame[3..frame.len() - 2]);
            if expected_crc == actual_crc {
                return Some((index, index + total_len));
            }
        }
        return None;
    }
    None
}

/// Extracts and removes the next complete UG1 frame from `buffer`, discarding any leading junk bytes.
pub fn extract_next_ug1_frame(buffer: &mut Vec<u8>) -> Option<Vec<u8>> {
    let (start, end) = find_complete_ug1_frame_span(buffer)?;
    let frame = buffer[start..end].to_vec();
    buffer.drain(..end);
    Some(frame)
}

pub fn is_ug1_hardware_frame(bytes: &[u8]) -> bool {
    bytes.len() >= 5 && bytes[0..3] == UG1_HW_HEADER
}

/// Locates and extracts the next complete RCSP frame (`FE DC BA ... EF`) from `buffer`.
pub fn extract_next_rcsp_frame(buffer: &mut Vec<u8>) -> Option<Vec<u8>> {
    let mut index = 0usize;
    while index + 8 <= buffer.len() {
        if buffer.get(index..index + 3) != Some(&[0xFE, 0xDC, 0xBA]) {
            index += 1;
            continue;
        }
        let param_len = ((buffer[index + 5] as usize) << 8) | buffer[index + 6] as usize;
        let total_len = 8 + param_len;
        if index + total_len > buffer.len() {
            return None;
        }
        if buffer[index + total_len - 1] == 0xEF {
            let frame = buffer[index..index + total_len].to_vec();
            buffer.drain(..index + total_len);
            return Some(frame);
        }
        index += 1;
    }
    None
}

/// UG2 direct frame format: `[command_id, flags, reserved, payload_len, payload...]`
pub fn find_complete_ug2_direct_frame(buffer: &[u8]) -> Option<Vec<u8>> {
    if buffer.len() < 4 {
        return None;
    }
    let total = 4 + buffer[3] as usize;
    if buffer.len() >= total {
        Some(buffer[..total].to_vec())
    } else {
        None
    }
}

pub fn build_ug1_response_frame(command_id: u8, status: u8, payload: &[u8]) -> Vec<u8> {
    let mut frame = Vec::with_capacity(8 + payload.len());
    frame.extend_from_slice(&UG1_RESP_HEADER);
    frame.push(command_id);
    frame.push(status);
    frame.push(payload.len() as u8);
    frame.extend_from_slice(payload);
    let crc = crc16(&frame[3..]);
    frame.push((crc & 0xFF) as u8);
    frame.push((crc >> 8) as u8);
    frame
}

fn encode_ug1(command: &ProtocolCommand, payload: &Value) -> Result<Vec<u8>> {
    let (command_id, data) = match command {
        ProtocolCommand::QueryInfo { .. } => (UG1_CMD_DEVICE_STATE, vec![0]),
        ProtocolCommand::QueryFirmware => (UG1_CMD_VERSION, vec![0]),
        ProtocolCommand::SetAnc { .. } => {
            let anc_type = payload
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or("ANCType");
            let anc_value = payload
                .get("value")
                .and_then(Value::as_str)
                .unwrap_or("off");
            let mapped_value = if anc_type == "ANCDepth" {
                map_ug1_anc_depth_value(anc_value)
            } else {
                map_ug1_anc_mode_value(anc_value)
            };
            (UG1_CMD_NOISE_REDUCTION, vec![mapped_value])
        }
        ProtocolCommand::SetEq { .. } => {
            let value = payload
                .get("value")
                .and_then(Value::as_u64)
                .ok_or_else(|| anyhow!("UG1 EQ payload is missing numeric value"))?;
            (UG1_CMD_EQ, vec![value as u8])
        }
        ProtocolCommand::SetPromptLanguage { .. } => {
            let lang = payload
                .get("lang")
                .and_then(Value::as_u64)
                .ok_or_else(|| anyhow!("UG1 PROMPT_LANG payload is missing numeric lang"))?;
            (UG1_CMD_PROMPT_LANG, vec![lang as u8])
        }
        ProtocolCommand::SetPromptVolume { .. } => {
            let volume = payload
                .get("volume")
                .and_then(Value::as_u64)
                .ok_or_else(|| anyhow!("UG1 PROMPT_VOL payload is missing volume"))?;
            (UG1_CMD_SOUND_VOLUME, vec![volume as u8])
        }
        ProtocolCommand::SetWearDetection { .. } => {
            let enabled = payload
                .get("enabled")
                .and_then(Value::as_bool)
                .ok_or_else(|| anyhow!("UG1 WEAR_DETECTION payload is missing enabled"))?;
            (UG1_CMD_WEAR_DETECTION, vec![u8::from(enabled)])
        }
        ProtocolCommand::SetGameMode { .. } => {
            let enabled = payload
                .get("enabled")
                .and_then(Value::as_bool)
                .ok_or_else(|| anyhow!("UG1 GAME_MODE payload is missing enabled"))?;
            (UG1_CMD_GAME_MODE, vec![u8::from(enabled)])
        }
        ProtocolCommand::SetDualConnect { .. } => {
            let enabled = payload
                .get("enabled")
                .and_then(Value::as_bool)
                .ok_or_else(|| anyhow!("UG1 DUAL_CONNECT payload is missing enabled"))?;
            (UG1_CMD_DUAL_CONNECT, vec![u8::from(enabled)])
        }
        ProtocolCommand::SetSpatialAudio { .. } => {
            let enabled = payload
                .get("enabled")
                .and_then(Value::as_bool)
                .ok_or_else(|| anyhow!("UG1 SPATIAL_AUDIO payload is missing enabled"))?;
            (UG1_CMD_SPATIAL_AUDIO, vec![u8::from(enabled)])
        }
        ProtocolCommand::SetHighQuality { .. } => {
            let enabled = payload
                .get("enabled")
                .and_then(Value::as_bool)
                .ok_or_else(|| anyhow!("UG1 HIGH_QUALITY payload is missing enabled"))?;
            (UG1_CMD_HIGH_QUALITY, vec![u8::from(enabled)])
        }
        ProtocolCommand::FactoryReset => (UG1_CMD_FACTORY_RESET, vec![0]),
    };

    let mut packet = Vec::with_capacity(7 + data.len());
    packet.extend_from_slice(&UG1_REQ_HEADER);
    packet.push(command_id);
    packet.push(data.len() as u8);
    packet.extend_from_slice(&data);
    let crc = crc16(&packet[3..]);
    packet.push((crc & 0xFF) as u8);
    packet.push((crc >> 8) as u8);
    Ok(packet)
}

pub fn decode_ug1(bytes: &[u8]) -> Result<DecodedFrame> {
    if bytes.len() < 8 {
        if bytes.len() >= 5 && bytes[0..3] == UG1_HW_HEADER {
            return decode_ug1_hardware(bytes);
        }
        return Err(anyhow!("UG1 payload is too short"));
    }
    if bytes[0..3] == UG1_HW_HEADER {
        return decode_ug1_hardware(bytes);
    }
    if bytes[0..3] != UG1_RESP_HEADER {
        return Err(anyhow!("invalid UG1 response header: {}", hex_encode(bytes)));
    }

    let command_id = bytes[3];
    let status = bytes[4];
    let payload_len = bytes[5] as usize;
    let expected_len = bytes.len();
    if expected_len < 8 || expected_len < 8 + payload_len {
        return Err(anyhow!("UG1 payload is truncated: {}", hex_encode(bytes)));
    }

    let crc_expected = u16::from(bytes[expected_len - 1]) << 8 | u16::from(bytes[expected_len - 2]);
    let crc_actual = crc16(&bytes[3..expected_len - 2]);
    let payload = &bytes[6..expected_len - 2];
    let command = ug1_command_name(command_id).to_string();
    let mut data = parse_ug1_data(command_id, payload);
    let success = status != 0;
    data["success"] = Value::Bool(success);
    data["crcValid"] = Value::Bool(crc_expected == crc_actual);

    Ok(DecodedFrame {
        success,
        command,
        raw: bytes.to_vec(),
        data,
    })
}

fn decode_ug1_hardware(bytes: &[u8]) -> Result<DecodedFrame> {
    if bytes.len() < 5 || bytes[0..3] != UG1_HW_HEADER {
        return Err(anyhow!("invalid UG1 hardware frame: {}", hex_encode(bytes)));
    }
    let command_id = bytes[4];
    let data_len = ug1_hardware_frame_data_length(command_id);
    if bytes.len() < 5 + data_len {
        return Err(anyhow!(
            "UG1 hardware frame is truncated: {}",
            hex_encode(bytes)
        ));
    }
    let payload = &bytes[5..5 + data_len];
    Ok(DecodedFrame {
        success: true,
        command: format!("HW_REPORT_{command_id:02X}"),
        raw: bytes[..5 + data_len].to_vec(),
        data: parse_ug1_hardware_data(command_id, payload),
    })
}

fn parse_ug1_data(command_id: u8, payload: &[u8]) -> Value {
    match command_id {
        UG1_CMD_DEVICE_STATE => parse_ug1_device_state(payload),
        UG1_CMD_VERSION => json!({
            "firmwareVersion": bytes_to_ug1_version_string(payload),
        }),
        UG1_CMD_EQ => json!({
            "eqMode": payload
                .first()
                .copied()
                .map(EqPreset::from_protocol_value)
                .unwrap_or(EqPreset::Classic)
                .as_str(),
        }),
        UG1_CMD_DUAL_CONNECT => json!({
            "dualLink": payload.first().copied().unwrap_or(0) != 0,
        }),
        UG1_CMD_GAME_MODE => json!({
            "gameMode": payload.first().copied().unwrap_or(0) != 0,
        }),
        UG1_CMD_NOISE_REDUCTION => json!({
            "ancMode": payload.first().copied().map(ug1_anc_value_to_mode).unwrap_or("unknown"),
            "ancDepth": payload.first().copied().map(ug1_anc_value_to_depth).unwrap_or("unknown"),
        }),
        UG1_CMD_HIGH_QUALITY => {
            let hq = payload.first().copied().unwrap_or(0) != 0;
            if hq {
                // Enabling LDAC forces gameMode and dualLink off on UG1 hardware.
                json!({
                    "highQuality": true,
                    "gameMode": false,
                    "dualLink": false,
                })
            } else {
                // Disabling LDAC must NOT force gameMode or dualLink on.
                json!({
                    "highQuality": false,
                })
            }
        }
        UG1_CMD_PROMPT_LANG => json!({
            "promptLanguage": payload
                .first()
                .copied()
                .map(PromptLanguage::from_protocol_value)
                .unwrap_or("Unknown"),
        }),
        UG1_CMD_SOUND_VOLUME => json!({
            "promptVolume": payload.first().copied().unwrap_or(8),
        }),
        UG1_CMD_SPATIAL_AUDIO => json!({
            "spatialAudio": payload.first().copied().unwrap_or(0) != 0,
        }),
        UG1_CMD_WEAR_DETECTION => json!({
            "wearDetection": payload.first().copied().unwrap_or(0) != 0,
        }),
        UG1_CMD_FACTORY_RESET => json!({}),
        _ => json!({
            "success": true,
            "rawPayload": hex_encode(payload),
        }),
    }
}

fn parse_ug1_device_state(payload: &[u8]) -> Value {
    let b0 = payload.first().copied().unwrap_or(0xFF);
    let b1 = payload.get(1).copied().unwrap_or(0xFF);
    let b2 = payload.get(2).copied().unwrap_or(0xFF);
    let anc_raw = payload.get(3).copied().unwrap_or(0);
    let eq_raw = payload.get(4).copied().unwrap_or(0);
    let mut dual_link = payload.get(5).copied().unwrap_or(0) != 0;
    let mut game_mode = payload.get(6).copied().unwrap_or(0) != 0;
    let high_quality = payload.get(7).copied().unwrap_or(0) != 0;
    let sound_type = payload.get(16).copied();
    let prompt_volume = payload.get(19).copied();
    let spatial_audio = payload.get(20).copied().unwrap_or(0) != 0;
    let wear_detection = payload.get(21).copied().unwrap_or(0) != 0;
    let audio_share = payload.get(24).copied().unwrap_or(0) != 0;
    let wind_noise = payload.get(25).copied().unwrap_or(0) != 0;

    if high_quality {
        dual_link = false;
        game_mode = false;
    }

    let mut battery = serde_json::Map::new();
    if b0 <= 100 {
        battery.insert("left".into(), json!(b0));
    }
    if b1 <= 100 {
        battery.insert("right".into(), json!(b1));
    }
    if b2 <= 100 {
        battery.insert("box".into(), json!(b2));
    }

    let mut value = json!({
        "battery": battery,
        "ancMode": ug1_anc_value_to_mode(anc_raw),
        "ancDepth": ug1_anc_value_to_depth(anc_raw),
        "eqMode": EqPreset::from_protocol_value(eq_raw).as_str(),
        "dualLink": dual_link,
        "gameMode": game_mode,
        "highQuality": high_quality,
        "spatialAudio": spatial_audio,
        "wearDetection": wear_detection,
        "audioShare": audio_share,
        "windNoise": wind_noise,
    });

    if let Some(kind) = sound_type {
        value["soundType"] = json!(kind);
        value["promptLanguage"] = Value::String(PromptLanguage::from_protocol_value(kind).to_string());
    }
    if let Some(volume) = prompt_volume {
        value["promptVolume"] = json!(volume);
    }

    value
}

fn parse_ug1_hardware_data(command_id: u8, payload: &[u8]) -> Value {
    match command_id {
        1 => {
            let b0 = payload.first().copied().unwrap_or(0xFF);
            let b1 = payload.get(1).copied().unwrap_or(0xFF);
            let b2 = payload.get(2).copied().unwrap_or(0xFF);
            let mut battery = serde_json::Map::new();
            if b0 <= 100 {
                battery.insert("left".into(), json!(b0));
            }
            if b1 <= 100 {
                battery.insert("right".into(), json!(b1));
            }
            if b2 <= 100 {
                battery.insert("box".into(), json!(b2));
            }
            json!({ "battery": battery })
        }
        2 => {
            let noise = payload.first().copied().unwrap_or(0);
            json!({
                "noiseMode": noise,
                "ancMode": ug1_anc_value_to_mode(noise),
                "ancDepth": ug1_anc_value_to_depth(noise),
            })
        }
        4 => json!({ "gameMode": payload.first().copied().unwrap_or(0) != 0 }),
        5 => json!({
            "eqMode": payload
                .first()
                .copied()
                .map(EqPreset::from_protocol_value)
                .unwrap_or(EqPreset::Classic)
                .as_str()
        }),
        9 => json!({
            "findLeft": payload.first().copied().unwrap_or(0),
            "findRight": payload.get(1).copied().unwrap_or(0),
        }),
        10 => json!({ "spatialAudio": payload.first().copied().unwrap_or(0) != 0 }),
        11 => json!({ "audioShare": payload.first().copied().unwrap_or(0) != 0 }),
        12 => json!({ "dualLink": payload.first().copied().unwrap_or(0) != 0 }),
        14 => json!({ "aiOperation": payload.first().copied().unwrap_or(0) }),
        _ => json!({ "rawPayload": hex_encode(payload) }),
    }
}

fn ug1_hardware_frame_data_length(command_id: u8) -> usize {
    match command_id {
        1 => 3,
        8 => 0,
        9 => 2,
        _ => 1,
    }
}

fn ug1_command_name(command_id: u8) -> &'static str {
    match command_id {
        UG1_CMD_VERSION => "GET_VERSION",
        UG1_CMD_DEVICE_STATE => "GET_INFO",
        UG1_CMD_EQ => "EQ_SET",
        UG1_CMD_DUAL_CONNECT => "DUAL_CONNECT",
        UG1_CMD_GAME_MODE => "GAME_MODE",
        UG1_CMD_NOISE_REDUCTION => "ANC_MODE",
        UG1_CMD_HIGH_QUALITY => "HIGH_QUALITY",
        UG1_CMD_PROMPT_LANG => "PROMPT_LANG",
        UG1_CMD_FACTORY_RESET => "FACTORY_RESET",
        UG1_CMD_SOUND_VOLUME => "PROMPT_VOL",
        UG1_CMD_SPATIAL_AUDIO => "SPATIAL_AUDIO",
        UG1_CMD_WEAR_DETECTION => "WEAR_DETECTION",
        _ => "UNKNOWN",
    }
}

fn encode_ug2(command: &ProtocolCommand, payload: &Value, seq: u8) -> Result<Vec<u8>> {
    let _ = seq;
    let (command_id, data) = match command {
        ProtocolCommand::QueryInfo { .. } | ProtocolCommand::QueryFirmware => {
            let list = payload
                .get("list")
                .and_then(Value::as_array)
                .ok_or_else(|| anyhow!("GET_INFO payload is missing the field list"))?;
            let mut data = Vec::with_capacity(list.len() * 2);
            for item in list {
                let field = item
                    .as_str()
                    .ok_or_else(|| anyhow!("GET_INFO field must be a string"))?;
                if let Some(tag) = ug2_info_type(field) {
                    data.push(tag);
                    data.push(0);
                }
            }
            (UG2_MAGIC_DEVICE_INFO, data)
        }
        ProtocolCommand::SetAnc { .. } => {
            let anc_type = payload
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or("ANCType");
            let anc_value = payload
                .get("value")
                .and_then(Value::as_str)
                .unwrap_or("off");
            let type_marker = if anc_type == "ANCDepth" { 2 } else { 1 };
            let mapped_value = if anc_type == "ANCDepth" {
                map_ug2_anc_depth_value(anc_value)
            } else {
                map_ug2_anc_mode_value(anc_value)
            };
            (UG2_MAGIC_ANC, vec![type_marker, 1, mapped_value])
        }
        ProtocolCommand::SetEq { .. } => {
            let value = payload
                .get("value")
                .and_then(Value::as_u64)
                .ok_or_else(|| anyhow!("EQ payload is missing numeric value"))?;
            (UG2_MAGIC_EQ, vec![value as u8])
        }
        ProtocolCommand::SetPromptLanguage { .. } => {
            let lang = payload
                .get("lang")
                .and_then(Value::as_u64)
                .ok_or_else(|| anyhow!("PROMPT_LANG payload is missing numeric lang"))?;
            (UG2_MAGIC_PROMPT, vec![1, 1, lang as u8])
        }
        ProtocolCommand::SetPromptVolume { .. } => {
            let volume = payload
                .get("volume")
                .and_then(Value::as_u64)
                .ok_or_else(|| anyhow!("PROMPT_VOL payload is missing volume"))?;
            (UG2_MAGIC_PROMPT, vec![2, 1, volume as u8])
        }
        ProtocolCommand::SetWearDetection { .. } => {
            return Err(anyhow!("UG2 wear detection is not implemented yet"));
        }
        ProtocolCommand::SetGameMode { .. }
        | ProtocolCommand::SetDualConnect { .. }
        | ProtocolCommand::SetSpatialAudio { .. }
        | ProtocolCommand::SetHighQuality { .. } => {
            return Err(anyhow!(
                "UG2 command `{}` is not implemented yet",
                command.name()
            ));
        }
        ProtocolCommand::FactoryReset => (UG2_MAGIC_FACTORY_RESET, Vec::new()),
    };

    let mut packet = vec![command_id, 1, 0, data.len() as u8];
    packet.extend_from_slice(&data);
    Ok(packet)
}

pub fn decode_ug2(bytes: &[u8]) -> Result<DecodedFrame> {
    if bytes.len() < 4 {
        return Err(anyhow!("UG2 payload is too short"));
    }

    let command_id = bytes[0];
    let payload_len = bytes[3] as usize;
    let available = bytes.len().saturating_sub(4);
    let payload = &bytes[4..4 + payload_len.min(available)];
    let command = ug2_command_name(command_id).to_string();
    let data = parse_ug2_data(command_id, payload);
    let success = data
        .get("success")
        .and_then(Value::as_bool)
        .unwrap_or(command == "GET_INFO");

    Ok(DecodedFrame {
        success,
        command,
        raw: bytes.to_vec(),
        data,
    })
}

fn parse_ug2_data(command_id: u8, payload: &[u8]) -> Value {
    match command_id {
        UG2_MAGIC_DEVICE_INFO => parse_ug2_device_info(payload),
        UG2_MAGIC_ANC => {
            let success = payload.last().copied().unwrap_or(1) == 0;
            let mut value = json!({ "success": success });
            if payload.len() >= 2 {
                let anc_type = if payload[0] == 1 {
                    "ANCType"
                } else {
                    "ANCDepth"
                };
                value["type"] = Value::String(anc_type.to_string());
                if payload[0] == 1 {
                    let mode = anc_mode_from_value(payload[1]).to_string();
                    value["value"] = Value::String(mode.clone());
                    value["ancMode"] = Value::String(mode);
                } else {
                    let depth = anc_depth_from_value(payload[1]).to_string();
                    value["value"] = Value::String(depth.clone());
                    value["ancMode"] = Value::String("adaptive".to_string());
                    value["ancDepth"] = Value::String(depth);
                }
            }
            value
        }
        UG2_MAGIC_EQ => json!({
            "success": payload.last().copied().unwrap_or(1) == 0,
            "eqMode": payload
                .first()
                .copied()
                .map(EqPreset::from_protocol_value)
                .unwrap_or(EqPreset::Classic)
                .as_str(),
        }),
        UG2_MAGIC_PROMPT => json!({
            "success": payload.last().copied().unwrap_or(1) == 0,
        }),
        UG2_MAGIC_FACTORY_RESET => json!({
            "success": payload.last().copied().unwrap_or(1) == 0,
        }),
        _ => json!({
            "success": payload.last().copied().unwrap_or(1) == 0,
            "rawPayload": hex_encode(payload),
        }),
    }
}

fn parse_ug2_device_info(payload: &[u8]) -> Value {
    let mut value = json!({});
    let mut index = 0usize;
    while index + 1 < payload.len() {
        let tag = payload[index];
        let len = payload[index + 1] as usize;
        index += 2;
        if index + len > payload.len() {
            break;
        }
        let item = &payload[index..index + len];
        match tag {
            UG2_TAG_BATTERY if len >= 2 => {
                let mut battery = serde_json::Map::new();
                if item[0] <= 100 {
                    battery.insert("left".into(), json!(item[0]));
                }
                if item[1] <= 100 {
                    battery.insert("right".into(), json!(item[1]));
                }
                if let Some(&b) = item.get(2)
                    && b <= 100
                {
                    battery.insert("box".into(), json!(b));
                }
                value["battery"] = Value::Object(battery);
            }
            UG2_TAG_FIRMWARE_VERSION if !item.is_empty() => {
                value["firmwareVersion"] = Value::String(bytes_to_version_string(item));
            }
            UG2_TAG_DEVICE_NAME if !item.is_empty() => {
                value["deviceName"] = Value::String(bytes_to_string(item));
            }
            UG2_TAG_EQ if !item.is_empty() => {
                value["eqMode"] =
                    Value::String(EqPreset::from_protocol_value(item[0]).as_str().to_string());
            }
            UG2_TAG_GAME_MODE if !item.is_empty() => {
                value["gameMode"] = Value::Bool(item[0] != 0);
            }
            UG2_TAG_PROMPT_SOUND_INFO if len >= 2 => {
                value["promptLanguage"] =
                    Value::String(PromptLanguage::from_protocol_value(item[0]).into());
                value["promptVolume"] = json!(item[1]);
            }
            UG2_TAG_ANC_TYPE if !item.is_empty() => {
                value["ancMode"] = Value::String(anc_mode_from_value(item[0]).to_string());
            }
            UG2_TAG_ANC_DEPTH if !item.is_empty() => {
                value["ancDepth"] = Value::String(anc_depth_from_value(item[0]).to_string());
            }
            UG2_TAG_SPATIAL_AUDIO if !item.is_empty() => {
                value["spatialAudio"] = Value::Bool(item[0] != 0);
            }
            UG2_TAG_DUAL_LINK if !item.is_empty() => {
                value["dualLink"] = Value::Bool(item[0] != 0);
            }
            UG2_TAG_CONNECTED_DEVICE_INFO if len >= 7 => {
                value["connectedDevice"] = json!({
                    "mobileMac": bytes_to_mac(&item[..6]),
                    "mobilePhoneName": bytes_to_string(&item[6..]),
                });
            }
            UG2_TAG_BOX_MAC if len >= 6 => {
                value["boxMac"] = Value::String(bytes_to_mac(&item[..6]));
            }
            UG2_TAG_IN_BOX if !item.is_empty() => {
                value["inBox"] = Value::Bool(item[0] != 0);
            }
            UG2_TAG_WIND_NOISE if !item.is_empty() => {
                value["windNoise"] = Value::Bool(item[0] != 0);
            }
            UG2_TAG_MAX_PACKET_LENGTH if !item.is_empty() => {
                value["maxPacketLength"] = json!(item[0]);
            }
            _ => {}
        }
        index += len;
    }
    value["success"] = Value::Bool(true);
    value
}

fn ug2_command_name(command_id: u8) -> &'static str {
    match command_id {
        UG2_MAGIC_DEVICE_INFO => "GET_INFO",
        UG2_MAGIC_EQ => "EQ_SET",
        UG2_MAGIC_FACTORY_RESET => "FACTORY_RESET",
        UG2_MAGIC_PROMPT => "PROMPT",
        UG2_MAGIC_ANC => "ANC_MODE",
        _ => "UNKNOWN",
    }
}

fn ug2_info_type(field: &str) -> Option<u8> {
    match field {
        "battery" => Some(UG2_TAG_BATTERY),
        "firmwareVersion" => Some(UG2_TAG_FIRMWARE_VERSION),
        "deviceName" | "bleName" => Some(UG2_TAG_DEVICE_NAME),
        "equalizer" => Some(UG2_TAG_EQ),
        "gameMode" => Some(UG2_TAG_GAME_MODE),
        "promptSoundInfo" => Some(UG2_TAG_PROMPT_SOUND_INFO),
        "ANCType" => Some(UG2_TAG_ANC_TYPE),
        "ANCDepth" => Some(UG2_TAG_ANC_DEPTH),
        "spatialSoundEffects" => Some(UG2_TAG_SPATIAL_AUDIO),
        "deviceDualConnection" => Some(UG2_TAG_DUAL_LINK),
        "connectedDeviceInfo" => Some(UG2_TAG_CONNECTED_DEVICE_INFO),
        "boxMac" => Some(UG2_TAG_BOX_MAC),
        "windNoise" => Some(UG2_TAG_WIND_NOISE),
        "inBox" => Some(UG2_TAG_IN_BOX),
        "maxPacketLength" => Some(UG2_TAG_MAX_PACKET_LENGTH),
        _ => None,
    }
}

pub fn map_ug1_anc_mode_value(value: &str) -> u8 {
    match value {
        "off" => 208,                          // 0xD0
        "transparent" | "transparency" => 210, // 0xD2
        "deep" => 161,                         // 0xA1
        "medium" => 177,                       // 0xB1
        "light" => 193,                        // 0xC1
        "adaptive" => 209,                     // 0xD1
        _ => 209,
    }
}

pub fn map_ug1_anc_depth_value(value: &str) -> u8 {
    match value {
        "deep" => 161,                         // 0xA1
        "medium" => 177,                       // 0xB1
        "light" => 193,                        // 0xC1
        "adaptive" => 209,                     // 0xD1
        "transparent" | "transparency" => 210, // 0xD2
        "off" => 208,                          // 0xD0
        _ => 177,
    }
}

pub fn map_ug2_anc_mode_value(value: &str) -> u8 {
    match value {
        "off" => 0,
        "adaptive" => 1,
        "transparent" => 2,
        _ => 0,
    }
}

pub fn map_ug2_anc_depth_value(value: &str) -> u8 {
    match value {
        "deep" => 0,
        "medium" => 1,
        "light" => 2,
        _ => 1,
    }
}

pub fn ug1_anc_value_to_mode(value: u8) -> &'static str {
    match value {
        0 | 160 | 176 | 192 | 208 => "off",
        2 | 162 | 178 | 194 | 210 => "transparent",
        1 | 161 | 177 | 193 | 209 => "adaptive",
        _ => "unknown",
    }
}

pub fn ug1_anc_value_to_depth(value: u8) -> &'static str {
    match value {
        160..=162 => "deep",
        176..=178 => "medium",
        192..=194 => "light",
        208..=210 | 0..=2 => "adaptive",
        _ => "unknown",
    }
}

fn anc_mode_from_value(value: u8) -> &'static str {
    match value {
        0 => "off",
        1 => "adaptive",
        2 => "transparent",
        _ => "unknown",
    }
}

fn anc_depth_from_value(value: u8) -> &'static str {
    match value {
        0 => "deep",
        1 => "medium",
        2 => "light",
        _ => "unknown",
    }
}

fn bytes_to_string(bytes: &[u8]) -> String {
    let bytes = bytes
        .iter()
        .copied()
        .take_while(|byte| *byte != 0)
        .collect::<Vec<_>>();
    String::from_utf8_lossy(&bytes).trim().to_string()
}

fn bytes_to_version_string(bytes: &[u8]) -> String {
    if bytes
        .iter()
        .all(|byte| byte.is_ascii_graphic() || *byte == b'.')
    {
        return bytes_to_string(bytes);
    }
    bytes
        .iter()
        .map(|byte| byte.to_string())
        .collect::<Vec<_>>()
        .join(".")
}

fn bytes_to_ug1_version_string(bytes: &[u8]) -> String {
    let primary = bytes.get(0..3).unwrap_or(&[]);
    if primary.iter().any(|byte| *byte != 0) && primary.len() == 3 {
        return format!("{}.{}.{}", primary[0], primary[1], primary[2]);
    }

    let secondary = bytes.get(3..6).unwrap_or(&[]);
    if secondary.iter().any(|byte| *byte != 0) && secondary.len() == 3 {
        return format!("{}.{}.{}", secondary[0], secondary[1], secondary[2]);
    }

    "0.0.0".to_string()
}

fn bytes_to_mac(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|byte| format!("{:02X}", byte))
        .collect::<Vec<_>>()
        .join(":")
}

pub fn hex_encode(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|byte| format!("{:02X}", byte))
        .collect::<String>()
}

pub fn hex_decode(input: &str) -> Result<Vec<u8>> {
    let cleaned: String = input
        .chars()
        .filter(|c| !c.is_whitespace() && *c != ':' && *c != '-')
        .collect();
    if cleaned.is_empty() {
        return Err(anyhow!("hex payload cannot be empty"));
    }
    if !cleaned.len().is_multiple_of(2) {
        return Err(anyhow!("hex payload must have an even number of hex digits"));
    }
    let mut out = Vec::with_capacity(cleaned.len() / 2);
    for chunk in cleaned.as_bytes().chunks(2) {
        let pair = std::str::from_utf8(chunk)?;
        let byte = u8::from_str_radix(pair, 16)
            .map_err(|_| anyhow!("invalid hex byte `{pair}`"))?;
        out.push(byte);
    }
    Ok(out)
}

pub fn crc16(bytes: &[u8]) -> u16 {
    let mut crc = 0xFFFFu16;
    for byte in bytes {
        let mut value = crc ^ u16::from(*byte);
        for _ in 0..8 {
            value = if value & 1 != 0 {
                (value >> 1) ^ 0xA001
            } else {
                value >> 1
            };
        }
        crc = value;
    }
    crc
}
