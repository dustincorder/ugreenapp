export type ProtocolSupportLevel = "full" | "partial" | "unsupported";
export type DeviceOrigin = "discovered" | "manual" | "demo";
export type CatalogMatchKind = "exact_model" | "generic_ugreen" | "manual" | "demo";

export type AncMode = "off" | "transparent" | "adaptive";
export type AncDepth = "light" | "medium" | "deep";
export type EqPreset =
  | "classic"
  | "bass"
  | "pop"
  | "rock"
  | "jazz"
  | "electronic"
  | "classical"
  | "treble";
export type PromptLanguage = "english" | "chinese";

export interface AdapterState {
  available: boolean;
  powered: boolean;
  backend_name: string;
  demo_mode: boolean;
  detail: string | null;
}

export interface FeatureSupport {
  anc: boolean;
  game_mode: boolean;
  eq: boolean;
  dual_link: boolean;
  find: boolean;
  spatial_audio: boolean;
  wear_detection: boolean;
  high_quality: boolean;
  wind_noise: boolean;
  audio_share: boolean;
  ai: boolean;
}

export interface DeviceCapabilities {
  support_level: ProtocolSupportLevel;
  can_query_info: boolean;
  can_query_firmware: boolean;
  can_set_anc: boolean;
  can_set_anc_depth: boolean;
  can_set_eq: boolean;
  can_set_prompt_language: boolean;
  can_set_prompt_volume: boolean;
  can_set_game_mode: boolean;
  can_set_dual_link: boolean;
  can_set_spatial_audio: boolean;
  can_set_high_quality: boolean;
  can_set_wear_detection: boolean;
  can_factory_reset: boolean;
}

export interface DeviceSnapshot {
  id: string;
  device_name: string;
  device_unique_code: string;
  product_serial_no: string;
  mac_address: string;
  box_mac: string | null;
  protocol_type: number;
  protocol_name: string;
  rfcomm_channel: number;
  origin: DeviceOrigin;
  match_kind: CatalogMatchKind;
  connected_in_os: boolean;
  state_synced: boolean;
  connected: boolean;
  firmware_version: string;
  hardware_version: string;
  battery_left: number | null;
  battery_right: number | null;
  battery_box: number | null;
  battery_primary: number | null;
  has_box: boolean;
  in_box: boolean | null;
  is_over_ear_headphones: boolean;
  anc_mode: string;
  anc_depth: number;
  anc_depth_label: string;
  eq_mode: string;
  prompt_language: string;
  prompt_volume: number;
  wear_detection: boolean;
  game_mode: boolean;
  spatial_audio: boolean;
  dual_link: boolean;
  high_quality: boolean;
  wind_noise: boolean;
  audio_share: boolean;
  ai_enabled: boolean;
  features: FeatureSupport;
  capabilities: DeviceCapabilities;
}

export interface LogEntry {
  ts: string;
  level: string;
  message: string;
  details: Record<string, unknown>;
}

export interface StateSnapshot {
  scanning: boolean;
  connected: boolean;
  demo_mode: boolean;
  adapter: AdapterState;
  discovered_devices: DeviceSnapshot[];
  active_device: DeviceSnapshot | null;
  logs: LogEntry[];
}

export interface ManualConnectRequest {
  mac_address: string;
  protocol: "ug1" | "ug2" | "ug3";
  rfcomm_channel?: number | null;
  name?: string | null;
}

export interface RawCommandResult {
  sent_hex: string;
  received_hex: string;
}

export interface AppError {
  code: string;
  message: string;
  detail?: string | null;
}

export const EQ_PRESETS: ReadonlyArray<{ id: EqPreset; label: string }> = [
  { id: "classic", label: "Classic" },
  { id: "bass", label: "Bass" },
  { id: "pop", label: "Pop" },
  { id: "rock", label: "Rock" },
  { id: "jazz", label: "Jazz" },
  { id: "electronic", label: "Electronic" },
  { id: "classical", label: "Classical" },
  { id: "treble", label: "Treble" },
];
