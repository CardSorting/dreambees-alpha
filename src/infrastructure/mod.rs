// [LAYER: INFRASTRUCTURE]
//! Infrastructure adapters: R2 coherence primitives and HEAV3NS-PRESS bridge.

pub mod press_bridge;
pub mod r2_coherence;

pub use press_bridge::PressBridge;
pub use r2_coherence::{acquire_lock_at, atomic_write_file, DiskFileLock};
