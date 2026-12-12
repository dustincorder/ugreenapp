import { EQ_PRESETS, type DeviceSnapshot } from "../api/types";
import type { UiState } from "../state/store";
import { escapeHtml, icons } from "./icons";

function renderBatteryPill(label: string, level: number): string {
  const clamped = Math.max(0, Math.min(100, level));
  return `
    <div class="battery-pill" aria-label="${escapeHtml(label)} battery ${clamped} percent">
      <span class="battery-label">${escapeHtml(label)}</span>
      <span class="battery-value tabular">${clamped}%</span>
      <span class="battery-track" aria-hidden="true">
        <span class="battery-fill ${clamped <= 20 ? "is-low" : ""}" style="width: ${clamped}%"></span>
      </span>
    </div>
  `;
}

function renderDeviceHeader(device: DeviceSnapshot): string {
  const graphic = device.is_over_ear_headphones ? icons.headphones : icons.earbuds;

  const supportBadge =
    device.capabilities.support_level === "full"
      ? `<span class="badge badge--ok">${escapeHtml(device.protocol_name)} · Full Control</span>`
      : device.capabilities.support_level === "partial"
        ? `<span class="badge badge--warn">${escapeHtml(device.protocol_name)} · Partial Control</span>`
        : `<span class="badge badge--neutral">${escapeHtml(device.protocol_name)} · Not Yet Supported</span>`;

  const originBadge =
    device.origin === "demo"
      ? `<span class="badge badge--accent">Demo</span>`
      : device.match_kind === "generic_ugreen"
        ? `<span class="badge badge--neutral">Generic Match</span>`
        : device.origin === "manual"
          ? `<span class="badge badge--neutral">Manual</span>`
          : "";

  const batteryPills: string[] = [];
  if (device.is_over_ear_headphones) {
    if (device.battery_primary !== null) {
      batteryPills.push(renderBatteryPill("Battery", device.battery_primary));
    }
  } else {
    if (device.battery_left !== null) {
      batteryPills.push(renderBatteryPill("Left", device.battery_left));
    }
    if (device.battery_right !== null) {
      batteryPills.push(renderBatteryPill("Right", device.battery_right));
    }
    if (device.battery_box !== null) {
      batteryPills.push(renderBatteryPill("Case", device.battery_box));
    }
  }

  const batteryHtml =
    batteryPills.length > 0
      ? `<div class="battery-strip">${batteryPills.join("")}</div>`
      : `<div class="battery-strip"><span class="row-caption">Battery not synced</span></div>`;

  return `
    <section class="hero-card" aria-label="Active Device Summary">
      <div class="hero-identity">
        <div class="hero-graphic">${graphic}</div>
        <div>
          <div class="hero-title-row">
            <h1 class="hero-title">${escapeHtml(device.device_name)}</h1>
            ${supportBadge}
            ${originBadge}
          </div>
          <p class="hero-meta tabular">
            <span>MAC ${escapeHtml(device.mac_address)}</span>
            <span>RFCOMM ch ${device.rfcomm_channel}</span>
            <span>Firmware ${escapeHtml(device.firmware_version)}</span>
            ${device.box_mac ? `<span>Case ${escapeHtml(device.box_mac)}</span>` : ""}
          </p>
        </div>
      </div>
      ${batteryHtml}
    </section>
  `;
}

function renderAncSection(device: DeviceSnapshot, busy: boolean): string {
  const canAnc = device.capabilities.can_set_anc;
  const canDepth = device.capabilities.can_set_anc_depth;
  const isAncOn = device.anc_mode === "adaptive";
  const depthLabel = device.anc_depth_label || "adaptive";

  return `
    <section class="section-group" aria-labelledby="heading-anc">
      <h2 id="heading-anc" class="section-heading">Noise Control</h2>
      <div class="grouped-list">
        <div class="list-row list-row--stack">
          <div class="row-copy">
            <p class="row-title">Listening Mode</p>
            <p class="row-caption">Switch between Off, Transparency, and Active Noise Cancellation.</p>
          </div>
          <div class="segmented segmented--full" role="group" aria-label="Listening Mode">
            <button
              type="button"
              data-action="set-anc"
              data-mode="off"
              aria-pressed="${device.anc_mode === "off" ? "true" : "false"}"
              ${busy || !canAnc ? "disabled" : ""}
            >Off</button>
            <button
              type="button"
              data-action="set-anc"
              data-mode="transparent"
              aria-pressed="${device.anc_mode === "transparent" ? "true" : "false"}"
              ${busy || !canAnc ? "disabled" : ""}
            >Transparency</button>
            <button
              type="button"
              data-action="set-anc"
              data-mode="adaptive"
              aria-pressed="${isAncOn ? "true" : "false"}"
              ${busy || !canAnc ? "disabled" : ""}
            >Noise Cancellation</button>
          </div>
        </div>

        ${
          isAncOn
            ? `
          <div class="list-row list-row--stack">
            <div class="row-copy">
              <p class="row-title">Noise Cancellation Depth</p>
              <p class="row-caption">Choose adaptive auto-tuning or a fixed cancellation level.</p>
            </div>
            <div class="segmented segmented--full" role="group" aria-label="Noise Cancellation Depth">
              <button
                type="button"
                data-action="set-anc"
                data-mode="adaptive"
                aria-pressed="${depthLabel === "adaptive" ? "true" : "false"}"
                ${busy || !canDepth ? "disabled" : ""}
              >Adaptive</button>
              <button
                type="button"
                data-action="set-anc"
                data-mode="adaptive"
                data-depth="light"
                aria-pressed="${depthLabel === "light" ? "true" : "false"}"
                ${busy || !canDepth ? "disabled" : ""}
              >Light</button>
              <button
                type="button"
                data-action="set-anc"
                data-mode="adaptive"
                data-depth="medium"
                aria-pressed="${depthLabel === "medium" ? "true" : "false"}"
                ${busy || !canDepth ? "disabled" : ""}
              >Medium</button>
              <button
                type="button"
                data-action="set-anc"
                data-mode="adaptive"
                data-depth="deep"
                aria-pressed="${depthLabel === "deep" ? "true" : "false"}"
                ${busy || !canDepth ? "disabled" : ""}
              >Deep</button>
            </div>
          </div>
        `
            : ""
        }
      </div>
    </section>
  `;
}

function renderEqSection(device: DeviceSnapshot, busy: boolean): string {
  const canEq = device.capabilities.can_set_eq;
  const buttons = EQ_PRESETS.map((preset) => {
    const selected = device.eq_mode.toLowerCase() === preset.id;
    return `
      <button
        type="button"
        role="radio"
        class="eq-option"
        data-action="set-eq"
        data-eq="${preset.id}"
        aria-checked="${selected ? "true" : "false"}"
        ${busy || !canEq ? "disabled" : ""}
      >${preset.label}</button>
    `;
  }).join("");

  return `
    <section class="section-group" aria-labelledby="heading-eq">
      <h2 id="heading-eq" class="section-heading">Equalizer</h2>
      <div class="grouped-list">
        <div class="list-row list-row--stack">
          <div class="row-copy">
            <p class="row-title">Sound Preset</p>
            <p class="row-caption">Select one of the eight built-in hardware equalizer profiles.</p>
          </div>
          <div class="eq-grid" role="radiogroup" aria-label="Equalizer Preset">
            ${buttons}
          </div>
        </div>
      </div>
    </section>
  `;
}

function renderAudioToggles(device: DeviceSnapshot, busy: boolean): string {
  const caps = device.capabilities;
  const rows: Array<{
    feature: "high_quality" | "dual_link" | "game_mode" | "spatial_audio" | "wear_detection";
    title: string;
    caption: string;
    checked: boolean;
    supported: boolean;
  }> = [
    {
      feature: "high_quality",
      title: "High-Quality Audio (LDAC)",
      caption: caps.can_set_high_quality
        ? device.high_quality
          ? "Active. Dual Connection and Game Mode stay off while LDAC is enabled."
          : "Higher bitrate codec. Enabling LDAC automatically turns off Dual Connection and Game Mode."
        : "Not yet implemented for UG2 devices.",
      checked: device.high_quality,
      supported: caps.can_set_high_quality,
    },
    {
      feature: "dual_link",
      title: "Dual Connection",
      caption: caps.can_set_dual_link
        ? device.high_quality
          ? "Stay connected to two devices at once. Turning this on disables LDAC."
          : "Stay connected to two Bluetooth sources simultaneously."
        : "Not yet implemented for UG2 devices.",
      checked: device.dual_link,
      supported: caps.can_set_dual_link,
    },
    {
      feature: "game_mode",
      title: "Game Mode",
      caption: caps.can_set_game_mode
        ? device.high_quality
          ? "Lower wireless audio latency. Turning this on disables LDAC."
          : "Reduce wireless latency for games and video."
        : "Not yet implemented for UG2 devices.",
      checked: device.game_mode,
      supported: caps.can_set_game_mode,
    },
    {
      feature: "spatial_audio",
      title: "Spatial Audio",
      caption: caps.can_set_spatial_audio
        ? "Wider immersive soundstage processing on supported headsets."
        : "Not yet implemented for UG2 devices.",
      checked: device.spatial_audio,
      supported: caps.can_set_spatial_audio,
    },
    {
      feature: "wear_detection",
      title: "Wear Detection",
      caption: caps.can_set_wear_detection
        ? "Automatically pause playback when headphones are removed."
        : "Not yet implemented for UG2 devices.",
      checked: device.wear_detection,
      supported: caps.can_set_wear_detection,
    },
  ];

  const rowsHtml = rows
    .map(
      (row) => `
      <div class="list-row ${row.supported ? "" : "is-disabled-row"}">
        <div class="row-copy">
          <p class="row-title">${escapeHtml(row.title)}</p>
          <p class="row-caption">${escapeHtml(row.caption)}</p>
        </div>
        <button
          type="button"
          role="switch"
          class="switch"
          aria-label="${escapeHtml(row.title)}"
          aria-checked="${row.checked ? "true" : "false"}"
          data-action="set-toggle"
          data-feature="${row.feature}"
          data-next="${row.checked ? "false" : "true"}"
          ${busy || !row.supported ? "disabled" : ""}
        ></button>
      </div>
    `
    )
    .join("");

  return `
    <section class="section-group" aria-labelledby="heading-audio">
      <h2 id="heading-audio" class="section-heading">Audio Features</h2>
      <div class="grouped-list">${rowsHtml}</div>
    </section>
  `;
}

function renderPromptsSection(device: DeviceSnapshot, busy: boolean): string {
  const canLang = device.capabilities.can_set_prompt_language;
  const canVol = device.capabilities.can_set_prompt_volume;
  const currentLang = device.prompt_language.toLowerCase();

  return `
    <section class="section-group" aria-labelledby="heading-prompts">
      <h2 id="heading-prompts" class="section-heading">Voice Prompts</h2>
      <div class="grouped-list">
        <div class="list-row">
          <div class="row-copy">
            <p class="row-title">Prompt Language</p>
            <p class="row-caption">Language used for headset status announcements.</p>
          </div>
          <div class="segmented" role="group" aria-label="Prompt Language">
            <button
              type="button"
              data-action="set-lang"
              data-lang="english"
              aria-pressed="${currentLang === "english" ? "true" : "false"}"
              ${busy || !canLang ? "disabled" : ""}
            >English</button>
            <button
              type="button"
              data-action="set-lang"
              data-lang="chinese"
              aria-pressed="${currentLang === "chinese" ? "true" : "false"}"
              ${busy || !canLang ? "disabled" : ""}
            >Chinese</button>
          </div>
        </div>

        <div class="list-row">
          <div class="row-copy">
            <p class="row-title">Prompt Volume</p>
            <p class="row-caption">Announcement loudness from 1 (quietest) to 15 (loudest).</p>
          </div>
          <div class="slider-wrap">
            <input
              type="range"
              class="slider"
              min="1"
              max="15"
              step="1"
              value="${device.prompt_volume}"
              aria-label="Prompt Volume"
              data-action="set-prompt-volume"
              ${busy || !canVol ? "disabled" : ""}
            />
            <span class="slider-value tabular" data-role="volume-readout">${device.prompt_volume} / 15</span>
          </div>
        </div>
      </div>
    </section>
  `;
}

function renderMaintenanceSection(device: DeviceSnapshot, busy: boolean): string {
  return `
    <section class="section-group" aria-labelledby="heading-maintenance">
      <h2 id="heading-maintenance" class="section-heading">Device Maintenance</h2>
      <div class="grouped-list">
        <div class="list-row">
          <div class="row-copy">
            <p class="row-title">Firmware &amp; Hardware Info</p>
            <p class="row-caption tabular">
              Version ${escapeHtml(device.firmware_version)} · Serial ${escapeHtml(device.product_serial_no)}
            </p>
          </div>
          <button
            type="button"
            class="btn btn--secondary"
            data-action="refresh-device"
            ${busy || !device.capabilities.can_query_info ? "disabled" : ""}
          >Refresh Status</button>
        </div>

        <div class="list-row">
          <div class="row-copy">
            <p class="row-title">Factory Reset</p>
            <p class="row-caption">Erase saved audio preferences and pairing state on this device.</p>
          </div>
          <button
            type="button"
            class="btn btn--destructive-tinted"
            data-action="open-factory-reset"
            ${busy || !device.capabilities.can_factory_reset ? "disabled" : ""}
          >Reset Device…</button>
        </div>
      </div>
    </section>
  `;
}

function renderUnsupportedCard(device: DeviceSnapshot): string {
  return `
    <section class="empty-state" aria-label="Protocol Not Yet Supported">
      ${icons.bluetooth}
      <h2>UG3 Protocol Not Yet Supported</h2>
      <p>
        <strong>${escapeHtml(device.device_name)}</strong> uses the UG3 protocol family, whose binary
        packet format is not yet implemented in <code>ugreen_core</code>. Device controls are disabled
        to avoid sending invalid commands.
      </p>
      <div class="empty-actions">
        <button type="button" class="btn btn--tinted" data-action="toggle-logs">
          Open Protocol Log
        </button>
        <button type="button" class="btn btn--secondary" data-action="disconnect">
          Disconnect
        </button>
      </div>
    </section>
  `;
}

export function renderMainContent(state: UiState): string {
  const snap = state.snapshot;
  const active = snap?.active_device ?? null;
  const busy = state.busyAction !== null;
  const scanning = state.scanningInFlight || (snap?.scanning ?? false);

  const errorBanner = state.error
    ? `
      <div class="banner banner--error" role="alert">
        <div>
          <strong>Action Failed</strong>
          <div>${escapeHtml(state.error.message)}</div>
        </div>
        <button
          type="button"
          class="btn btn--plain"
          data-action="dismiss-error"
          aria-label="Dismiss error"
        >${icons.close}</button>
      </div>
    `
    : "";

  const statusToast = state.statusBanner
    ? `<div class="banner banner--info" role="status" aria-live="polite">${escapeHtml(state.statusBanner)}</div>`
    : "";

  if (!active) {
    const adapterHint =
      snap && !snap.adapter.available && !snap.demo_mode
        ? `<div class="banner banner--warn" role="status">${escapeHtml(snap.adapter.detail ?? "Bluetooth adapter unavailable.")}</div>`
        : "";

    return `
      <div class="content-inner">
        ${errorBanner}
        ${statusToast}
        ${adapterHint}
        <section class="empty-state">
          ${icons.headphones}
          <h2>Connect a UGREEN Audio Device</h2>
          <p>
            Select a paired Bluetooth Classic headset from the sidebar, scan for nearby paired devices,
            or try Demo Mode to explore UG1, UG2, and UG3 capabilities without hardware.
          </p>
          <div class="empty-actions">
            ${
              scanning
                ? `<button type="button" class="btn btn--destructive-tinted" data-action="stop-scan">Stop Scan</button>`
                : `<button type="button" class="btn btn--prominent" data-action="scan" ${busy ? "disabled" : ""}>Scan for Devices</button>`
            }
            <button type="button" class="btn btn--tinted" data-action="open-manual" ${busy ? "disabled" : ""}>
              Connect by MAC…
            </button>
            ${
              !snap?.demo_mode
                ? `<button type="button" class="btn btn--secondary" data-action="enable-demo" ${busy ? "disabled" : ""}>Try Demo Mode</button>`
                : ""
            }
          </div>
        </section>
      </div>
    `;
  }

  const partialNotice =
    active.capabilities.support_level === "partial"
      ? `
        <div class="banner banner--warn" role="status">
          <span>
            <strong>Partial UG2 Support:</strong> Noise control, Equalizer, Voice Prompts, Device Info, and Factory Reset are supported. Advanced toggles are disabled until UG2 opcodes are finalized.
          </span>
        </div>
      `
      : "";

  if (active.capabilities.support_level === "unsupported") {
    return `
      <div class="content-inner">
        ${errorBanner}
        ${statusToast}
        ${renderDeviceHeader(active)}
        ${renderUnsupportedCard(active)}
      </div>
    `;
  }

  return `
    <div class="content-inner">
      ${errorBanner}
      ${statusToast}
      ${renderDeviceHeader(active)}
      ${partialNotice}
      ${renderAncSection(active, busy)}
      ${renderEqSection(active, busy)}
      ${renderAudioToggles(active, busy)}
      ${renderPromptsSection(active, busy)}
      ${renderMaintenanceSection(active, busy)}
    </div>
  `;
}
