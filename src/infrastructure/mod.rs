// [LAYER: INFRASTRUCTURE]
//! Infrastructure adapters: R2 coherence primitives, HEAV3NS-PRESS bridge,
//! and embedded HEAV3NS-MICRO zero-LLM runtime bridge.

pub mod micro_bridge;
pub mod press_bridge;
pub mod r2_coherence;

pub use micro_bridge::{
    build_weights_from_r2_shards, load_cached_weights, save_cached_weights, weight_cache_path,
    MicroInferenceTurn, MicroRuntimeBridge, MicroSession, MicroSessionSummary, MicroTraceStep,
};
pub use press_bridge::PressBridge;
pub use r2_coherence::{
    acquire_lock_at, atomic_backup_existing, atomic_write_file, atomic_write_stream,
    cleanup_stale_temp_files, disk_free_bytes, fsync_dir, DiskFileLock,
};
