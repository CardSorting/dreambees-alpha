// [LAYER: INFRASTRUCTURE]
//! Infrastructure adapters: R2 coherence primitives, HEAV3NS-PRESS bridge,
//! and embedded HEAV3NS-MICRO zero-LLM runtime bridge.

pub mod byok_reviews;
pub mod byok_vault;
pub mod luna_client;
pub mod micro_bridge;
pub mod press_bridge;
pub mod providers;
pub mod r2_coherence;
pub mod sunburst_client;
pub mod vision_backbone;

pub use byok_reviews::{load_byok_model_reviews, save_byok_model_reviews, MAX_BYOK_MODEL_REVIEWS};
pub use byok_vault::{
    delete_byok_vault, load_byok_vault, save_byok_vault, PersistedByokChannel, PersistedByokConfig,
};
pub use luna_client::{LunaClient, LunaConsultRequest, LunaConsultResult};
pub use micro_bridge::{
    build_weights_from_r2_shards, load_cached_weights, save_cached_weights, weight_cache_path,
    MicroInferenceTurn, MicroRuntimeBridge, MicroSession, MicroSessionSummary, MicroTraceStep,
};
pub use press_bridge::PressBridge;
pub use providers::{
    ByokProviderAdapter, ByokProviderFactory, ByokProviderRouter, RegisteredProviderSummary,
};
pub use r2_coherence::{
    acquire_lock_at, atomic_backup_existing, atomic_write_file, atomic_write_stream,
    cleanup_stale_temp_files, disk_free_bytes, fsync_dir, DiskFileLock,
};
pub use sunburst_client::{
    SunburstApiUsage, SunburstClient, SunburstClientConfig, SunburstGenerateRequest,
    SunburstGenerateResult,
};
pub use vision_backbone::{
    pretrained_cosine, validate_pretrained_embedding, CrossModalBackboneStatus,
    CrossModalImageEmbedding, CrossModalTextEmbedding, PretrainedImageEncoding,
    PretrainedSemanticLabel, PretrainedSemanticVision, PretrainedVisionClient,
    VisionBackboneStatus,
};
