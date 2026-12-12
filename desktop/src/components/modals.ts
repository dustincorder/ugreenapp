import type { UiState } from "../state/store";
import { escapeHtml } from "./icons";

export function renderModals(state: UiState): string {
  const active = state.snapshot?.active_device;
  const parts: string[] = [];

  if (state.manualSheetOpen) {
    parts.push(`
      <div class="modal-backdrop" data-action="close-modals">
        <div class="modal-card" role="dialog" aria-modal="true" aria-labelledby="manual-title" data-stop-prop="true">
          <h2>Connect by MAC Address</h2>
          <p>Override Bluetooth discovery by specifying a paired Classic MAC address, protocol family, and optional RFCOMM channel.</p>
          <form class="form-grid" id="manual-connect-form">
            <div class="form-row">
              <label for="manual-mac">Bluetooth MAC Address</label>
              <input
                id="manual-mac"
                name="mac"
                class="field mono"
                type="text"
                required
                placeholder="AA:BB:CC:DD:EE:FF"
                autocomplete="off"
                spellcheck="false"
              />
            </div>
            <div class="form-row">
              <label for="manual-protocol">Protocol Family</label>
              <select id="manual-protocol" name="protocol" class="field">
                <option value="ug1">UG1 (HiTune Max5c, Max5, T6 — Full)</option>
                <option value="ug2">UG2 (HiTune H6 Pro — Partial)</option>
                <option value="ug3">UG3 (HiTune Max6 — Not Yet Supported)</option>
              </select>
            </div>
            <div class="form-row">
              <label for="manual-channel">RFCOMM Channel (Optional, 1–30)</label>
              <input
                id="manual-channel"
                name="channel"
                class="field tabular"
                type="number"
                min="1"
                max="30"
                placeholder="Auto (SDP lookup, default 1)"
              />
            </div>
            <div class="form-row">
              <label for="manual-name">Display Name (Optional)</label>
              <input
                id="manual-name"
                name="name"
                class="field"
                type="text"
                placeholder="UGREEN HiTune Max5c"
              />
            </div>
            <div class="modal-actions">
              <button type="button" class="btn btn--secondary" data-action="close-modals">Cancel</button>
              <button type="submit" class="btn btn--prominent">Connect</button>
            </div>
          </form>
        </div>
      </div>
    `);
  }

  if (state.ldacConfirmOpen && active) {
    const affected: string[] = [];
    if (active.dual_link) affected.push("Dual Connection");
    if (active.game_mode) affected.push("Game Mode");
    const affectedList = affected.join(" and ");

    parts.push(`
      <div class="modal-backdrop" data-action="close-modals">
        <div class="modal-card" role="dialog" aria-modal="true" aria-labelledby="ldac-title" data-stop-prop="true">
          <h2 id="ldac-title">Enable High-Quality Audio (LDAC)?</h2>
          <p>
            High-Quality Audio (LDAC) cannot run at the same time as ${escapeHtml(affectedList)}.
            Enabling LDAC will automatically turn off ${escapeHtml(affectedList)} on ${escapeHtml(active.device_name)}.
          </p>
          <div class="modal-actions">
            <button type="button" class="btn btn--secondary" data-action="close-modals">Cancel</button>
            <button type="button" class="btn btn--prominent" data-action="confirm-ldac">Enable LDAC</button>
          </div>
        </div>
      </div>
    `);
  }

  if (state.factoryResetDialogOpen && active) {
    parts.push(`
      <div class="modal-backdrop" data-action="close-modals">
        <div class="modal-card" role="dialog" aria-modal="true" aria-labelledby="reset-title" data-stop-prop="true">
          <h2 id="reset-title">Reset ${escapeHtml(active.device_name)}?</h2>
          <p>
            This restores factory defaults on the headset, clearing saved equalizer, noise control,
            and pairing settings. This action cannot be undone.
          </p>
          <div class="modal-actions">
            <button type="button" class="btn btn--secondary" data-action="close-modals">Cancel</button>
            <button type="button" class="btn btn--destructive" data-action="confirm-factory-reset">Reset Device</button>
          </div>
        </div>
      </div>
    `);
  }

  return parts.join("");
}
