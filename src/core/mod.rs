// [LAYER: CORE]
//! Core application orchestration layer.

pub mod lookup;
pub mod store_service;

pub use lookup::{
    GalxLookupKernel, HybridComposeRequest, HybridComposeResponse, HybridConfigUpdate,
    HybridModelInfo, HybridTelemetry, PseudoInferenceEngine, PseudoInferenceRequest,
    PseudoInferenceResponse, WeightEngineStatus,
};
pub use store_service::StoreService;
