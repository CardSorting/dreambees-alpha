// [LAYER: INFRASTRUCTURE]
//! Infrastructure layer: concrete I/O adapters implementing Domain interface contracts.
//! Cannot import ui or core.

pub mod backup_manager;
pub mod cas_store;
pub mod file_store;
pub mod state_reconciler;
pub mod sys_inspector;

pub use self::backup_manager::BackupManager;
pub use self::cas_store::CasStore;
pub use self::file_store::FileContentStore;
pub use self::state_reconciler::StateReconciler;
pub use self::sys_inspector::SysInspector;
