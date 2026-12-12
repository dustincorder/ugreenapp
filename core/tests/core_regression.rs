use std::str::FromStr;
use std::time::Duration;
use ugreen_core::catalog::{
    catalog_device_for_name, demo_devices, manual_device, resolve_device_selector,
};
use ugreen_core::device::{CatalogMatchKind, DeviceOrigin, apply_response_to_device};
use ugreen_core::protocol::{
    AncDepth, AncMode, EqPreset, PromptLanguage, ProtocolCommand, ProtocolFacade,
    ProtocolSupportLevel, ProtocolType, UG1_CMD_DEVICE_STATE, UG1_CMD_DUAL_CONNECT,
    UG1_CMD_GAME_MODE, UG1_CMD_HIGH_QUALITY, UG1_CMD_SPATIAL_AUDIO, UG1_REQ_HEADER,
    UG2_MAGIC_ANC, UG2_MAGIC_DEVICE_INFO, UG2_MAGIC_EQ, UG2_TAG_BATTERY, UG2_TAG_BOX_MAC,
    UG2_TAG_IN_BOX, UG2_TAG_WIND_NOISE, UgProtocolFacade, build_ug1_response_frame, decode_ug1,
    decode_ug2, find_complete_ug2_direct_frame, hex_decode, hex_encode, map_ug1_anc_mode_value,
    parse_anc_input, ug1_anc_value_to_depth, ug1_anc_value_to_mode, unwrap_rcsp_custom,
    wrap_rcsp_custom, wrap_rcsp_custom_response,
};
use ugreen_core::service::{DeviceService, ManualConnectOptions};
use ugreen_core::transport::mock::ScriptedBluetoothBackend;
use ugreen_core::transport::{
    DiscoveredBluetoothDevice, FramingMode, ProtocolTransport, Transport, TransportTarget,
    format_mac_u64, parse_mac_bytes_le, parse_mac_u64,
};

#[test]
fn test_ug1_encode_switches() {
    let facade = UgProtocolFacade::new();
    let commands = [
        (
            ProtocolCommand::SetGameMode { enabled: true },
            UG1_CMD_GAME_MODE,
            vec![1],
        ),
        (
            ProtocolCommand::SetGameMode { enabled: false },
            UG1_CMD_GAME_MODE,
            vec![0],
        ),
        (
            ProtocolCommand::SetDualConnect { enabled: true },
            UG1_CMD_DUAL_CONNECT,
            vec![1],
        ),
        (
            ProtocolCommand::SetDualConnect { enabled: false },
            UG1_CMD_DUAL_CONNECT,
            vec![0],
        ),
        (
            ProtocolCommand::SetSpatialAudio { enabled: true },
            UG1_CMD_SPATIAL_AUDIO,
            vec![1],
        ),
        (
            ProtocolCommand::SetSpatialAudio { enabled: false },
            UG1_CMD_SPATIAL_AUDIO,
            vec![0],
        ),
        (
            ProtocolCommand::SetHighQuality { enabled: true },
            UG1_CMD_HIGH_QUALITY,
            vec![1],
        ),
        (
            ProtocolCommand::SetHighQuality { enabled: false },
            UG1_CMD_HIGH_QUALITY,
            vec![0],
        ),
    ];

    for (cmd, expected_cmd_id, expected_data) in commands {
        let payload = cmd.payload(ProtocolType::Ug1);
        let encoded = facade
            .encode_inner(ProtocolType::Ug1, &cmd, &payload, 0)
            .expect("encode UG1 failed");
        assert_eq!(encoded[0..3], UG1_REQ_HEADER);
        assert_eq!(encoded[3], expected_cmd_id);
        assert_eq!(encoded[4], expected_data.len() as u8);
        assert_eq!(&encoded[5..5 + expected_data.len()], expected_data.as_slice());
    }
}

#[test]
fn regression_ug1_high_quality_disable_does_not_force_game_or_dual_on() {
    let mut device = demo_devices().remove(0);
    device.high_quality = true;
    device.game_mode = false;
    device.dual_link = false;

    // Decode UG1_CMD_HIGH_QUALITY response with payload [0] (LDAC disabled).
    let raw_off = build_ug1_response_frame(UG1_CMD_HIGH_QUALITY, 1, &[0]);
    let decoded_off = decode_ug1(&raw_off).expect("decode UG1 HQ off");
    assert_eq!(decoded_off.data["highQuality"], false);
    assert!(
        decoded_off.data.get("gameMode").is_none(),
        "disabling LDAC must not emit gameMode=true"
    );
    assert!(
        decoded_off.data.get("dualLink").is_none(),
        "disabling LDAC must not emit dualLink=true"
    );

    apply_response_to_device(
        &mut device,
        &ProtocolCommand::SetHighQuality { enabled: false },
        &decoded_off,
    );
    assert!(!device.high_quality);
    assert!(!device.game_mode);
    assert!(!device.dual_link);

    // Now test enabling LDAC while game_mode and dual_link are true.
    device.game_mode = true;
    device.dual_link = true;
    let raw_on = build_ug1_response_frame(UG1_CMD_HIGH_QUALITY, 1, &[1]);
    let decoded_on = decode_ug1(&raw_on).expect("decode UG1 HQ on");
    assert_eq!(decoded_on.data["highQuality"], true);
    assert_eq!(decoded_on.data["gameMode"], false);
    assert_eq!(decoded_on.data["dualLink"], false);

    apply_response_to_device(
        &mut device,
        &ProtocolCommand::SetHighQuality { enabled: true },
        &decoded_on,
    );
    assert!(device.high_quality);
    assert!(!device.game_mode);
    assert!(!device.dual_link);
}

#[test]
fn regression_box_mac_and_in_box_preserve_device_fields() {
    let mut device =
        catalog_device_for_name("UGREEN HiTune H6 Pro", "AA:BB:CC:DD:EE:02", Some(1), true)
            .expect("catalog H6 Pro");
    assert!(device.has_box);
    assert_eq!(device.mac_address, "AA:BB:CC:DD:EE:02");

    // Build UG2 GET_INFO TLV frame with boxMac, inBox=false, windNoise=true, battery.
    let mut tlv = Vec::new();
    tlv.extend_from_slice(&[UG2_TAG_BATTERY, 3, 71, 74, 90]);
    tlv.extend_from_slice(&[UG2_TAG_BOX_MAC, 6, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66]);
    tlv.extend_from_slice(&[UG2_TAG_IN_BOX, 1, 0]);
    tlv.extend_from_slice(&[UG2_TAG_WIND_NOISE, 1, 1]);

    let mut frame = vec![UG2_MAGIC_DEVICE_INFO, 0, 0, tlv.len() as u8];
    frame.extend_from_slice(&tlv);

    let decoded = decode_ug2(&frame).expect("decode UG2 GET_INFO");
    apply_response_to_device(&mut device, &ProtocolCommand::query_info(), &decoded);

    assert_eq!(
        device.mac_address, "AA:BB:CC:DD:EE:02",
        "boxMac must never overwrite device.mac_address"
    );
    assert_eq!(device.box_mac.as_deref(), Some("11:22:33:44:55:66"));
    assert!(device.has_box, "inBox=false must not overwrite static has_box");
    assert_eq!(device.in_box, Some(false));
    assert!(device.wind_noise);
    assert_eq!(device.battery_left, Some(71));
    assert_eq!(device.battery_right, Some(74));
    assert_eq!(device.battery_box, Some(90));
}

#[test]
fn regression_no_hardcoded_personal_mac_and_explicit_demo_separation() {
    let demos = demo_devices();
    assert!(!demos.is_empty());
    for d in &demos {
        assert_ne!(d.mac_address, "3C:78:AD:8D:E2:EA");
        assert_ne!(d.id, "3C:78:AD:8D:E2:EA");
        assert_eq!(d.origin, DeviceOrigin::Demo);
    }

    // Real backend returning zero Bluetooth devices must NOT silently fall back to fake devices.
    let (backend, _) = ScriptedBluetoothBackend::new(|_| None);
    let transport = Box::new(ProtocolTransport::new(Box::new(backend)));
    let mut service = DeviceService::with_transport(transport, false);
    service.scan_start().expect("empty scan should succeed");
    assert!(service.devices().is_empty());
    assert!(!service.is_demo_mode());
}

#[test]
fn regression_flexible_catalog_matching_and_manual_override() {
    // Exact / normalized matches
    let max5c = catalog_device_for_name("UGREEN HiTune Max 5c", "aa-bb-cc-dd-ee-01", Some(3), true)
        .expect("should match Max5c with space");
    assert_eq!(max5c.protocol_type, ProtocolType::Ug1);
    assert_eq!(max5c.mac_address, "AA:BB:CC:DD:EE:01");
    assert_eq!(max5c.rfcomm_channel, 3);
    assert_eq!(max5c.match_kind, CatalogMatchKind::ExactModel);
    assert!(max5c.is_over_ear_headphones);

    let h6 = catalog_device_for_name("ugreen hitune h6 pro", "AA:BB:CC:DD:EE:02", None, false)
        .expect("case-insensitive H6 Pro");
    assert_eq!(h6.protocol_type, ProtocolType::Ug2);
    assert_eq!(h6.rfcomm_channel, 1);

    let max6 = catalog_device_for_name("UGREEN HiTune Max6", "AA:BB:CC:DD:EE:03", None, true)
        .expect("Max6");
    assert_eq!(max6.protocol_type, ProtocolType::Ug3);

    // Generic UGREEN / HiTune fallback (was previously rejected by 5-name whitelist!)
    let unlisted =
        catalog_device_for_name("UGREEN HiTune S5", "AA:BB:CC:DD:EE:04", Some(2), true)
            .expect("generic UGREEN device should match");
    assert_eq!(unlisted.protocol_type, ProtocolType::Ug1);
    assert_eq!(unlisted.match_kind, CatalogMatchKind::GenericUgreen);
    assert_eq!(unlisted.rfcomm_channel, 2);

    // Unrelated Bluetooth device should not match
    assert!(catalog_device_for_name("Sony WH-1000XM5", "AA:BB:CC:DD:EE:05", None, true).is_none());

    // Manual override
    let manual = manual_device("11:22:33:44:55:66", ProtocolType::Ug2, Some(7), Some("Lab Unit"))
        .expect("manual device");
    assert_eq!(manual.protocol_type, ProtocolType::Ug2);
    assert_eq!(manual.rfcomm_channel, 7);
    assert_eq!(manual.device_name, "Lab Unit");
    assert_eq!(manual.origin, DeviceOrigin::Manual);

    // Dynamic alias resolution without hardcoded MACs
    let list = vec![max5c, h6];
    let resolved = resolve_device_selector(&list, "max5c").expect("alias max5c");
    assert_eq!(resolved.mac_address, "AA:BB:CC:DD:EE:01");
}

#[test]
fn regression_ug2_set_commands_fall_back_to_rcsp_and_cache_framing() {
    // Device ignores direct UG2 frames and only responds to RCSP-wrapped frames (FE DC BA ... EF).
    let (backend, written) = ScriptedBluetoothBackend::new(|tx| {
        if tx.starts_with(&[0xFE, 0xDC, 0xBA]) {
            let seq = tx[7];
            let inner = unwrap_rcsp_custom(tx).ok()?;
            match inner[0] {
                UG2_MAGIC_ANC => {
                    // Ack ANC type/depth with status=0 (success)
                    let resp_inner = vec![UG2_MAGIC_ANC, 0, 0, 3, inner[4], inner[6], 0];
                    Some(wrap_rcsp_custom_response(&resp_inner, seq, 0))
                }
                UG2_MAGIC_EQ => {
                    let resp_inner = vec![UG2_MAGIC_EQ, 0, 0, 2, inner[4], 0];
                    Some(wrap_rcsp_custom_response(&resp_inner, seq, 0))
                }
                _ => None,
            }
        } else {
            // Ignore raw direct UG2 frames!
            None
        }
    });

    let mut transport = ProtocolTransport::new(Box::new(backend))
        .with_timeouts(Duration::from_millis(50), Duration::from_millis(60));
    let target = TransportTarget {
        mac_address: "AA:BB:CC:DD:EE:02".to_string(),
        protocol: ProtocolType::Ug2,
        rfcomm_channel: 1,
        channel_overridden: false,
    };

    // 1. SetAnc must NOT return fake "status: sent"; it must try direct, fail, and succeed via RCSP!
    let cmd_anc = ProtocolCommand::SetAnc {
        mode: AncMode::Adaptive,
        depth: Some(AncDepth::Deep),
    };
    let payload_anc = cmd_anc.payload(ProtocolType::Ug2);
    let resp_anc = transport
        .send(&target, &cmd_anc, &payload_anc)
        .expect("UG2 SetAnc should succeed via RCSP fallback");
    assert!(resp_anc.success);
    assert_eq!(resp_anc.data["ancDepth"], "deep");
    assert_eq!(
        transport.cached_framing("AA:BB:CC:DD:EE:02"),
        Some(FramingMode::Rcsp)
    );

    // 2. Subsequent SetEq should use cached RCSP immediately on the first write (only 1 write added).
    let writes_before = written.lock().unwrap().len();
    assert_eq!(writes_before, 2, "first command tries direct then RCSP");

    let cmd_eq = ProtocolCommand::SetEq {
        mode: EqPreset::Rock,
    };
    let payload_eq = cmd_eq.payload(ProtocolType::Ug2);
    let resp_eq = transport
        .send(&target, &cmd_eq, &payload_eq)
        .expect("UG2 SetEq should succeed via cached RCSP");
    assert!(resp_eq.success);
    assert_eq!(resp_eq.data["eqMode"], "rock");
    assert_eq!(
        written.lock().unwrap().len(),
        writes_before + 1,
        "cached RCSP avoids extra direct attempt"
    );
}

#[test]
fn regression_ug2_direct_frame_4_byte_header() {
    // [cmd=32 (EQ), flags=0, rsv=0, len=2, eq=5 (rock), status=0]
    let bytes = vec![UG2_MAGIC_EQ, 0, 0, 2, 5, 0];
    let frame = find_complete_ug2_direct_frame(&bytes).expect("should find complete 6-byte frame");
    assert_eq!(frame, bytes);
    let decoded = decode_ug2(&frame).expect("decode UG2 direct frame");
    assert!(decoded.success);
    assert_eq!(decoded.data["eqMode"], "rock");
}

#[test]
fn regression_eq_presets_and_anc_depth_mappings() {
    let expected = [
        ("jazz", EqPreset::Jazz, 1),
        ("electronic", EqPreset::Electronic, 2),
        ("pop", EqPreset::Pop, 3),
        ("classical", EqPreset::Classical, 4),
        ("rock", EqPreset::Rock, 5),
        ("bass", EqPreset::Bass, 6),
        ("treble", EqPreset::Treble, 7),
        ("classic", EqPreset::Classic, 8),
    ];

    for (name, preset, val) in expected {
        assert_eq!(EqPreset::from_str(name).unwrap(), preset);
        assert_eq!(preset.protocol_value(), val);
        assert_eq!(EqPreset::from_protocol_value(val), preset);
    }

    assert_eq!(EqPreset::from_str("balanced").unwrap(), EqPreset::Classic);
    assert_eq!(EqPreset::from_str("popular").unwrap(), EqPreset::Pop);
    assert!(
        EqPreset::from_str("folk").is_err(),
        "unmapped `folk` must be rejected instead of silently falling back"
    );

    // ANC depth 1=light, 2=medium, 3=deep for both UG1 and UG2
    let facade = UgProtocolFacade::new();
    let cases = [
        (1u8, AncDepth::Light, 193u8, 2u8),
        (2u8, AncDepth::Medium, 177u8, 1u8),
        (3u8, AncDepth::Deep, 161u8, 0u8),
    ];
    for (num, expected_depth, expected_ug1_byte, expected_ug2_byte) in cases {
        let (mode, depth) = parse_anc_input("adaptive", Some(num)).unwrap();
        assert_eq!(mode, AncMode::Adaptive);
        assert_eq!(depth, Some(expected_depth));

        let cmd = ProtocolCommand::SetAnc { mode, depth };
        let ug1_bytes = facade
            .encode_inner(ProtocolType::Ug1, &cmd, &cmd.payload(ProtocolType::Ug1), 0)
            .unwrap();
        assert_eq!(ug1_bytes[5], expected_ug1_byte);

        let ug2_bytes = facade
            .encode_inner(ProtocolType::Ug2, &cmd, &cmd.payload(ProtocolType::Ug2), 0)
            .unwrap();
        assert_eq!(ug2_bytes, vec![UG2_MAGIC_ANC, 1, 0, 3, 2, 1, expected_ug2_byte]);
    }

    // Shorthand `deep` maps cleanly for UG2 as well (not `off`!)
    let (mode, depth) = parse_anc_input("deep", None).unwrap();
    assert_eq!((mode, depth), (AncMode::Adaptive, Some(AncDepth::Deep)));
    assert!(parse_anc_input("off", Some(2)).is_err());
    assert!(parse_anc_input("adaptive", Some(0)).is_err());
    assert!(parse_anc_input("adaptive", Some(4)).is_err());

    // UG1 mode/depth decode parity
    assert_eq!(map_ug1_anc_mode_value("off"), 208);
    assert_eq!(ug1_anc_value_to_mode(161), "adaptive");
    assert_eq!(ug1_anc_value_to_depth(161), "deep");
    assert_eq!(ug1_anc_value_to_depth(177), "medium");
    assert_eq!(ug1_anc_value_to_depth(193), "light");
}

#[test]
fn test_capabilities_ug3_guard_and_factory_reset_safety() {
    assert_eq!(
        ProtocolType::Ug1.capabilities().support_level,
        ProtocolSupportLevel::Full
    );
    assert!(ProtocolType::Ug1.capabilities().can_set_high_quality);

    let ug2_caps = ProtocolType::Ug2.capabilities();
    assert_eq!(ug2_caps.support_level, ProtocolSupportLevel::Partial);
    assert!(ug2_caps.can_set_anc);
    assert!(ug2_caps.can_set_eq);
    assert!(!ug2_caps.can_set_high_quality);
    assert!(!ug2_caps.can_set_game_mode);

    let ug3_caps = ProtocolType::Ug3.capabilities();
    assert_eq!(ug3_caps.support_level, ProtocolSupportLevel::Unsupported);
    assert!(!ug3_caps.can_query_info);

    // Demo service tests: UG3 rejected cleanly, factory reset requires confirm=true
    let mut service = DeviceService::new_demo();
    service.connect("max6").expect("connect demo max6");
    assert!(service.query_info(None).is_err());

    service.connect("max5c").expect("connect demo max5c");
    assert!(service.factory_reset(false).is_err());
    let snap = service.factory_reset(true).expect("confirmed factory reset");
    assert_eq!(snap.active_device.unwrap().anc_mode, "off");
}

#[test]
fn test_ug1_max5c_over_ear_primary_battery_and_demo_flow() {
    let mut state_bytes = vec![0u8; 30];
    state_bytes[0] = 0xFF;
    state_bytes[1] = 85;
    state_bytes[2] = 0xFF;
    state_bytes[3] = 161; // deep ANC
    state_bytes[4] = 6; // bass EQ
    state_bytes[5] = 1; // dual_link
    state_bytes[6] = 1; // game_mode
    state_bytes[7] = 1; // high_quality ON -> excludes dual_link & game_mode
    state_bytes[16] = 0; // English
    state_bytes[19] = 10; // vol 10

    let frame = build_ug1_response_frame(UG1_CMD_DEVICE_STATE, 1, &state_bytes);
    let decoded = decode_ug1(&frame).expect("decode UG1 state");

    let mut max5c =
        catalog_device_for_name("UGREEN HiTune Max5c", "AA:BB:CC:DD:EE:01", Some(1), true)
            .unwrap();
    apply_response_to_device(&mut max5c, &ProtocolCommand::query_info(), &decoded);
    let snap = max5c.snapshot(true);

    assert_eq!(snap.battery_left, None);
    assert_eq!(snap.battery_right, Some(85));
    assert_eq!(snap.battery_primary, Some(85));
    assert_eq!(snap.anc_mode, "adaptive");
    assert_eq!(snap.anc_depth, 3);
    assert_eq!(snap.anc_depth_label, "deep");
    assert_eq!(snap.eq_mode, "bass");
    assert!(snap.high_quality);
    assert!(!snap.dual_link);
    assert!(!snap.game_mode);
    assert_eq!(snap.prompt_language, "English");
    assert_eq!(snap.prompt_volume, 10);
}

#[test]
fn test_rcsp_and_hex_and_address_helpers() {
    let inner = vec![39, 1, 0, 2, 1, 0];
    let wrapped = wrap_rcsp_custom(&inner, 5);
    assert_eq!(unwrap_rcsp_custom(&wrapped).unwrap(), inner);

    let encoded = hex_encode(&[0xAA, 0xBB, 0x05]);
    assert_eq!(encoded, "AABB05");
    assert_eq!(hex_decode("aa bb:05").unwrap(), vec![0xAA, 0xBB, 0x05]);
    assert!(hex_decode("ABC").is_err());

    assert_eq!(
        parse_mac_bytes_le("11:22:33:44:55:66").unwrap(),
        [0x66, 0x55, 0x44, 0x33, 0x22, 0x11]
    );
    let u64_mac = parse_mac_u64("11:22:33:44:55:66").unwrap();
    assert_eq!(u64_mac, 0x0000_1122_3344_5566);
    assert_eq!(format_mac_u64(u64_mac), "11:22:33:44:55:66");

    assert_eq!(ProtocolType::normalize_id(4), ProtocolType::Ug2);
    assert_eq!(
        ProtocolType::from_str("Zhongke_Lanxun").unwrap(),
        ProtocolType::Ug2
    );
    assert_eq!(
        PromptLanguage::from_str("en").unwrap(),
        PromptLanguage::English
    );
    assert_eq!(
        PromptLanguage::from_str("zh").unwrap(),
        PromptLanguage::Chinese
    );
}

#[test]
fn test_service_fast_scan_skips_sdp_and_manual_connect_overrides_channel() {
    let (backend, _) = ScriptedBluetoothBackend::new(|_| None);
    let backend = backend
        .with_sdp_channel(Some(4))
        .with_devices(vec![
            DiscoveredBluetoothDevice {
                mac_address: "AA:BB:CC:DD:EE:01".into(),
                name: "Logitech MX Master 3S".into(),
                connected_in_os: false,
                paired: true,
            },
            DiscoveredBluetoothDevice {
                mac_address: "AA:BB:CC:DD:EE:10".into(),
                name: "UGREEN HiTune Max5c".into(),
                connected_in_os: true,
                paired: true,
            },
        ]);
    let mut service = DeviceService::with_transport(
        Box::new(ProtocolTransport::new(Box::new(backend))),
        false,
    );

    let snap = service.scan_start().unwrap();
    // Scanning flag resets cleanly after completion; non-UGREEN filtered out; default channel 1 used without blocking SDP.
    assert!(!snap.scanning);
    assert_eq!(snap.discovered_devices.len(), 1);
    assert_eq!(snap.discovered_devices[0].rfcomm_channel, 1);

    // begin_scan -> scan_stop lifecycle
    let _ = service.begin_scan();
    assert!(service.is_scanning());
    let stopped = service.scan_stop();
    assert!(!stopped.scanning);

    let manual_snap = service
        .connect_manual(ManualConnectOptions {
            mac_address: "AA:BB:CC:DD:EE:20".into(),
            protocol: ProtocolType::Ug2,
            rfcomm_channel: Some(9),
            name: Some("Manual H6".into()),
        })
        .unwrap();
    assert_eq!(manual_snap.rfcomm_channel, 9);
    assert_eq!(manual_snap.protocol_name, "UG2");
}

#[test]
fn regression_persistent_session_receives_unsolicited_ug1_anc_button_and_preserves_command_reply() {
    use std::sync::{Arc, Mutex};
    use ugreen_core::protocol::UG1_CMD_EQ;

    let (backend, _) = ScriptedBluetoothBackend::new(|tx| {
        // Respond to SetEq (UG1_CMD_EQ = 5) with a valid UG1 response frame.
        if tx.len() >= 6 && tx[0..3] == UG1_REQ_HEADER && tx[3] == UG1_CMD_EQ {
            Some(build_ug1_response_frame(UG1_CMD_EQ, 1, &[tx[5]]))
        } else {
            None
        }
    });
    let push_rx = backend.push_handle();
    let backend = backend.with_devices(vec![DiscoveredBluetoothDevice {
        mac_address: "AA:BB:CC:DD:EE:10".into(),
        name: "UGREEN HiTune Max5c".into(),
        connected_in_os: true,
        paired: true,
    }]);

    let mut transport = ProtocolTransport::new(Box::new(backend))
        .with_timeouts(Duration::from_millis(100), Duration::from_millis(400));

    let received = Arc::new(Mutex::new(Vec::new()));
    let received_clone = Arc::clone(&received);

    let target = TransportTarget {
        mac_address: "AA:BB:CC:DD:EE:10".into(),
        protocol: ProtocolType::Ug1,
        rfcomm_channel: 1,
        channel_overridden: false,
    };

    transport.start_session(
        target.clone(),
        Arc::new(move |frame| {
            received_clone.lock().unwrap().push(frame);
        }),
    );

    // 1. Simulate physical ANC button press -> Transparency (0xD2 = 210).
    push_rx
        .lock()
        .unwrap()
        .extend([0x85u8, 0x86, 0x87, 0x00, 0x02, 210]);

    let deadline = std::time::Instant::now() + Duration::from_millis(600);
    while received.lock().unwrap().is_empty() && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(15));
    }
    assert_eq!(received.lock().unwrap().len(), 1);
    let hw_frame = received.lock().unwrap()[0].clone();
    assert_eq!(hw_frame.command, "HW_REPORT_02");
    assert_eq!(hw_frame.data["ancMode"], "transparent");

    // Verify DeviceService applies the unsolicited frame cleanly to the active Max5c.
    let (svc_backend, _) = ScriptedBluetoothBackend::new(|_| None);
    let svc_backend = svc_backend.with_devices(vec![DiscoveredBluetoothDevice {
        mac_address: "AA:BB:CC:DD:EE:10".into(),
        name: "UGREEN HiTune Max5c".into(),
        connected_in_os: true,
        paired: true,
    }]);
    let mut service = DeviceService::with_transport(
        Box::new(ProtocolTransport::new(Box::new(svc_backend))),
        false,
    );
    service.scan_start().unwrap();
    service.connect("max5c").unwrap();
    assert!(service.apply_unsolicited_frame("AA:BB:CC:DD:EE:10", hw_frame));
    assert_eq!(service.active_device().unwrap().anc_mode, "transparent");

    // 2. Inject an unsolicited ANC-deep hardware push RIGHT BEFORE an outbound SetEq command.
    //    The session must dispatch the hardware push AND still return the EQ_SET reply cleanly.
    push_rx
        .lock()
        .unwrap()
        .extend([0x85u8, 0x86, 0x87, 0x00, 0x02, 161]);
    let eq_cmd = ProtocolCommand::SetEq {
        mode: EqPreset::Jazz,
    };
    let reply = transport
        .send(&target, &eq_cmd, &eq_cmd.payload(ProtocolType::Ug1))
        .expect("SetEq must succeed even when preceded by unsolicited HW frame");
    assert_eq!(reply.command, "EQ_SET");
    assert_eq!(reply.data["eqMode"], "jazz");

    let deadline = std::time::Instant::now() + Duration::from_millis(500);
    while received.lock().unwrap().len() < 2 && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(15));
    }
    assert_eq!(received.lock().unwrap().len(), 2);
    assert_eq!(received.lock().unwrap()[1].data["ancMode"], "adaptive");
    assert_eq!(received.lock().unwrap()[1].data["ancDepth"], "deep");

    transport.stop_session();
}

#[cfg(target_os = "linux")]
#[test]
fn test_linux_sdptool_parser_prefers_spp_channel() {
    use ugreen_core::transport::linux::parse_sdptool_rfcomm_channel;
    let sample = r#"
Service Name: Handsfree
Protocol Descriptor List:
  "RFCOMM" (0x0003)
    Channel: 2
Service Name: Serial Port
Service Class ID List:
  "Serial Port" (0x1101)
Protocol Descriptor List:
  "RFCOMM" (0x0003)
    Channel: 5
"#;
    assert_eq!(parse_sdptool_rfcomm_channel(sample), Some(5));
}
