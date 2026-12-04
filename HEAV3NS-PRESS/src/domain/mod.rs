// [LAYER: DOMAIN]
//! Pure Domain layer: business models, policies, state machines, and interface contracts.
//! 0% I/O invariant strictly enforced.

pub mod audit;
pub mod backup;
pub mod content;
pub mod health;
pub mod interfaces;
pub mod joyride;
pub mod policy;
pub mod quarantine;
pub mod queue;

pub use self::audit::{AuditOutcome, AuditRecord, AutonomousActionType};
pub use self::backup::{BackupManifest, BackupSummary};
pub use self::content::{compute_item_hash, ContentItem, ContentRevision, ContentStatus};
pub use self::health::{HealthCheckResult, HealthState, SystemDiagnostics};
pub use self::interfaces::*;
pub use self::joyride::{
    AdmissionPolicy, CacheKeyBuilder, JoyRideEntry, JoyRideExplanation, JoyRideKind, JoyRideStats,
};
pub use self::policy::{PublishingPolicy, ResourceLimits, RetentionPolicy};
pub use self::quarantine::{QuarantineEntry, QuarantineReason, QuarantineResolution};
pub use self::queue::{JobRecord, JobState, QueueOptions, QueueStats};
