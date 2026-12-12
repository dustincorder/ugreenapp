# UGREEN Audio

Control your UGREEN Bluetooth headphones and earbuds right from your **Windows** or **Linux** desktop — no phone required.

**UGREEN Audio** is a lightweight, free desktop app that lets you:

- **Check battery levels** at a glance (single headphone battery for over-ear headsets, or Left / Right / Charging Case for earbuds).
- **Switch Noise Cancellation & Transparency** modes, including Adaptive, Light, Medium, and Deep ANC levels.
- **Change Equalizer presets** across all 8 built-in hardware sound profiles (Classic, Bass, Pop, Rock, Jazz, Electronic, Classical, Treble).
- **Adjust Voice Prompts** (English or Chinese language, and prompt volume from 1 to 15).
- **Toggle audio features** like **LDAC (High-Quality Audio)**, **Game Mode** (low latency), **Dual Connection** (multipoint), **Spatial Audio**, and **Wear Detection** — with clear protection when LDAC conflicts with Dual Connection or Game Mode.
- **Stay in sync automatically** when you press the physical listening-mode button on your headphones.

---

## Download & Install

Grab the latest ready-to-run installer from the **[Releases page](https://github.com/Kreo141/ugreenapp/releases/latest)**:

### Windows (10 / 11)

1. Open the **[Latest Release](https://github.com/Kreo141/ugreenapp/releases/latest)** and download the **`.exe`** installer (recommended — or `.msi`).
2. Double-click the downloaded installer and follow the setup steps.
3. Launch **UGREEN Audio** from the Start Menu.

> **Note about Windows SmartScreen:** Because this is a free, community-built open-source app without a paid code-signing certificate, Windows may show a *"Windows protected your PC"* pop-up on first launch. Click **More info → Run anyway** to continue safely.

### Linux (Ubuntu, Debian, Linux Mint, Fedora, Arch, etc.)

Choose whichever format fits your system from the **[Latest Release](https://github.com/Kreo141/ugreenapp/releases/latest)**:

- **Option A — `.deb` package (Ubuntu / Debian / Linux Mint):**
  Double-click the downloaded `.deb` file to install it with your Software Manager, or run:
  ```bash
  sudo apt install ./UGREEN\ Audio_*.deb
  ```
- **Option B — `.AppImage` (works on most Linux distributions, no installation needed):**
  1. Right-click the downloaded `.AppImage` file → **Properties** → **Permissions** → check **Allow executing file as program** (or run `chmod +x UGREEN\ Audio_*.AppImage` in a terminal).
  2. Double-click the `.AppImage` to open the app.

---

## Getting Started

1. **Pair your headphones first** in your computer's normal **Bluetooth Settings** (make sure they are paired via standard Bluetooth audio, not Bluetooth Low Energy only).
2. **Open UGREEN Audio.** The app scans automatically for your paired UGREEN headphones.
3. **Click your headset** in the left sidebar to load its live battery, firmware, and audio controls.
   - Don't see your model? Click **Connect by MAC…** in the sidebar to connect directly using your headset's Bluetooth MAC address.
   - Want to explore the app without headphones connected? Turn on **Demo Mode** at the bottom of the sidebar.

---

## Supported Headphones

| Model / Protocol Family | Support Status | What Works |
| --- | --- | --- |
| **UGREEN HiTune Max5c** *(UG1)* | **Tested & Full Control** | Battery, ANC & depth, all 8 EQ presets, Voice Prompts, LDAC, Dual Connection, Game Mode, Spatial Audio, live physical button sync, Factory Reset |
| **Other UG1 models** *(HiTune Max5, T6, T6s, X6, T3, Studio Pro, generic UGREEN)* | **Full Control** | Same full control set as above (community testing welcome) |
| **UG2 models** *(e.g. HiTune H6 Pro)* | **Partial Control** | Battery, firmware, ANC & depth, all 8 EQ presets, Voice Prompts, Factory Reset (advanced toggles disabled until UG2 commands are finalized) |
| **UG3 models** *(e.g. HiTune Max6)* | **Coming Soon** | Recognized in device list; controls are safely disabled until UG3 protocol support is added |

---

<details>
<summary><strong>For Developers (Architecture, CLI, Building from Source &amp; Hardware Notes)</strong></summary>

### Workspace Structure

- `core/` — Reusable `ugreen_core` Rust library crate + standalone CLI/REPL binary (`ugreen_core`)
  - `src/protocol.rs` — UG1/UG2/UG3 codecs, CRC16, RCSP framing, streaming hardware push parser (`0x85 0x86 0x87`), canonical ANC/EQ/Prompt enums
  - `src/device.rs` — Device state, snapshots, capabilities, response & unsolicited push reducers
  - `src/catalog.rs` — Flexible UGREEN model matching, manual MAC/protocol/channel overrides, explicit Demo fixtures
  - `src/service.rs` — Stateful `DeviceService` with lock-free cancellable discovery and structured protocol log ring buffer
  - `src/transport/` — Cross-platform `BluetoothBackend` / `RfcommStream` traits, persistent single-owner `PersistentSession` (`session.rs`), Linux BlueZ RFCOMM (`linux.rs`), Windows Win32 Winsock2 `AF_BTH` (`windows.rs`), and binary-frame Demo/test simulator (`mock.rs`)
- `desktop/` — Tauri v2 desktop application (`src-tauri/` typed async Rust IPC bridge + lightweight Vite/TypeScript frontend styled with Apple HIG / Liquid Glass tokens)

### CLI & Core Tests (Linux & Windows)

```bash
cargo test --workspace
cargo build --release -p ugreen_core
```

Standalone CLI examples:

```bash
./target/release/ugreen_core scan
./target/release/ugreen_core connect max5c
./target/release/ugreen_core connect AA:BB:CC:DD:EE:FF --protocol ug1 --channel 1
./target/release/ugreen_core info --json
./target/release/ugreen_core anc off | transparency | adaptive | light | medium | deep
./target/release/ugreen_core anc adaptive --depth 3
./target/release/ugreen_core eq classic | bass | pop | rock | jazz | electronic | classical | treble
./target/release/ugreen_core lang english | chinese
./target/release/ugreen_core vol 8
./target/release/ugreen_core factory-reset --yes-really-reset-device

# Simulated Demo Mode (no Bluetooth hardware needed)
./target/release/ugreen_core --demo scan
```

### Building the Desktop App from Source

#### Linux Prerequisites (Ubuntu / Debian / Linux Mint)

```bash
sudo apt update && sudo apt install -y \
  libwebkit2gtk-4.1-dev build-essential curl wget file \
  libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev patchelf
```

#### Development & Packaging

```bash
cd desktop
npm install
npm run build           # Typecheck + production frontend bundle
npm run tauri -- dev    # Launch desktop app in dev mode
npm run tauri -- build  # Build native installers (.deb/.AppImage on Linux, .msi/.exe on Windows)
```

### Windows Hardware Verification Notes

The native Windows backend (`core/src/transport/windows.rs`) uses Win32 Winsock2 (`AF_BTH` / `BTHPROTO_RFCOMM`) and `BluetoothFindFirstDevice` / `BluetoothFindNextDevice` via `windows-sys`. When debugging on Windows 10/11 hardware:

1. **Bluetooth Classic pairing:** Headsets must be paired over Bluetooth Classic (BR/EDR), not BLE-only.
2. **RFCOMM channel:** Defaults to channel `1` with lazy SDP lookup on connect fallback; override manually via **Connect by MAC…** if a model uses a custom vendor UUID/channel.
3. **Port contention:** Close other audio/COM utilities that might hold the virtual Bluetooth serial port exclusively.

### Protocol & Architecture Docs

- [docs/earbuds-desktop-bridge.md](docs/earbuds-desktop-bridge.md)
- [docs/desktop-app-shape.md](docs/desktop-app-shape.md)
- [docs/protocol-layer.md](docs/protocol-layer.md)

</details>
