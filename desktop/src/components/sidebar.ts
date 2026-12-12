import type { UiState } from "../state/store";
import { escapeHtml, icons } from "./icons";

export function renderSidebar(state: UiState): string {
  const snap = state.snapshot;
  const devices = snap?.discovered_devices ?? [];
  const activeId = snap?.active_device?.id ?? null;
  const demoMode = snap?.demo_mode ?? false;
  const adapter = snap?.adapter;
  const busy = state.busyAction !== null;
  const scanning = state.scanningInFlight || (snap?.scanning ?? false);

  const deviceItems =
    devices.length === 0
      ? `<p class="row-caption" style="padding: 8px 10px;">
           No UGREEN devices discovered. Pair your headset via Bluetooth Classic or connect manually by MAC.
         </p>`
      : devices
          .map((device) => {
            const isCurrent = device.id === activeId;
            const icon = device.is_over_ear_headphones ? icons.headphones : icons.earbuds;
            const statusText =
              device.origin === "demo"
                ? "Demo"
                : device.connected_in_os
                  ? "Connected"
                  : device.origin === "manual"
                    ? "Manual"
                    : "Paired";
            return `
              <button
                type="button"
                class="device-item"
                data-action="select-device"
                data-device-id="${escapeHtml(device.id)}"
                aria-current="${isCurrent ? "true" : "false"}"
                ${busy ? "disabled" : ""}
              >
                <span class="device-item-icon">${icon}</span>
                <span class="device-item-meta">
                  <span class="device-item-name">${escapeHtml(device.device_name)}</span>
                  <span class="device-item-sub tabular">
                    <span>${escapeHtml(device.protocol_name)}</span>
                    <span>·</span>
                    <span>${escapeHtml(statusText)}</span>
                  </span>
                </span>
              </button>
            `;
          })
          .join("");

  const dotClass = demoMode
    ? "is-demo"
    : adapter?.available && adapter.powered
      ? "is-ready"
      : "";
  const adapterLabel = demoMode
    ? "Demo Simulator"
    : adapter?.available
      ? adapter.powered
        ? adapter.backend_name
        : "Bluetooth Off"
      : "Bluetooth Unavailable";

  return `
    <aside class="sidebar glass ${state.sidebarOpenNarrow ? "is-open" : ""}" aria-label="Devices">
      <div class="sidebar-head">
        <div class="app-brand">
          ${icons.headphones}
          <span>UGREEN Audio</span>
        </div>
        ${
          scanning
            ? `
          <button
            type="button"
            class="btn btn--destructive-tinted btn--icon"
            data-action="stop-scan"
            aria-label="Stop scanning for Bluetooth devices"
            title="Stop Scan (Ctrl+Shift+X)"
          >
            ${icons.stop}
          </button>
        `
            : `
          <button
            type="button"
            class="btn btn--secondary btn--icon"
            data-action="scan"
            aria-label="Scan for Bluetooth devices"
            title="Scan for Devices (Ctrl+Shift+S)"
            ${busy ? "disabled" : ""}
          >
            ${icons.refresh}
          </button>
        `
        }
      </div>

      <div>
        <div style="display: flex; align-items: center; justify-content: space-between; margin-bottom: var(--space-2);">
          <h2 class="sidebar-section-label" style="margin: 0;">Devices</h2>
          ${
            scanning
              ? `<button type="button" class="btn btn--plain" style="min-height: 24px; font-size: var(--text-caption-1);" data-action="stop-scan">Stop Scan</button>`
              : ""
          }
        </div>
        <div class="device-list" role="list">
          ${deviceItems}
        </div>
      </div>

      <div class="sidebar-footer">
        <button
          type="button"
          class="btn btn--tinted btn--block"
          data-action="open-manual"
          ${busy ? "disabled" : ""}
        >
          ${icons.plus}
          <span>Connect by MAC…</span>
        </button>

        <div class="list-row" style="padding: 6px 8px; min-height: 36px;">
          <span class="row-caption" style="color: var(--label); font-weight: 500;">Demo Mode</span>
          <button
            type="button"
            role="switch"
            class="switch"
            aria-label="Toggle Demo Mode"
            aria-checked="${demoMode ? "true" : "false"}"
            data-action="toggle-demo"
            ${busy ? "disabled" : ""}
          ></button>
        </div>

        <div class="adapter-pill" title="${escapeHtml(adapter?.detail ?? adapterLabel)}">
          <span style="display: inline-flex; align-items: center; gap: 7px; min-width: 0;">
            <span class="adapter-status-dot ${dotClass}" aria-hidden="true"></span>
            <span style="overflow: hidden; text-overflow: ellipsis; white-space: nowrap;">
              ${escapeHtml(adapterLabel)}
            </span>
          </span>
        </div>
      </div>
    </aside>
  `;
}
