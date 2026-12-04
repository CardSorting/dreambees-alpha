// [LAYER: DOMAIN]
//! Self-Healing Safety: Quarantine Ledger and Forensics.
//! Guarantees that self-healing NEVER silently deletes or conceals corrupt data.
//! Pure Domain module with 0% I/O.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::plumbing::id::generate_id;
use crate::plumbing::time::now_utc;

/// Detailed classification of why a record was quarantined.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum QuarantineReason {
    HashMismatch { expected: String, computed: String },
    CorruptedRecord { details: String },
    DanglingCasReference { missing_hash: String },
    InterruptedWrite { partial_bytes: usize },
}

/// Status of the quarantined entity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum QuarantineResolution {
    /// Awaiting review or automated revision restoration.
    Pending,
    /// Successfully recovered by rolling back to verified previous revision.
    RestoredFromRevision { revision_id: String },
    /// Marked as permanently corrupt but preserved safely on disk for forensic audit.
    PreservedForForensics,
}

/// An immutable record in the quarantine ledger.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuarantineEntry {
    pub id: String,
    pub item_id: String,
    pub reason: QuarantineReason,
    pub raw_payload: String,
    pub isolated_at: DateTime<Utc>,
    pub resolution: QuarantineResolution,
}

impl QuarantineEntry {
    /// Creates a new quarantine entry with complete forensic evidence preserved.
    pub fn new(item_id: &str, reason: QuarantineReason, raw_payload: &str) -> Self {
        Self {
            id: generate_id("quar"),
            item_id: item_id.to_string(),
            reason,
            raw_payload: raw_payload.to_string(),
            isolated_at: now_utc(),
            resolution: QuarantineResolution::Pending,
        }
    }

    /// Marks the quarantine entry resolved via revision rollback.
    pub fn mark_restored(&mut self, revision_id: &str) {
        self.resolution = QuarantineResolution::RestoredFromRevision {
            revision_id: revision_id.to_string(),
        };
    }
}
