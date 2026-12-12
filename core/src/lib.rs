pub mod catalog;
pub mod device;
pub mod protocol;
pub mod service;
pub mod transport;

pub use catalog::{catalog_device_for_name, demo_devices, manual_device, normalize_mac_address};
pub use device::{
    AdapterState, CatalogMatchKind, Device, DeviceOrigin, DeviceSnapshot, LogEntry, StateSnapshot,
    apply_response_to_device, apply_unsolicited_frame_to_device,
};
pub use protocol::{
    AncDepth, AncMode, DecodedFrame, DeviceCapabilities, EqPreset, FeatureSupport, PromptLanguage,
    ProtocolCommand, ProtocolDefinition, ProtocolFacade, ProtocolSupportLevel, ProtocolType,
    UgProtocolFacade, parse_anc_input,
};
pub use service::{DeviceService, ManualConnectOptions, RawCommandResult, ServiceEvent};
pub use transport::{
    BluetoothBackend, DiscoveredBluetoothDevice, DiscoveryProbe, FramingMode, ProtocolTransport,
    RfcommStream, Transport, TransportTarget, UnsolicitedCallback, default_platform_transport,
};
