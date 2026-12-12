use anyhow::{Result, anyhow};

use crate::device::{CatalogMatchKind, Device, DeviceOrigin};
use crate::protocol::ProtocolType;

pub const DEFAULT_RFCOMM_CHANNEL: u8 = 1;

struct CatalogEntry {
    canonical_tokens: &'static [&'static str],
    protocol_type: ProtocolType,
    product_serial_no: &'static str,
    device_unique_code: &'static str,
    is_over_ear: bool,
    has_box: bool,
}

const KNOWN_MODELS: &[CatalogEntry] = &[
    CatalogEntry {
        canonical_tokens: &["hitune", "max5c"],
        protocol_type: ProtocolType::Ug1,
        product_serial_no: "max5c_ota",
        device_unique_code: "UGREEN-MAX5C",
        is_over_ear: true,
        has_box: false,
    },
    CatalogEntry {
        canonical_tokens: &["hitune", "max5", "pro"],
        protocol_type: ProtocolType::Ug1,
        product_serial_no: "max5pro_ota",
        device_unique_code: "UGREEN-MAX5PRO",
        is_over_ear: true,
        has_box: false,
    },
    CatalogEntry {
        canonical_tokens: &["hitune", "max5"],
        protocol_type: ProtocolType::Ug1,
        product_serial_no: "max5_ota",
        device_unique_code: "UGREEN-MAX5",
        is_over_ear: true,
        has_box: false,
    },
    CatalogEntry {
        canonical_tokens: &["hitune", "max6"],
        protocol_type: ProtocolType::Ug3,
        product_serial_no: "max6_ota",
        device_unique_code: "UGREEN-MAX6",
        is_over_ear: true,
        has_box: false,
    },
    CatalogEntry {
        canonical_tokens: &["hitune", "h6", "pro"],
        protocol_type: ProtocolType::Ug2,
        product_serial_no: "h6_pro_ota",
        device_unique_code: "UGREEN-H6PRO",
        is_over_ear: false,
        has_box: true,
    },
    CatalogEntry {
        canonical_tokens: &["hitune", "t6s"],
        protocol_type: ProtocolType::Ug1,
        product_serial_no: "t6s_ota",
        device_unique_code: "UGREEN-T6S",
        is_over_ear: false,
        has_box: true,
    },
    CatalogEntry {
        canonical_tokens: &["hitune", "t6"],
        protocol_type: ProtocolType::Ug1,
        product_serial_no: "t6_ota",
        device_unique_code: "UGREEN-T6",
        is_over_ear: false,
        has_box: true,
    },
    CatalogEntry {
        canonical_tokens: &["hitune", "x6"],
        protocol_type: ProtocolType::Ug1,
        product_serial_no: "x6_ota",
        device_unique_code: "UGREEN-X6",
        is_over_ear: false,
        has_box: true,
    },
    CatalogEntry {
        canonical_tokens: &["hitune", "t3"],
        protocol_type: ProtocolType::Ug1,
        product_serial_no: "t3_ota",
        device_unique_code: "UGREEN-T3",
        is_over_ear: false,
        has_box: true,
    },
    CatalogEntry {
        canonical_tokens: &["studio", "pro"],
        protocol_type: ProtocolType::Ug1,
        product_serial_no: "studio_pro_ota",
        device_unique_code: "UGREEN-STUDIOPRO",
        is_over_ear: true,
        has_box: false,
    },
];

/// Normalizes a Bluetooth device name into compact alphanumeric tokens to tolerate
/// casing, hyphens, and spacing variants (e.g. "UGREEN HiTune Max 5c" -> "ugreenhitunemax5c").
fn normalize_compact(input: &str) -> String {
    input
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

pub fn normalize_mac_address(mac: &str) -> Result<String> {
    let cleaned = mac.trim().replace('-', ":");
    let parts: Vec<&str> = cleaned.split(':').collect();
    if parts.len() != 6 {
        return Err(anyhow!(
            "invalid Bluetooth MAC address `{mac}`; expected format AA:BB:CC:DD:EE:FF"
        ));
    }
    let mut formatted = Vec::with_capacity(6);
    for part in parts {
        if part.len() != 2 || !part.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(anyhow!(
                "invalid Bluetooth MAC address `{mac}`; expected 6 hex octets"
            ));
        }
        formatted.push(part.to_ascii_uppercase());
    }
    Ok(formatted.join(":"))
}

/// Matches a discovered Bluetooth device name against known UGREEN models first,
/// then falls back to flexible matching for any device containing `ugreen` or `hitune`.
pub fn catalog_device_for_name(
    name: &str,
    mac_address: &str,
    rfcomm_channel: Option<u8>,
    connected_in_os: bool,
) -> Option<Device> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return None;
    }

    let compact = normalize_compact(trimmed);
    let mac = normalize_mac_address(mac_address).unwrap_or_else(|_| mac_address.trim().to_uppercase());
    let channel = rfcomm_channel.unwrap_or(DEFAULT_RFCOMM_CHANNEL);

    // Match most specific known models first (e.g. max5c / max5pro before max5).
    for entry in KNOWN_MODELS {
        let pattern: String = entry.canonical_tokens.concat();
        if compact.contains(&pattern) {
            return Some(Device::from_runtime(
                mac.clone(),
                trimmed.to_string(),
                entry.protocol_type,
                mac,
                entry.product_serial_no,
                entry.device_unique_code,
                entry.has_box,
                entry.is_over_ear,
                DeviceOrigin::Discovered,
                CatalogMatchKind::ExactModel,
                channel,
                connected_in_os,
            ));
        }
    }

    // Flexible fallback: allow any UGREEN / HiTune Bluetooth audio device so users
    // with unlisted or renamed models can still connect and override protocol/channel.
    if compact.contains("ugreen") || compact.contains("hitune") {
        let likely_over_ear = compact.contains("max") || compact.contains("studio");
        return Some(Device::from_runtime(
            mac.clone(),
            trimmed.to_string(),
            ProtocolType::Ug1,
            mac,
            "ugreen_generic",
            "UGREEN-GENERIC",
            !likely_over_ear,
            likely_over_ear,
            DeviceOrigin::Discovered,
            CatalogMatchKind::GenericUgreen,
            channel,
            connected_in_os,
        ));
    }

    None
}

/// Builds a manually configured device entry with explicit MAC, protocol, and RFCOMM channel.
pub fn manual_device(
    mac_address: &str,
    protocol_type: ProtocolType,
    rfcomm_channel: Option<u8>,
    custom_name: Option<&str>,
) -> Result<Device> {
    let mac = normalize_mac_address(mac_address)?;
    let channel = rfcomm_channel.unwrap_or(DEFAULT_RFCOMM_CHANNEL);
    if !(1..=30).contains(&channel) {
        return Err(anyhow!(
            "invalid RFCOMM channel `{channel}`; expected 1..=30"
        ));
    }

    let name = custom_name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("Manual UGREEN ({})", protocol_type.name()));

    let compact = normalize_compact(&name);
    let is_over_ear = compact.contains("max") || compact.contains("studio");

    Ok(Device::from_runtime(
        mac.clone(),
        name,
        protocol_type,
        mac,
        "manual",
        "UGREEN-MANUAL",
        !is_over_ear,
        is_over_ear,
        DeviceOrigin::Manual,
        CatalogMatchKind::Manual,
        channel,
        false,
    ))
}

/// Synthetic devices used ONLY when the user explicitly activates Demo / Mock mode.
/// Never contains real personal MAC addresses.
pub fn demo_devices() -> Vec<Device> {
    let mut max5c = Device::from_runtime(
        "demo-max5c".into(),
        "UGREEN HiTune Max5c".into(),
        ProtocolType::Ug1,
        "02:00:00:00:01:01".into(),
        "max5c_ota",
        "UGREEN-MAX5C-DEMO",
        false,
        true,
        DeviceOrigin::Demo,
        CatalogMatchKind::Demo,
        1,
        true,
    );
    max5c.firmware_version = "1.2.4".into();
    max5c.hardware_version = "A1".into();
    max5c.battery_right = Some(86);
    max5c.anc_mode = "adaptive".into();
    max5c.anc_depth = 3;
    max5c.anc_depth_label = "deep".into();
    max5c.eq_mode = "classic".into();
    max5c.prompt_language = "English".into();
    max5c.prompt_volume = 8;
    max5c.dual_link = true;
    max5c.state_synced = true;

    let mut h6pro = Device::from_runtime(
        "demo-h6pro".into(),
        "UGREEN HiTune H6 Pro".into(),
        ProtocolType::Ug2,
        "02:00:00:00:02:02".into(),
        "h6_pro_ota",
        "UGREEN-H6PRO-DEMO",
        true,
        false,
        DeviceOrigin::Demo,
        CatalogMatchKind::Demo,
        1,
        true,
    );
    h6pro.firmware_version = "2.0.3".into();
    h6pro.hardware_version = "B2".into();
    h6pro.battery_left = Some(78);
    h6pro.battery_right = Some(82);
    h6pro.battery_box = Some(94);
    h6pro.box_mac = Some("02:00:00:00:02:FF".into());
    h6pro.in_box = Some(false);
    h6pro.anc_mode = "adaptive".into();
    h6pro.anc_depth = 2;
    h6pro.anc_depth_label = "medium".into();
    h6pro.eq_mode = "bass".into();
    h6pro.prompt_language = "English".into();
    h6pro.prompt_volume = 6;
    h6pro.state_synced = true;

    let mut max6 = Device::from_runtime(
        "demo-max6".into(),
        "UGREEN HiTune Max6".into(),
        ProtocolType::Ug3,
        "02:00:00:00:03:03".into(),
        "max6_ota",
        "UGREEN-MAX6-DEMO",
        false,
        true,
        DeviceOrigin::Demo,
        CatalogMatchKind::Demo,
        1,
        true,
    );
    max6.firmware_version = "unknown".into();
    max6.hardware_version = "unknown".into();

    vec![max5c, h6pro, max6]
}

/// Resolves a user-supplied device selector (exact ID, MAC address, or model alias like `max5c`)
/// dynamically against the currently discovered/known device list.
pub fn resolve_device_selector<'a>(devices: &'a [Device], selector: &str) -> Result<&'a Device> {
    let trimmed = selector.trim();
    if trimmed.is_empty() {
        return Err(anyhow!("device selector cannot be empty"));
    }

    // 1. Exact ID or case-insensitive MAC match.
    if let Some(found) = devices.iter().find(|d| {
        d.id.eq_ignore_ascii_case(trimmed) || d.mac_address.eq_ignore_ascii_case(trimmed)
    }) {
        return Ok(found);
    }

    // 2. Normalized substring match against ID or device name (e.g., `max5c`, `h6pro`, `t6`).
    let compact_query = normalize_compact(trimmed);
    let matches: Vec<&Device> = devices
        .iter()
        .filter(|d| {
            normalize_compact(&d.device_name).contains(&compact_query)
                || normalize_compact(&d.id).contains(&compact_query)
        })
        .collect();

    match matches.len() {
        0 => Err(anyhow!(
            "device `{trimmed}` not found among discovered devices; run `scan` or connect by MAC"
        )),
        1 => Ok(matches[0]),
        _ => {
            let names: Vec<String> = matches
                .iter()
                .map(|d| format!("{} ({})", d.device_name, d.id))
                .collect();
            Err(anyhow!(
                "device selector `{trimmed}` is ambiguous; matches: {}",
                names.join(", ")
            ))
        }
    }
}
