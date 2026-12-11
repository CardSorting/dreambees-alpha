// [LAYER: CORE]
//! Core application orchestration layer.

pub mod capability_adapter;
pub mod lookup;
pub mod store_service;

pub use capability_adapter::{AlphaCapabilityAdapter, CacheHitStatus};
pub use lookup::{
    ByokChannelConfigUpdate, ByokChannelInfo, ByokChannelVerifyRequest, ByokOverview,
    CreateByokModelExperienceRequest, GalxLookupKernel, HybridComposeRequest,
    HybridComposeResponse, HybridConfigUpdate, HybridModelInfo, HybridTelemetry,
    HybridVerifyRequest, PseudoInferenceEngine, PseudoInferenceRequest, PseudoInferenceResponse,
    WeightEngineStatus,
};
pub use store_service::StoreService;
