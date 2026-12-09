// [LAYER: CORE]
//! Core application orchestration layer.

pub mod capability_adapter;
pub mod lookup;
pub mod store_service;

pub use capability_adapter::AlphaCapabilityAdapter;
pub use lookup::{
    GalxLookupKernel, HybridComposeRequest, HybridComposeResponse, HybridConfigUpdate,
    HybridModelInfo, HybridTelemetry, PseudoInferenceEngine, PseudoInferenceRequest,
    PseudoInferenceResponse, WeightEngineStatus,
};
pub use store_service::StoreService;
