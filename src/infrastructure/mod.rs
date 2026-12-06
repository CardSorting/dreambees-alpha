// [LAYER: INFRASTRUCTURE]
//! Infrastructure adapters: R2 coherence primitives and HEAV3NS-PRESS bridge.

pub mod press_bridge;
pub mod r2_coherence;

pub use press_bridge::PressBridge;
pub use r2_coherence::{
    acquire_lock_at, atomic_backup_existing, atomic_write_file, atomic_write_stream,
    cleanup_stale_temp_files, disk_free_bytes, fsync_dir, DiskFileLock,
};
