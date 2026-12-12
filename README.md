# ugreenapp

Cross-platform **Linux + Windows** desktop GUI (Tauri v2 + Rust) and CLI for UGREEN Bluetooth audio devices.

## Protocol Support Matrix

| Protocol | Example Models | Support Level | Capabilities |
| --- | --- | --- | --- |
| **UG1** | UGREEN HiTune Max5c (verified), Max5, T6, X6, T3, generic UGREEN fallback | **Full** | Device info, firmware, ANC mode & depth, 8 EQ presets, voice prompt language & volume (1–15), Game Mode, Dual Connection, Spatial Audio, High-Quality Audio (LDAC with mutual-exclusion handling), Wear Detection, Factory Reset |
| **UG2** | UGREEN HiTune H6 Pro | **Partial** | Device info, firmware, ANC mode & depth, 8 EQ presets, voice prompt language & volume, Factory Reset (automatic Direct → RCSP framing fallback) |
| **UG3** | UGREEN HiTune Max6 | **Not yet supported** | Discovered metadata & protocol log inspection; controls clearly gated off |

## Workspace Structure

- `core/` — Reusable `ugreen_core` Rust library crate + `ugreen_core` CLI/REPL binary
  - `src/protocol.rs` — UG1/UG2/UG3 codecs, CRC16, RCSP framing, canonical ANC/EQ/Prompt types
  - `src/device.rs` — Device state, snapshots, capabilities, response reducer
  - `src/catalog.rs` — Flexible UGREEN model matching, manual MAC/protocol/channel overrides, explicit Demo fixtures
  - `src/service.rs` — Stateful `DeviceService` with event hooks and structured protocol log ring buffer
  - `src/transport/` — Cross-platform `BluetoothBackend` / `RfcommStream` traits (`linux.rs` BlueZ RFCOMM + `bluetoothctl`/`sdptool`, `windows.rs` Win32 Winsock2 `AF_BTH` + `BluetoothFindFirstDevice`/`BluetoothFindNextDevice`, `mock.rs` Demo & test backend)
- `desktop/` — Tauri v2 desktop application (`src-tauri/` typed Rust IPC bridge + lightweight Vite/TypeScript frontend styled with Apple HIG & Liquid Glass principles)

## Build & Run

### 1. CLI & Core Tests (Linux & Windows)

```bash
cargo test -p ugreen_core
cargo build --release -p ugreen_core
```

Binary:
- Linux: `./target/release/ugreen_core`
- Windows: `.\target\release\ugreen_core.exe`

Useful CLI commands:
```bash
# Real Bluetooth discovery (never falls back to fake devices)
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

# Explicit simulated Demo Mode (no Bluetooth hardware needed)
./target/release/ugreen_core --demo scan
./target/release/ugreen_core --demo connect max5c
```

### 2. Desktop GUI (Tauri v2)

#### Linux prerequisites (Ubuntu / Debian / Linux Mint)
```bash
sudo apt update && sudo apt install -y \
  libwebkit2gtk-4.1-dev build-essential curl wget file \
  libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev patchelf
```

#### Development & Packaging
```bash
cd desktop
npm install
npm run build         # Typecheck + build frontend bundle
npm run tauri -- dev  # Run desktop app in development mode
npm run tauri -- build # Build native installers (.deb/.AppImage on Linux, .msi/.exe on Windows)
```

## Windows Hardware Verification Notes

The native Windows backend (`core/src/transport/windows.rs`) compiles via Win32 Winsock2 (`AF_BTH` / `BTHPROTO_RFCOMM`) and `BluetoothFindFirstDevice` / `BluetoothFindNextDevice` (`windows-sys`). When testing on real Windows 10/11 hardware, verify:

1. **Bluetooth Classic pairing:** Headsets must be paired over Bluetooth Classic (BR/EDR), not BLE-only.
2. **RFCOMM channel vs. SPP UUID:** Use SDP auto-resolution or override the RFCOMM channel (default `1`) via **Connect by MAC…** if a model exposes a vendor-specific UUID.
3. **Exclusive COM / vendor lock:** Ensure no other audio utility holds the virtual Bluetooth serial port open concurrently.
4. **Driver quirks & A2DP latency:** Verify `select()` / `SO_RCVTIMEO` behavior under Intel/Realtek/Broadcom Bluetooth drivers while A2DP audio is actively streaming.

## Docs

- `docs/earbuds-desktop-bridge.md`
- `docs/desktop-app-shape.md`
- `docs/protocol-layer.md`
