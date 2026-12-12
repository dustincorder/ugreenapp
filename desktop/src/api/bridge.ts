import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AncDepth,
  AncMode,
  AppError,
  EqPreset,
  LogEntry,
  ManualConnectRequest,
  PromptLanguage,
  RawCommandResult,
  StateSnapshot,
} from "./types";

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export function normalizeError(err: unknown): AppError {
  if (err && typeof err === "object" && "message" in err && "code" in err) {
    return err as AppError;
  }
  if (err instanceof Error) {
    return { code: "internal_error", message: err.message };
  }
  return { code: "internal_error", message: String(err) };
}

async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  if (!isTauriRuntime()) {
    return browserPreviewBridge.call<T>(command, args);
  }
  try {
    return await invoke<T>(command, args);
  } catch (err) {
    throw normalizeError(err);
  }
}

export const bridge = {
  getState: () => call<StateSnapshot>("app_get_state"),
  setDemoMode: (enabled: boolean) => call<StateSnapshot>("app_set_demo_mode", { enabled }),
  scanStart: () => call<StateSnapshot>("bluetooth_scan_start"),
  scanStop: () => call<StateSnapshot>("bluetooth_scan_stop"),
  connect: (deviceId: string) => call<StateSnapshot>("bluetooth_connect", { deviceId }),
  connectManual: (request: ManualConnectRequest) =>
    call<StateSnapshot>("bluetooth_connect_manual", { request }),
  disconnect: () => call<StateSnapshot>("bluetooth_disconnect"),
  sendRaw: (hexPayload: string) => call<RawCommandResult>("bluetooth_send_raw", { hexPayload }),
  queryInfo: (includeMaxPacketLength?: boolean) =>
    call<StateSnapshot>("device_query_info", {
      includeMaxPacketLength: includeMaxPacketLength ?? null,
    }),
  queryFirmware: () => call<StateSnapshot>("device_query_firmware"),
  setAncMode: (mode: AncMode, depth?: AncDepth | null) =>
    call<StateSnapshot>("device_set_anc_mode", { mode, depth: depth ?? null }),
  setEqMode: (mode: EqPreset) => call<StateSnapshot>("device_set_eq_mode", { mode }),
  setPromptLanguage: (value: PromptLanguage) =>
    call<StateSnapshot>("device_set_prompt_language", { value }),
  setPromptVolume: (value: number) => call<StateSnapshot>("device_set_prompt_volume", { value }),
  setWearDetection: (enabled: boolean) =>
    call<StateSnapshot>("device_set_wear_detection", { enabled }),
  setGameMode: (enabled: boolean) => call<StateSnapshot>("device_set_game_mode", { enabled }),
  setDualConnect: (enabled: boolean) =>
    call<StateSnapshot>("device_set_dual_connect", { enabled }),
  setSpatialAudio: (enabled: boolean) =>
    call<StateSnapshot>("device_set_spatial_audio", { enabled }),
  setHighQuality: (enabled: boolean) =>
    call<StateSnapshot>("device_set_high_quality", { enabled }),
  factoryReset: (confirm: boolean) => call<StateSnapshot>("device_factory_reset", { confirm }),
  getAllLogs: () => call<LogEntry[]>("logs_get_all"),
  clearLogs: () => call<void>("logs_clear"),

  async subscribe(handlers: {
    onStateUpdated?: (snapshot: StateSnapshot) => void;
    onLogEntry?: (entry: LogEntry) => void;
    onMenuAction?: (action: string) => void;
  }): Promise<() => void> {
    if (!isTauriRuntime()) {
      return () => {};
    }
    const unlisteners: UnlistenFn[] = [];
    if (handlers.onStateUpdated) {
      unlisteners.push(
        await listen<StateSnapshot>("app.state_updated", (e) =>
          handlers.onStateUpdated?.(e.payload)
        )
      );
    }
    if (handlers.onLogEntry) {
      unlisteners.push(
        await listen<LogEntry>("app.log_entry", (e) => handlers.onLogEntry?.(e.payload))
      );
    }
    if (handlers.onMenuAction) {
      unlisteners.push(
        await listen<string>("menu.action", (e) => handlers.onMenuAction?.(e.payload))
      );
    }
    return () => {
      for (const unlisten of unlisteners) {
        unlisten();
      }
    };
  },
};

/**
 * Lightweight browser-only preview simulator so `vite dev` works cleanly in a regular browser
 * outside Tauri (for visual inspection and contrast verification).
 */
const browserPreviewBridge = (() => {
  const createDemoDevices = (): StateSnapshot["discovered_devices"] => [
    {
      id: "demo-max5c",
      device_name: "UGREEN HiTune Max5c",
      device_unique_code: "UGREEN-MAX5C-DEMO",
      product_serial_no: "max5c_ota",
      mac_address: "02:00:00:00:01:01",
      box_mac: null,
      protocol_type: 1,
      protocol_name: "UG1",
      rfcomm_channel: 1,
      origin: "demo",
      match_kind: "demo",
      connected_in_os: true,
      state_synced: true,
      connected: true,
      firmware_version: "1.2.4",
      hardware_version: "A1",
      battery_left: null,
      battery_right: 86,
      battery_box: null,
      battery_primary: 86,
      has_box: false,
      in_box: null,
      is_over_ear_headphones: true,
      anc_mode: "adaptive",
      anc_depth: 3,
      anc_depth_label: "deep",
      eq_mode: "classic",
      prompt_language: "English",
      prompt_volume: 8,
      wear_detection: false,
      game_mode: false,
      spatial_audio: false,
      dual_link: true,
      high_quality: false,
      wind_noise: false,
      audio_share: false,
      ai_enabled: false,
      features: {
        anc: true,
        game_mode: true,
        eq: true,
        dual_link: true,
        find: true,
        spatial_audio: true,
        wear_detection: false,
        high_quality: true,
        wind_noise: false,
        audio_share: false,
        ai: false,
      },
      capabilities: {
        support_level: "full",
        can_query_info: true,
        can_query_firmware: true,
        can_set_anc: true,
        can_set_anc_depth: true,
        can_set_eq: true,
        can_set_prompt_language: true,
        can_set_prompt_volume: true,
        can_set_game_mode: true,
        can_set_dual_link: true,
        can_set_spatial_audio: true,
        can_set_high_quality: true,
        can_set_wear_detection: true,
        can_factory_reset: true,
      },
    },
    {
      id: "demo-h6pro",
      device_name: "UGREEN HiTune H6 Pro",
      device_unique_code: "UGREEN-H6PRO-DEMO",
      product_serial_no: "h6_pro_ota",
      mac_address: "02:00:00:00:02:02",
      box_mac: "02:00:00:00:02:FF",
      protocol_type: 2,
      protocol_name: "UG2",
      rfcomm_channel: 1,
      origin: "demo",
      match_kind: "demo",
      connected_in_os: true,
      state_synced: true,
      connected: false,
      firmware_version: "2.0.3",
      hardware_version: "B2",
      battery_left: 78,
      battery_right: 82,
      battery_box: 94,
      battery_primary: null,
      has_box: true,
      in_box: false,
      is_over_ear_headphones: false,
      anc_mode: "adaptive",
      anc_depth: 2,
      anc_depth_label: "medium",
      eq_mode: "bass",
      prompt_language: "English",
      prompt_volume: 6,
      wear_detection: false,
      game_mode: false,
      spatial_audio: false,
      dual_link: false,
      high_quality: false,
      wind_noise: false,
      audio_share: false,
      ai_enabled: false,
      features: {
        anc: true,
        game_mode: true,
        eq: true,
        dual_link: true,
        find: true,
        spatial_audio: true,
        wear_detection: false,
        high_quality: true,
        wind_noise: true,
        audio_share: false,
        ai: false,
      },
      capabilities: {
        support_level: "partial",
        can_query_info: true,
        can_query_firmware: true,
        can_set_anc: true,
        can_set_anc_depth: true,
        can_set_eq: true,
        can_set_prompt_language: true,
        can_set_prompt_volume: true,
        can_set_game_mode: false,
        can_set_dual_link: false,
        can_set_spatial_audio: false,
        can_set_high_quality: false,
        can_set_wear_detection: false,
        can_factory_reset: true,
      },
    },
    {
      id: "demo-max6",
      device_name: "UGREEN HiTune Max6",
      device_unique_code: "UGREEN-MAX6-DEMO",
      product_serial_no: "max6_ota",
      mac_address: "02:00:00:00:03:03",
      box_mac: null,
      protocol_type: 3,
      protocol_name: "UG3",
      rfcomm_channel: 1,
      origin: "demo",
      match_kind: "demo",
      connected_in_os: true,
      state_synced: false,
      connected: false,
      firmware_version: "unknown",
      hardware_version: "unknown",
      battery_left: null,
      battery_right: null,
      battery_box: null,
      battery_primary: null,
      has_box: false,
      in_box: null,
      is_over_ear_headphones: true,
      anc_mode: "off",
      anc_depth: 0,
      anc_depth_label: "off",
      eq_mode: "classic",
      prompt_language: "Unknown",
      prompt_volume: 8,
      wear_detection: false,
      game_mode: false,
      spatial_audio: false,
      dual_link: false,
      high_quality: false,
      wind_noise: false,
      audio_share: false,
      ai_enabled: false,
      features: {
        anc: true,
        game_mode: true,
        eq: true,
        dual_link: true,
        find: true,
        spatial_audio: true,
        wear_detection: true,
        high_quality: true,
        wind_noise: true,
        audio_share: true,
        ai: true,
      },
      capabilities: {
        support_level: "unsupported",
        can_query_info: false,
        can_query_firmware: false,
        can_set_anc: false,
        can_set_anc_depth: false,
        can_set_eq: false,
        can_set_prompt_language: false,
        can_set_prompt_volume: false,
        can_set_game_mode: false,
        can_set_dual_link: false,
        can_set_spatial_audio: false,
        can_set_high_quality: false,
        can_set_wear_detection: false,
        can_factory_reset: false,
      },
    },
  ];

  const devices = createDemoDevices();
  const state: StateSnapshot = {
    scanning: false,
    connected: true,
    demo_mode: true,
    adapter: {
      available: true,
      powered: true,
      backend_name: "Browser Preview (Demo)",
      demo_mode: true,
      detail: "Running outside Tauri runtime — using simulated demo state",
    },
    discovered_devices: devices,
    active_device: devices[0],
    logs: [
      {
        ts: new Date().toISOString(),
        level: "info",
        message: "preview_ready",
        details: { device: "UGREEN HiTune Max5c" },
      },
    ],
  };

  const log = (level: string, message: string, details: Record<string, unknown>) => {
    state.logs.push({ ts: new Date().toISOString(), level, message, details });
    if (state.logs.length > 100) state.logs.shift();
  };

  const syncActive = () => {
    const activeId = state.active_device?.id ?? null;
    for (const d of state.discovered_devices) {
      d.connected = d.id === activeId;
    }
    state.active_device = state.discovered_devices.find((d) => d.id === activeId) ?? null;
    state.connected = state.active_device !== null;
  };

  return {
    async call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
      const active = state.active_device;
      switch (command) {
        case "app_get_state":
          return structuredClone(state) as T;
        case "app_set_demo_mode":
          state.demo_mode = Boolean(args?.enabled);
          state.adapter.demo_mode = state.demo_mode;
          if (!state.demo_mode) {
            state.discovered_devices = [];
            state.active_device = null;
            state.connected = false;
          } else {
            state.discovered_devices = createDemoDevices();
            state.active_device = state.discovered_devices[0];
            syncActive();
          }
          log("info", state.demo_mode ? "demo_mode_enabled" : "demo_mode_disabled", {});
          return structuredClone(state) as T;
        case "bluetooth_scan_start":
          log("info", "scan_start", { count: state.discovered_devices.length });
          return structuredClone(state) as T;
        case "bluetooth_connect": {
          const id = String(args?.deviceId ?? "");
          state.active_device = state.discovered_devices.find((d) => d.id === id) ?? null;
          syncActive();
          log("info", "connect", { deviceId: id });
          return structuredClone(state) as T;
        }
        case "bluetooth_disconnect":
          state.active_device = null;
          syncActive();
          log("info", "disconnect", {});
          return structuredClone(state) as T;
        case "device_set_anc_mode":
          if (active) {
            const mode = String(args?.mode ?? "off");
            const depth = args?.depth ? String(args.depth) : null;
            active.anc_mode = depth ? "adaptive" : mode;
            active.anc_depth_label = depth ?? mode;
            active.anc_depth = depth === "light" ? 1 : depth === "medium" ? 2 : depth === "deep" ? 3 : 0;
            log("info", "protocol_response", { command: "ANC_MODE", ancMode: active.anc_mode, ancDepth: active.anc_depth_label });
          }
          return structuredClone(state) as T;
        case "device_set_eq_mode":
          if (active) {
            active.eq_mode = String(args?.mode ?? "classic");
            log("info", "protocol_response", { command: "EQ_SET", eqMode: active.eq_mode });
          }
          return structuredClone(state) as T;
        case "device_set_prompt_language":
          if (active) {
            active.prompt_language = args?.value === "chinese" ? "Chinese" : "English";
            log("info", "protocol_response", { command: "PROMPT_LANG", promptLanguage: active.prompt_language });
          }
          return structuredClone(state) as T;
        case "device_set_prompt_volume":
          if (active) {
            active.prompt_volume = Number(args?.value ?? 8);
            log("info", "protocol_response", { command: "PROMPT_VOL", promptVolume: active.prompt_volume });
          }
          return structuredClone(state) as T;
        case "device_set_high_quality":
          if (active) {
            const enabled = Boolean(args?.enabled);
            active.high_quality = enabled;
            if (enabled) {
              active.dual_link = false;
              active.game_mode = false;
            }
            log("info", "protocol_response", { command: "HIGH_QUALITY", highQuality: enabled });
          }
          return structuredClone(state) as T;
        case "device_set_dual_connect":
          if (active) {
            const enabled = Boolean(args?.enabled);
            active.dual_link = enabled;
            if (enabled) active.high_quality = false;
            log("info", "protocol_response", { command: "DUAL_CONNECT", dualLink: enabled });
          }
          return structuredClone(state) as T;
        case "device_set_game_mode":
          if (active) {
            const enabled = Boolean(args?.enabled);
            active.game_mode = enabled;
            if (enabled) active.high_quality = false;
            log("info", "protocol_response", { command: "GAME_MODE", gameMode: enabled });
          }
          return structuredClone(state) as T;
        case "device_set_spatial_audio":
          if (active) {
            active.spatial_audio = Boolean(args?.enabled);
            log("info", "protocol_response", { command: "SPATIAL_AUDIO", spatialAudio: active.spatial_audio });
          }
          return structuredClone(state) as T;
        case "device_set_wear_detection":
          if (active) {
            active.wear_detection = Boolean(args?.enabled);
            log("info", "protocol_response", { command: "WEAR_DETECTION", wearDetection: active.wear_detection });
          }
          return structuredClone(state) as T;
        case "device_factory_reset":
          if (active) {
            active.anc_mode = "off";
            active.anc_depth = 0;
            active.anc_depth_label = "off";
            active.eq_mode = "classic";
            active.high_quality = false;
            active.dual_link = false;
            active.game_mode = false;
            active.spatial_audio = false;
            active.wear_detection = false;
            active.prompt_language = "English";
            active.prompt_volume = 8;
            log("info", "protocol_response", { command: "FACTORY_RESET", success: true });
          }
          return structuredClone(state) as T;
        case "logs_get_all":
          return structuredClone(state.logs) as T;
        case "logs_clear":
          state.logs = [];
          return undefined as T;
        case "bluetooth_send_raw":
          return { sent_hex: String(args?.hexPayload ?? ""), received_hex: "DDEEFF04010100ABCD" } as T;
        default:
          return structuredClone(state) as T;
      }
    },
  };
})();
