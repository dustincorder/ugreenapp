import "./styles/tokens.css";
import "./styles/base.css";
import "./styles/components.css";

import type { AncDepth, AncMode, EqPreset, PromptLanguage } from "./api/types";
import { renderDebugLogDrawer } from "./components/debugLogDrawer";
import { renderMainContent } from "./components/deviceView";
import { escapeHtml, icons } from "./components/icons";
import { renderModals } from "./components/modals";
import { renderSidebar } from "./components/sidebar";
import { store, type UiState } from "./state/store";

const root = document.getElementById("app")!;

function renderToolbar(state: UiState): string {
  const active = state.snapshot?.active_device ?? null;
  const busy = state.busyAction !== null;
  const scanning = state.scanningInFlight || (state.snapshot?.scanning ?? false);
  const title = active ? active.device_name : "Devices";

  const statusIndicator = scanning
    ? `
      <span class="busy-indicator" role="status" aria-live="polite">
        <span class="spinner" aria-hidden="true"></span>
        <span>Scanning…</span>
      </span>
      <button
        type="button"
        class="btn btn--destructive-tinted"
        style="min-height: 26px; padding: 0 10px;"
        data-action="stop-scan"
      >Stop</button>
    `
    : state.busyAction
      ? `<span class="busy-indicator" role="status" aria-live="polite"><span class="spinner" aria-hidden="true"></span>${escapeHtml(state.busyAction)}</span>`
      : "";

  return `
    <header class="toolbar glass">
      <div class="toolbar-left">
        <button
          type="button"
          class="btn btn--secondary btn--icon mobile-menu-btn"
          data-action="toggle-sidebar"
          aria-label="Toggle device sidebar"
        >${icons.sidebar}</button>
        <span class="toolbar-title">${escapeHtml(title)}</span>
        ${statusIndicator}
      </div>

      <div class="toolbar-right">
        ${
          active
            ? `
          <button
            type="button"
            class="btn btn--secondary"
            data-action="refresh-device"
            ${busy || !active.capabilities.can_query_info ? "disabled" : ""}
            title="Refresh Device Info (Ctrl+R)"
          >
            ${icons.refresh}
            <span>Refresh</span>
          </button>
          <button
            type="button"
            class="btn btn--plain"
            data-action="disconnect"
            ${busy ? "disabled" : ""}
          >Disconnect</button>
        `
            : ""
        }
        <button
          type="button"
          class="btn ${state.logDrawerOpen ? "btn--tinted" : "btn--secondary"}"
          data-action="toggle-logs"
          aria-expanded="${state.logDrawerOpen ? "true" : "false"}"
          title="Toggle Protocol Log (Ctrl+Shift+L)"
        >
          ${icons.terminal}
          <span>Log</span>
        </button>
      </div>
    </header>
  `;
}

function render(state: UiState) {
  // Preserve scroll position inside content area across state updates.
  const prevScroll = root.querySelector<HTMLElement>(".content-scroll")?.scrollTop ?? 0;

  root.innerHTML = `
    ${renderSidebar(state)}
    <div class="main-column">
      ${renderToolbar(state)}
      <main class="content-scroll">
        ${renderMainContent(state)}
      </main>
      ${renderDebugLogDrawer(state)}
    </div>
    ${renderModals(state)}
  `;

  const scroller = root.querySelector<HTMLElement>(".content-scroll");
  if (scroller) {
    scroller.scrollTop = prevScroll;
  }
}

root.addEventListener("click", (event) => {
  const target = event.target as HTMLElement | null;
  if (!target) return;

  if (target.closest("[data-stop-prop='true']") && !target.closest("[data-action]")) {
    return;
  }

  const actionEl = target.closest<HTMLElement>("[data-action]");
  if (!actionEl) return;

  const action = actionEl.dataset.action;
  switch (action) {
    case "scan":
      void store.scan();
      break;
    case "stop-scan":
      void store.stopScan();
      break;
    case "select-device": {
      const id = actionEl.dataset.deviceId;
      if (id) void store.connect(id);
      break;
    }
    case "disconnect":
      void store.disconnect();
      break;
    case "refresh-device":
      void store.refreshDevice();
      break;
    case "toggle-demo": {
      const current = store.getState().snapshot?.demo_mode ?? false;
      void store.setDemoMode(!current);
      break;
    }
    case "enable-demo":
      void store.setDemoMode(true);
      break;
    case "set-anc": {
      const mode = actionEl.dataset.mode as AncMode | undefined;
      const depth = (actionEl.dataset.depth as AncDepth | undefined) ?? null;
      if (mode) void store.setAnc(mode, depth);
      break;
    }
    case "set-eq": {
      const eq = actionEl.dataset.eq as EqPreset | undefined;
      if (eq) void store.setEq(eq);
      break;
    }
    case "set-lang": {
      const lang = actionEl.dataset.lang as PromptLanguage | undefined;
      if (lang) void store.setPromptLanguage(lang);
      break;
    }
    case "set-toggle": {
      const feature = actionEl.dataset.feature as
        | "game_mode"
        | "dual_link"
        | "spatial_audio"
        | "high_quality"
        | "wear_detection"
        | undefined;
      const next = actionEl.dataset.next === "true";
      if (feature) void store.setToggle(feature, next);
      break;
    }
    case "confirm-ldac":
      void store.setToggle("high_quality", true);
      break;
    case "open-factory-reset":
      store.toggleFactoryResetDialog(true);
      break;
    case "confirm-factory-reset":
      void store.confirmFactoryReset();
      break;
    case "open-manual":
      store.toggleManualSheet(true);
      break;
    case "close-modals":
      if (actionEl.classList.contains("modal-backdrop") && target !== actionEl) {
        return;
      }
      store.toggleManualSheet(false);
      store.toggleFactoryResetDialog(false);
      store.toggleLdacConfirm(false);
      break;
    case "toggle-logs":
      store.toggleLogDrawer();
      break;
    case "clear-logs":
      void store.clearLogs();
      break;
    case "copy-logs": {
      const json = JSON.stringify(store.getState().logs, null, 2);
      void navigator.clipboard?.writeText(json);
      break;
    }
    case "dismiss-error":
      store.clearError();
      break;
    case "toggle-sidebar":
      store.toggleSidebarNarrow();
      break;
  }
});

// Live readout on input; commit RFCOMM command on change (pointer/keyboard release).
root.addEventListener("input", (event) => {
  const target = event.target as HTMLInputElement | null;
  if (target?.dataset.action === "set-prompt-volume") {
    const readout = root.querySelector<HTMLElement>("[data-role='volume-readout']");
    if (readout) {
      readout.textContent = `${target.value} / 15`;
    }
  }
});

root.addEventListener("change", (event) => {
  const target = event.target as HTMLInputElement | null;
  if (target?.dataset.action === "set-prompt-volume") {
    const value = Number(target.value);
    if (Number.isInteger(value) && value >= 1 && value <= 15) {
      void store.setPromptVolume(value);
    }
  }
});

root.addEventListener("submit", (event) => {
  const form = event.target as HTMLFormElement | null;
  if (!form) return;
  event.preventDefault();

  if (form.id === "manual-connect-form") {
    const fd = new FormData(form);
    const mac = String(fd.get("mac") ?? "").trim();
    const protocol = String(fd.get("protocol") ?? "ug1") as "ug1" | "ug2" | "ug3";
    const channelRaw = String(fd.get("channel") ?? "").trim();
    const nameRaw = String(fd.get("name") ?? "").trim();
    const channel = channelRaw ? Number(channelRaw) : null;
    void store.connectManual({
      mac_address: mac,
      protocol,
      rfcomm_channel: channel,
      name: nameRaw || null,
    });
  } else if (form.id === "raw-hex-form") {
    const fd = new FormData(form);
    const hex = String(fd.get("hex") ?? "").trim();
    if (hex) {
      void store.sendRawHex(hex);
    }
  }
});

window.addEventListener("keydown", (event) => {
  if (event.key === "Escape") {
    const s = store.getState();
    if (s.manualSheetOpen || s.factoryResetDialogOpen || s.ldacConfirmOpen || s.sidebarOpenNarrow) {
      store.toggleManualSheet(false);
      store.toggleFactoryResetDialog(false);
      store.toggleLdacConfirm(false);
      store.toggleSidebarNarrow(false);
    }
  } else if ((event.metaKey || event.ctrlKey) && event.shiftKey && event.key.toLowerCase() === "s") {
    event.preventDefault();
    void store.scan();
  } else if ((event.metaKey || event.ctrlKey) && event.shiftKey && event.key.toLowerCase() === "x") {
    event.preventDefault();
    void store.stopScan();
  } else if ((event.metaKey || event.ctrlKey) && event.shiftKey && event.key.toLowerCase() === "l") {
    event.preventDefault();
    store.toggleLogDrawer();
  } else if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "r") {
    if (store.getState().snapshot?.active_device) {
      event.preventDefault();
      void store.refreshDevice();
    }
  }
});

window.addEventListener("focus", () => {
  void store.syncOnFocus();
});

store.subscribe(render);
void store.init();
