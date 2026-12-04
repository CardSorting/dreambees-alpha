// [LAYER: DOMAIN]
//! Domain Interface contracts (`I<Name>`) and Domain types.
//! Core and Infrastructure depend strictly on these abstractions.

pub mod backup_engine;
pub mod cas_storage;
pub mod content_store;
pub mod env_validator;
pub mod job_queue;
pub mod joyride_cache;
pub mod state_reconciler;

pub use self::backup_engine::{IBackupEngine, IBackupEngine as IBackupManager};
pub use self::cas_storage::{ICasStorage, ICasStorage as ICasStore};
#[rustfmt::skip]
pub use self::content_store::{IContentStore, IContentStore as IFileContentStore, ItemFilter, StoreStats};
#[rustfmt::skip]
pub use self::env_validator::{DiskSpaceReport, EnvironmentReport, IEnvironmentValidator, IEnvironmentValidator as ISysInspector};
pub use self::job_queue::IJobQueue;
pub use self::joyride_cache::IJoyRideCache;
#[rustfmt::skip]
pub use self::state_reconciler::{ConsistencyAuditReport, IStateReconciler, IStateReconciler as IStateReconcilerStore};

pub use crate::domain::audit::{AuditOutcome, AuditRecord, AutonomousActionType};
pub use crate::domain::backup::{BackupManifest, BackupSummary};
pub use crate::domain::content::{compute_item_hash, ContentItem, ContentRevision, ContentStatus};
pub use crate::domain::health::{HealthCheckResult, HealthState, SystemDiagnostics};
pub use crate::domain::policy::{PublishingPolicy, ResourceLimits, RetentionPolicy};
pub use crate::domain::quarantine::{QuarantineEntry, QuarantineReason, QuarantineResolution};
