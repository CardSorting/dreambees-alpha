// [LAYER: DOMAIN]
//! Formal trait contract for State Reconciliation and Quarantine Isolation.
//! Pure Domain abstraction (0% I/O, no concrete dependencies).

use crate::domain::quarantine::QuarantineEntry;

/// Summary of an integrity audit across content items, revisions, and CAS blobs.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct ConsistencyAuditReport {
    pub total_audited: usize,
    pub intact_count: usize,
    pub corrupted_count: usize,
    pub missing_cas_references: Vec<String>,
    pub corrupted_item_ids: Vec<String>,
    pub orphaned_cas_blobs: Vec<String>,
    pub issues: Vec<String>,
}

/// Abstract contract for self-healing state reconciliation and quarantine storage.
pub trait IStateReconciler: Send + Sync {
    /// Isolates a corrupted content payload to quarantine ledger without deleting it.
    fn isolate_to_quarantine(&mut self, entry: &QuarantineEntry) -> Result<(), String>;

    /// Lists active quarantine entries.
    fn list_quarantine(&self) -> Result<Vec<QuarantineEntry>, String>;

    /// Resolves an entry in quarantine after successful restoration.
    fn resolve_quarantine(
        &mut self,
        id: &str,
        resolution: crate::domain::quarantine::QuarantineResolution,
    ) -> Result<bool, String>;
}
