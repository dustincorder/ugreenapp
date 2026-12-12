import type { UiState } from "../state/store";
import { escapeHtml, icons } from "./icons";

export function renderDebugLogDrawer(state: UiState): string {
  if (!state.logDrawerOpen) {
    return "";
  }

  const active = state.snapshot?.active_device ?? null;
  const busy = state.busyAction !== null;

  const entriesHtml =
    state.logs.length === 0
      ? `<p class="row-caption">No protocol activity logged yet.</p>`
      : [...state.logs]
          .reverse()
          .map((entry) => {
            const time = entry.ts.includes("T")
              ? entry.ts.split("T")[1].slice(0, 8)
              : entry.ts;
            const levelClass =
              entry.level === "error"
                ? "log-level--error"
                : entry.level === "warn"
                  ? "log-level--warn"
                  : "log-level--info";
            const details = JSON.stringify(entry.details);
            return `
              <div class="log-entry">
                <span class="log-ts tabular">${escapeHtml(time)}</span>
                <span class="log-level ${levelClass}">${escapeHtml(entry.level)}</span>
                <span>${escapeHtml(entry.message)}</span>
                <span class="log-details">${escapeHtml(details)}</span>
              </div>
            `;
          })
          .join("");

  const rawResultHtml = state.rawResult
    ? `<span class="row-caption mono">RX: ${escapeHtml(state.rawResult.received_hex || "(empty)")}</span>`
    : "";

  return `
    <section class="log-drawer" aria-label="Protocol Debug Log">
      <div class="log-drawer-head">
        <span class="log-drawer-title">Protocol Log (${state.logs.length})</span>
        <div style="display: flex; align-items: center; gap: 8px;">
          <button type="button" class="btn btn--plain" data-action="copy-logs">Copy JSON</button>
          <button type="button" class="btn btn--plain" data-action="clear-logs">Clear</button>
          <button
            type="button"
            class="btn btn--secondary btn--icon"
            data-action="toggle-logs"
            aria-label="Close protocol log"
          >${icons.close}</button>
        </div>
      </div>

      <div class="log-list" role="log" aria-live="off">
        ${entriesHtml}
      </div>

      ${
        active
          ? `
        <form class="raw-form" id="raw-hex-form">
          <label for="raw-hex-input" class="visually-hidden">Raw hex payload</label>
          <input
            id="raw-hex-input"
            name="hex"
            class="field mono"
            type="text"
            placeholder="Send raw hex (e.g. AABBCC040100...)"
            autocomplete="off"
            spellcheck="false"
            ${busy ? "disabled" : ""}
          />
          <button type="submit" class="btn btn--secondary" ${busy ? "disabled" : ""}>Send Raw</button>
          ${rawResultHtml}
        </form>
      `
          : ""
      }
    </section>
  `;
}
