// [LAYER: DOMAIN]
//! Autonomous Action Audit Trail.
//! Records all self-governing, self-healing, and self-preserving actions for full observability.
//! Pure Domain module with 0% I/O.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::plumbing::id::generate_id;
use crate::plumbing::time::now_utc;

/// Distinct category of autonomous action taken by the engine.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum AutonomousActionType {
    BootstrapSystem,
    ScheduledPublish {
        item_id: String,
        slug: String,
    },
    SelfRepairRevisionRollback {
        item_id: String,
        restored_revision_id: String,
    },
    QuarantineIsolation {
        item_id: String,
        reason: String,
    },
    VerifiedStorageCompaction {
        bytes_reclaimed: u64,
    },
    PreservationBackupCreated {
        backup_id: String,
        merkle_root: String,
    },
    OrphanedBlobPruned {
        blob_hash: String,
    },
    StateReconciliation {
        items_checked: usize,
        anomalies_found: usize,
    },
}

/// Outcome of the autonomous action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AuditOutcome {
    Success,
    Degraded,
    Failed,
    RolledBack,
}

/// An immutable event in the autonomous audit trail.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditRecord {
    pub id: String,
    pub action: AutonomousActionType,
    pub outcome: AuditOutcome,
    pub details: String,
    pub timestamp: DateTime<Utc>,
    pub verified: bool,
}

impl AuditRecord {
    pub fn new(
        action: AutonomousActionType,
        outcome: AuditOutcome,
        details: &str,
        verified: bool,
    ) -> Self {
        Self {
            id: generate_id("aud"),
            action,
            outcome,
            details: details.to_string(),
            timestamp: now_utc(),
            verified,
        }
    }
}
