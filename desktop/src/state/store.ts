import { bridge, normalizeError } from "../api/bridge";
import type {
  AncDepth,
  AncMode,
  AppError,
  EqPreset,
  LogEntry,
  ManualConnectRequest,
  PromptLanguage,
  StateSnapshot,
} from "../api/types";

export interface UiState {
  snapshot: StateSnapshot | null;
  logs: LogEntry[];
  busyAction: string | null;
  scanningInFlight: boolean;
  error: AppError | null;
  statusBanner: string | null;
  logDrawerOpen: boolean;
  manualSheetOpen: boolean;
  factoryResetDialogOpen: boolean;
  ldacConfirmOpen: boolean;
  sidebarOpenNarrow: boolean;
  rawResult: { sent_hex: string; received_hex: string } | null;
}

type Listener = (state: UiState) => void;

class AppStore {
  private state: UiState = {
    snapshot: null,
    logs: [],
    busyAction: null,
    scanningInFlight: false,
    error: null,
    statusBanner: null,
    logDrawerOpen: false,
    manualSheetOpen: false,
    factoryResetDialogOpen: false,
    ldacConfirmOpen: false,
    sidebarOpenNarrow: false,
    rawResult: null,
  };

  private listeners = new Set<Listener>();
  private bannerTimer: number | null = null;
  private scanToken = 0;
  private lastFocusSyncAt = 0;

  getState(): UiState {
    return this.state;
  }

  subscribe(listener: Listener): () => void {
    this.listeners.add(listener);
    listener(this.state);
    return () => this.listeners.delete(listener);
  }

  private update(patch: Partial<UiState>) {
    this.state = { ...this.state, ...patch };
    for (const listener of this.listeners) {
      listener(this.state);
    }
  }

  private flashBanner(message: string) {
    if (this.bannerTimer !== null) {
      window.clearTimeout(this.bannerTimer);
    }
    this.update({ statusBanner: message });
    this.bannerTimer = window.setTimeout(() => {
      this.update({ statusBanner: null });
    }, 3200);
  }

  clearError() {
    this.update({ error: null });
  }

  toggleLogDrawer(open?: boolean) {
    this.update({ logDrawerOpen: open ?? !this.state.logDrawerOpen });
  }

  toggleManualSheet(open?: boolean) {
    this.update({ manualSheetOpen: open ?? !this.state.manualSheetOpen });
  }

  toggleFactoryResetDialog(open?: boolean) {
    this.update({ factoryResetDialogOpen: open ?? !this.state.factoryResetDialogOpen });
  }

  toggleLdacConfirm(open?: boolean) {
    this.update({ ldacConfirmOpen: open ?? !this.state.ldacConfirmOpen });
  }

  toggleSidebarNarrow(open?: boolean) {
    this.update({ sidebarOpenNarrow: open ?? !this.state.sidebarOpenNarrow });
  }

  async init() {
    // Load initial in-memory state immediately so the window renders without blocking.
    await this.run("Loading…", async () => {
      const [snapshot, logs] = await Promise.all([bridge.getState(), bridge.getAllLogs()]);
      this.update({ snapshot, logs });
    });

    await bridge.subscribe({
      onStateUpdated: (snapshot) => {
        this.update({
          snapshot,
          scanningInFlight: snapshot.scanning ? this.state.scanningInFlight : false,
        });
      },
      onLogEntry: (entry) => {
        const next = [...this.state.logs, entry].slice(-200);
        this.update({ logs: next });
      },
      onMenuAction: (action) => {
        switch (action) {
          case "scan":
            void this.scan();
            break;
          case "stop_scan":
            void this.stopScan();
            break;
          case "refresh":
            void this.refreshDevice();
            break;
          case "manual_connect":
            this.toggleManualSheet(true);
            break;
          case "disconnect":
            void this.disconnect();
            break;
          case "toggle_demo":
            void this.setDemoMode(!(this.state.snapshot?.demo_mode ?? false));
            break;
          case "toggle_logs":
            this.toggleLogDrawer();
            break;
        }
      },
    });

    // Kick off initial Bluetooth discovery asynchronously after the UI is painted.
    const snap = this.state.snapshot;
    if (snap && !snap.demo_mode && snap.discovered_devices.length === 0) {
      void this.scan(true);
    }
  }

  private async run<T>(label: string, fn: () => Promise<T>): Promise<T | null> {
    this.update({ busyAction: label, error: null });
    try {
      const result = await fn();
      return result;
    } catch (err) {
      this.update({ error: normalizeError(err) });
      return null;
    } finally {
      this.update({ busyAction: null });
    }
  }

  async scan(silent = false) {
    const token = ++this.scanToken;
    this.update({ scanningInFlight: true, error: null });
    try {
      const snapshot = await bridge.scanStart();
      if (token !== this.scanToken) return;
      const logs = await bridge.getAllLogs();
      this.update({ snapshot, logs, scanningInFlight: false });
      if (!silent) {
        this.flashBanner(
          snapshot.discovered_devices.length === 0
            ? "No paired UGREEN devices found"
            : `Found ${snapshot.discovered_devices.length} UGREEN device${snapshot.discovered_devices.length === 1 ? "" : "s"}`
        );
      }
    } catch (err) {
      if (token !== this.scanToken) return;
      this.update({ error: normalizeError(err), scanningInFlight: false });
    }
  }

  async stopScan() {
    this.scanToken++;
    this.update({ scanningInFlight: false });
    try {
      const snapshot = await bridge.scanStop();
      const logs = await bridge.getAllLogs();
      this.update({ snapshot, logs });
      this.flashBanner("Scan stopped");
    } catch (err) {
      this.update({ error: normalizeError(err) });
    }
  }

  async syncOnFocus() {
    const now = Date.now();
    if (now - this.lastFocusSyncAt < 5000) return;
    const snap = this.state.snapshot;
    const active = snap?.active_device;
    if (
      !active ||
      snap.demo_mode ||
      !active.capabilities.can_query_info ||
      this.state.busyAction !== null
    ) {
      return;
    }
    this.lastFocusSyncAt = now;
    try {
      const updated = await bridge.queryInfo();
      this.update({ snapshot: updated });
    } catch {
      // Quiet background sync; ignore transient focus-sync errors.
    }
  }

  async setDemoMode(enabled: boolean) {
    if (this.state.scanningInFlight) {
      await this.stopScan();
    }
    await this.run(enabled ? "Enabling Demo Mode…" : "Switching to Live Bluetooth…", async () => {
      const snapshot = await bridge.setDemoMode(enabled);
      const logs = await bridge.getAllLogs();
      this.update({ snapshot, logs });
      this.flashBanner(enabled ? "Demo Mode active" : "Live Bluetooth active");
    });
    if (!enabled) {
      void this.scan(true);
    }
  }

  async connect(deviceId: string) {
    this.update({ sidebarOpenNarrow: false });
    await this.run("Connecting…", async () => {
      const snapshot = await bridge.connect(deviceId);
      const logs = await bridge.getAllLogs();
      this.update({ snapshot, logs });
    });
  }

  async connectManual(request: ManualConnectRequest) {
    const ok = await this.run("Connecting manually…", async () => {
      const snapshot = await bridge.connectManual(request);
      const logs = await bridge.getAllLogs();
      this.update({ snapshot, logs, manualSheetOpen: false, sidebarOpenNarrow: false });
      return true;
    });
    if (ok) {
      this.flashBanner(`Connected to ${request.mac_address}`);
    }
  }

  async disconnect() {
    await this.run("Disconnecting…", async () => {
      const snapshot = await bridge.disconnect();
      const logs = await bridge.getAllLogs();
      this.update({ snapshot, logs });
    });
  }

  async refreshDevice() {
    await this.run("Refreshing device state…", async () => {
      const snapshot = await bridge.queryInfo();
      let latest = snapshot;
      try {
        latest = await bridge.queryFirmware();
      } catch {
        // Firmware query is secondary; keep device info snapshot.
      }
      const logs = await bridge.getAllLogs();
      this.update({ snapshot: latest, logs });
      this.flashBanner("Device status updated");
    });
  }

  async setAnc(mode: AncMode, depth?: AncDepth | null) {
    await this.run("Updating noise control…", async () => {
      const snapshot = await bridge.setAncMode(mode, depth);
      const logs = await bridge.getAllLogs();
      this.update({ snapshot, logs });
    });
  }

  async setEq(mode: EqPreset) {
    await this.run("Updating equalizer…", async () => {
      const snapshot = await bridge.setEqMode(mode);
      const logs = await bridge.getAllLogs();
      this.update({ snapshot, logs });
    });
  }

  async setPromptLanguage(value: PromptLanguage) {
    await this.run("Updating voice language…", async () => {
      const snapshot = await bridge.setPromptLanguage(value);
      const logs = await bridge.getAllLogs();
      this.update({ snapshot, logs });
    });
  }

  async setPromptVolume(value: number) {
    await this.run("Updating prompt volume…", async () => {
      const snapshot = await bridge.setPromptVolume(value);
      const logs = await bridge.getAllLogs();
      this.update({ snapshot, logs });
    });
  }

  async setToggle(
    feature: "game_mode" | "dual_link" | "spatial_audio" | "high_quality" | "wear_detection",
    enabled: boolean
  ) {
    const active = this.state.snapshot?.active_device;
    // Prompt confirmation when enabling LDAC while Dual Connection or Game Mode is active.
    if (
      feature === "high_quality" &&
      enabled &&
      active &&
      (active.dual_link || active.game_mode) &&
      !this.state.ldacConfirmOpen
    ) {
      this.update({ ldacConfirmOpen: true });
      return;
    }

    this.update({ ldacConfirmOpen: false });
    await this.run("Applying audio setting…", async () => {
      let snapshot: StateSnapshot;
      switch (feature) {
        case "game_mode":
          snapshot = await bridge.setGameMode(enabled);
          break;
        case "dual_link":
          snapshot = await bridge.setDualConnect(enabled);
          break;
        case "spatial_audio":
          snapshot = await bridge.setSpatialAudio(enabled);
          break;
        case "high_quality":
          snapshot = await bridge.setHighQuality(enabled);
          break;
        case "wear_detection":
          snapshot = await bridge.setWearDetection(enabled);
          break;
      }
      const logs = await bridge.getAllLogs();
      this.update({ snapshot, logs });
    });
  }

  async confirmFactoryReset() {
    this.update({ factoryResetDialogOpen: false });
    const ok = await this.run("Resetting device…", async () => {
      const snapshot = await bridge.factoryReset(true);
      const logs = await bridge.getAllLogs();
      this.update({ snapshot, logs });
      return true;
    });
    if (ok) {
      this.flashBanner("Device reset to factory defaults");
    }
  }

  async sendRawHex(hexPayload: string) {
    await this.run("Sending raw frame…", async () => {
      const rawResult = await bridge.sendRaw(hexPayload);
      const logs = await bridge.getAllLogs();
      this.update({ rawResult, logs });
    });
  }

  async clearLogs() {
    await bridge.clearLogs();
    this.update({ logs: [], rawResult: null });
  }
}

export const store = new AppStore();
