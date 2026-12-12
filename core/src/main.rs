use anyhow::{Result, anyhow};
use clap::{Parser, Subcommand};
use std::io::{self, Write};
use std::str::FromStr;
use ugreen_core::{
    DeviceService, EqPreset, ManualConnectOptions, PromptLanguage, ProtocolType, parse_anc_input,
};

fn main() -> Result<()> {
    let args = AppArgs::parse();
    let demo_env = std::env::var("UGREEN_DEMO")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    let mut service = if args.demo || demo_env {
        DeviceService::new_demo()
    } else {
        let mut svc = DeviceService::new();
        let _ = svc.refresh_devices();
        svc
    };

    if let Some(command) = args.command {
        run_command(command, &mut service, args.json)?;
        return Ok(());
    }

    if service.is_demo_mode() {
        println!("UGREEN CLI [DEMO MODE]. Type `help` for commands, `exit` to quit.");
    } else {
        println!("UGREEN CLI. Type `help` for commands, `exit` to quit.");
    }
    repl(&mut service)?;
    Ok(())
}

fn repl(service: &mut DeviceService) -> Result<()> {
    let stdin = io::stdin();
    loop {
        print!("ugreen> ");
        io::stdout().flush()?;

        let mut line = String::new();
        let read = stdin.read_line(&mut line)?;
        if read == 0 {
            println!();
            break;
        }

        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.eq_ignore_ascii_case("exit") || trimmed.eq_ignore_ascii_case("quit") {
            break;
        }
        if trimmed.eq_ignore_ascii_case("help") {
            print_help();
            continue;
        }

        if let Some(parsed) = parse_inline_command(trimmed)
            && let Err(error) = run_command(parsed.command, service, parsed.json)
        {
            eprintln!("Error: {error}");
        }
    }

    Ok(())
}

struct ParsedInlineCommand {
    command: Command,
    json: bool,
}

fn parse_inline_command(line: &str) -> Option<ParsedInlineCommand> {
    let tokens: Vec<&str> = line.split_whitespace().collect();
    if tokens.is_empty() {
        return None;
    }

    let mut args = Vec::with_capacity(tokens.len() + 1);
    args.push("ugreen");
    args.extend(tokens);

    match AppArgs::try_parse_from(args) {
        Ok(parsed) => parsed.command.map(|command| ParsedInlineCommand {
            command,
            json: parsed.json,
        }),
        Err(err) => {
            eprintln!("{err}");
            None
        }
    }
}

fn print_help() {
    println!("UGREEN CLI");
    println!();
    println!("Quick start:");
    println!("  scan");
    println!("  connect max5c");
    println!("  connect AA:BB:CC:DD:EE:FF --protocol ug1 --channel 1");
    println!("  info");
    println!("  anc off | anc transparency | anc adaptive");
    println!("  anc light | anc medium | anc deep");
    println!("  anc adaptive --depth 1|2|3");
    println!("  eq classic | eq bass | eq pop | eq rock | eq jazz | eq electronic | eq classical | eq treble");
    println!("  lang english | lang chinese");
    println!("  vol 3");
    println!("  fw");
    println!();
    println!("Tips:");
    println!("  Pass `--demo` (or UGREEN_DEMO=1) to use simulated devices without Bluetooth hardware.");
    println!("  If only one device is available, commands like `anc`/`eq`/`info` will auto-select it.");
    println!("  Add `--json` to any command, for example: `scan --json`, `info --json`.");
    println!("  `factory-reset` is blocked unless you pass `--yes-really-reset-device`.");
    println!();
    println!("Commands:");
    println!("  scan | stop-scan | status");
    println!("  connect <device-or-mac> [--protocol ug1|ug2|ug3] [--channel 1-30] [--name <label>]");
    println!("  disconnect");
    println!("  info | fw");
    println!("  anc <off|transparency|adaptive|light|medium|deep> [--depth <1-3>]");
    println!("  eq <classic|bass|pop|rock|jazz|electronic|classical|treble>");
    println!("  lang <english|chinese>");
    println!("  vol <1-15>");
    println!("  wear <true|false>");
    println!("  game <true|false>");
    println!("  dual <true|false>");
    println!("  spatial <true|false>");
    println!("  hq <true|false>");
    println!("  raw <hex-bytes>");
    println!("  factory-reset --yes-really-reset-device");
}

fn run_command(command: Command, service: &mut DeviceService, json_output: bool) -> Result<()> {
    if command.requires_active_device()
        && let Some(auto_name) = service.auto_select_if_single()?
        && !json_output
    {
        println!("Auto-selected {auto_name}");
    }

    command.execute(service)?;

    if json_output {
        println!("{}", serde_json::to_string_pretty(&service.snapshot())?);
    } else {
        print_summary(service, &command);
    }
    Ok(())
}

#[derive(Parser)]
#[command(author, version, about = "UGREEN cross-platform protocol CLI")]
struct AppArgs {
    /// Print full JSON state after the command
    #[arg(long, global = true)]
    json: bool,
    /// Use simulated demo devices instead of real Bluetooth discovery/RFCOMM
    #[arg(long, global = true)]
    demo: bool,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Start scanning for paired/connected UGREEN devices
    #[command(visible_alias = "s")]
    Scan,
    /// Stop scanning
    #[command(visible_alias = "stop")]
    StopScan,
    /// Print the current state snapshot
    #[command(visible_aliases = ["st", "state"])]
    Status,
    /// Connect to a discovered device (or specify a manual MAC + protocol/channel)
    #[command(visible_aliases = ["conn", "use"])]
    Connect {
        /// Device ID, MAC address, or model alias (e.g. `max5c`, `AA:BB:CC:DD:EE:FF`)
        device_id: String,
        /// Optional protocol override (`ug1`, `ug2`, `ug3`)
        #[arg(long)]
        protocol: Option<String>,
        /// Optional RFCOMM channel override (1-30)
        #[arg(long, value_parser = clap::value_parser!(u8).range(1..=30))]
        channel: Option<u8>,
        /// Optional friendly name when connecting manually by MAC
        #[arg(long)]
        name: Option<String>,
    },
    /// Disconnect the active device
    #[command(visible_aliases = ["disc", "dc"])]
    Disconnect,
    /// Refresh the device info cache
    #[command(visible_aliases = ["info", "qi"])]
    QueryInfo,
    /// Fetch firmware/hardware details
    #[command(visible_aliases = ["fw", "qf"])]
    QueryFirmware,
    /// Update ANC mode (and optional depth 1=light, 2=medium, 3=deep)
    #[command(visible_alias = "anc")]
    SetAnc {
        /// Mode (`off`, `transparency`, `adaptive`, `light`, `medium`, `deep`)
        mode: String,
        /// Optional ANC depth (1=light, 2=medium, 3=deep)
        #[arg(short, long, value_parser = clap::value_parser!(u8).range(1..=3))]
        depth: Option<u8>,
    },
    /// Update EQ preset
    #[command(visible_alias = "eq")]
    SetEq {
        /// Preset (`classic`, `bass`, `pop`, `rock`, `jazz`, `electronic`, `classical`, `treble`)
        mode: String,
    },
    /// Update prompt language
    #[command(visible_aliases = ["lang", "voice-lang"])]
    SetPromptLanguage {
        /// Language (`english` or `chinese`)
        value: String,
    },
    /// Update prompt volume (1-15)
    #[command(visible_aliases = ["vol", "voice-vol"])]
    SetPromptVolume {
        #[arg(value_parser = clap::value_parser!(u8).range(1..=15))]
        value: u8,
    },
    /// Enable or disable wear detection
    #[command(visible_aliases = ["wear", "ear-detect"])]
    SetWearDetection {
        /// true/false
        #[arg(action = clap::ArgAction::Set)]
        enabled: bool,
    },
    /// Enable or disable game mode (low latency)
    #[command(visible_aliases = ["game", "game-mode"])]
    SetGameMode {
        /// true/false
        #[arg(action = clap::ArgAction::Set)]
        enabled: bool,
    },
    /// Enable or disable dual connection (multipoint)
    #[command(visible_aliases = ["dual", "dual-connect", "multipoint"])]
    SetDualConnect {
        /// true/false
        #[arg(action = clap::ArgAction::Set)]
        enabled: bool,
    },
    /// Enable or disable spatial audio
    #[command(visible_aliases = ["spatial", "spatial-audio"])]
    SetSpatialAudio {
        /// true/false
        #[arg(action = clap::ArgAction::Set)]
        enabled: bool,
    },
    /// Enable or disable high quality decoding (LDAC)
    #[command(visible_aliases = ["hq", "ldac", "high-quality"])]
    SetHighQuality {
        /// true/false
        #[arg(action = clap::ArgAction::Set)]
        enabled: bool,
    },
    /// Send raw hex bytes to the active device and print raw response
    Raw {
        /// Hex-encoded bytes (e.g. `AABBCC040100...`)
        hex: String,
    },
    /// Perform a factory reset of the active device
    FactoryReset {
        /// Required to unlock destructive reset
        #[arg(long)]
        yes_really_reset_device: bool,
    },
}

impl Command {
    fn requires_active_device(&self) -> bool {
        matches!(
            self,
            Command::QueryInfo
                | Command::QueryFirmware
                | Command::SetAnc { .. }
                | Command::SetEq { .. }
                | Command::SetPromptLanguage { .. }
                | Command::SetPromptVolume { .. }
                | Command::SetWearDetection { .. }
                | Command::SetGameMode { .. }
                | Command::SetDualConnect { .. }
                | Command::SetSpatialAudio { .. }
                | Command::SetHighQuality { .. }
                | Command::Raw { .. }
                | Command::FactoryReset { .. }
        )
    }

    fn execute(&self, service: &mut DeviceService) -> Result<()> {
        match self {
            Command::Scan => {
                service.scan_start()?;
            }
            Command::StopScan => {
                service.scan_stop();
            }
            Command::Status => {}
            Command::Connect {
                device_id,
                protocol,
                channel,
                name,
            } => {
                let is_manual_override =
                    protocol.is_some() || channel.is_some() || name.is_some();
                if is_manual_override {
                    let parsed_protocol = match protocol {
                        Some(p) => ProtocolType::from_str(p)?,
                        None => ProtocolType::Ug1,
                    };
                    service.connect_manual(ManualConnectOptions {
                        mac_address: device_id.clone(),
                        protocol: parsed_protocol,
                        rfcomm_channel: *channel,
                        name: name.clone(),
                    })?;
                } else {
                    match service.connect(device_id) {
                        Ok(_) => {}
                        Err(err) => {
                            // If user typed a raw MAC address directly, connect manually as UG1.
                            if ugreen_core::normalize_mac_address(device_id).is_ok() {
                                service.connect_manual(ManualConnectOptions {
                                    mac_address: device_id.clone(),
                                    protocol: ProtocolType::Ug1,
                                    rfcomm_channel: None,
                                    name: None,
                                })?;
                            } else {
                                return Err(err);
                            }
                        }
                    }
                }
            }
            Command::Disconnect => {
                service.disconnect();
            }
            Command::QueryInfo => {
                service.query_info(None)?;
            }
            Command::QueryFirmware => {
                service.query_firmware()?;
            }
            Command::SetAnc { mode, depth } => {
                let (anc_mode, anc_depth) = parse_anc_input(mode, *depth)?;
                service.set_anc_mode(anc_mode, anc_depth)?;
            }
            Command::SetEq { mode } => {
                let preset = EqPreset::from_str(mode)?;
                service.set_eq_mode(preset)?;
            }
            Command::SetPromptLanguage { value } => {
                let lang = PromptLanguage::from_str(value)?;
                service.set_prompt_language(lang)?;
            }
            Command::SetPromptVolume { value } => {
                service.set_prompt_volume(*value)?;
            }
            Command::SetWearDetection { enabled } => {
                service.set_wear_detection(*enabled)?;
            }
            Command::SetGameMode { enabled } => {
                service.set_game_mode(*enabled)?;
            }
            Command::SetDualConnect { enabled } => {
                service.set_dual_connect(*enabled)?;
            }
            Command::SetSpatialAudio { enabled } => {
                service.set_spatial_audio(*enabled)?;
            }
            Command::SetHighQuality { enabled } => {
                service.set_high_quality(*enabled)?;
            }
            Command::Raw { hex } => {
                let res = service.send_raw_hex(hex)?;
                println!("TX: {}", res.sent_hex);
                println!("RX: {}", res.received_hex);
            }
            Command::FactoryReset {
                yes_really_reset_device,
            } => {
                if !yes_really_reset_device {
                    return Err(anyhow!(
                        "factory-reset is destructive; rerun with `factory-reset --yes-really-reset-device`"
                    ));
                }
                service.factory_reset(true)?;
            }
        }
        Ok(())
    }
}

fn print_summary(service: &DeviceService, command: &Command) {
    match command {
        Command::Scan => {
            println!("Found {} device(s):", service.devices().len());
            for device in service.devices() {
                let active = if service.active_device_id() == Some(device.id.as_str()) {
                    " [active]"
                } else {
                    ""
                };
                println!(
                    "  {} ({}, {}, ch {}){}",
                    device.device_name,
                    device.id,
                    device.protocol_type.name(),
                    device.rfcomm_channel,
                    active
                );
            }
        }
        Command::StopScan => println!("Scan stopped."),
        Command::Disconnect => println!("Disconnected."),
        Command::Raw { .. } => {}
        _ => print_active_device_summary(service),
    }
}

fn print_active_device_summary(service: &DeviceService) {
    if let Some(device) = service.active_device() {
        let snap = device.snapshot(true);
        println!(
            "Active device: {} ({}, {}, ch {})",
            snap.device_name, snap.mac_address, snap.protocol_name, snap.rfcomm_channel
        );
        println!(
            "  ANC: {} ({}) | EQ: {} | Prompt: {} @ {}",
            snap.anc_mode,
            snap.anc_depth_label,
            snap.eq_mode,
            snap.prompt_language,
            snap.prompt_volume
        );
        if snap.is_over_ear_headphones {
            let bat = snap
                .battery_primary
                .map(|v| format!("{v}%"))
                .unwrap_or_else(|| "-".to_string());
            println!("  Battery: {bat} | FW: {}", snap.firmware_version);
        } else {
            let fmt = |v: Option<u8>| v.map(|n| format!("{n}%")).unwrap_or_else(|| "-".to_string());
            println!(
                "  Battery L/R/Box: {}/{}/{} | FW: {}",
                fmt(snap.battery_left),
                fmt(snap.battery_right),
                fmt(snap.battery_box),
                snap.firmware_version
            );
        }
        println!(
            "  Flags: game={} dual={} spatial={} HQ={} wear={}",
            snap.game_mode,
            snap.dual_link,
            snap.spatial_audio,
            snap.high_quality,
            snap.wear_detection
        );
    } else {
        println!("No active device.");
    }
}
