// [LAYER: CORE]
//! Autonomous Self-Healing Coordinator.
//! Detects bitrot, reconciles broken state, rolls back to verified revisions,
//! and isolates irrecoverable corruption into Quarantine without data loss.

use std::sync::{Arc, Mutex};

use crate::domain::audit::{AuditOutcome, AuditRecord, AutonomousActionType};
use crate::domain::interfaces::{
    ConsistencyAuditReport, ICasStorage, IContentStore, IStateReconciler,
};
use crate::domain::quarantine::{QuarantineEntry, QuarantineReason};

pub struct SelfHealingCoordinator {
    store: Arc<Mutex<dyn IContentStore>>,
    cas: Arc<Mutex<dyn ICasStorage>>,
    reconciler: Arc<Mutex<dyn IStateReconciler>>,
}

impl SelfHealingCoordinator {
    pub fn new(
        store: Arc<Mutex<dyn IContentStore>>,
        cas: Arc<Mutex<dyn ICasStorage>>,
        reconciler: Arc<Mutex<dyn IStateReconciler>>,
    ) -> Self {
        Self {
            store,
            cas,
            reconciler,
        }
    }

    /// Performs a full integrity audit and autonomous state reconciliation.
    /// Follows the Proof-Before-Mutation law: Audit -> MutationPlan -> Execute -> Verify.
    pub fn reconcile_and_heal(&self) -> Result<(ConsistencyAuditReport, Vec<AuditRecord>), String> {
        let mut report = ConsistencyAuditReport::default();
        let mut audit_logs = Vec::new();

        let mut store = self.store.lock().map_err(|e| e.to_string())?;
        let items = store.list_items(None)?;
        report.total_audited = items.len();

        for mut item in items {
            // Check cryptographic integrity of current item
            if item.verify_integrity() {
                report.intact_count += 1;
            } else {
                report.corrupted_count += 1;
                report.corrupted_item_ids.push(item.id.clone());

                // Self-Healing Plan:
                // 1. Attempt recovery from latest verified revision
                if let Some(valid_rev) = store.get_latest_valid_revision(&item.id)? {
                    let old_version = item.version;
                    item.restore_from_revision(&valid_rev);

                    // Post-mutation verification
                    if item.verify_integrity() {
                        store.save_item(&item)?;

                        let log = AuditRecord::new(
                            AutonomousActionType::SelfRepairRevisionRollback {
                                item_id: item.id.clone(),
                                restored_revision_id: valid_rev.id.clone(),
                            },
                            AuditOutcome::Success,
                            &format!(
                                "Corrupted item '{}' successfully restored to valid revision {} (was version {})",
                                item.slug, valid_rev.version, old_version
                            ),
                            true,
                        );
                        audit_logs.push(log);
                        report.intact_count += 1;
                        continue;
                    }
                }

                // 2. If no valid revision exists, isolate to quarantine (NEVER silently destroy)
                let raw_payload = serde_json::to_string(&item).unwrap_or_default();
                let quarantine_entry = QuarantineEntry::new(
                    &item.id,
                    QuarantineReason::HashMismatch {
                        expected: item.sha256_hash.clone(),
                        computed: crate::domain::content::compute_item_hash(
                            &item.slug,
                            &item.title,
                            &item.body,
                        ),
                    },
                    &raw_payload,
                );

                let mut rec = self.reconciler.lock().map_err(|e| e.to_string())?;
                rec.isolate_to_quarantine(&quarantine_entry)?;

                // Remove corrupted record from active store so it cannot infect readers or loop quarantine
                store.delete_item(&item.id)?;

                let log = AuditRecord::new(
                    AutonomousActionType::QuarantineIsolation {
                        item_id: item.id.clone(),
                        reason: "Irrecoverable hash mismatch; isolated with raw payload preserved"
                            .to_string(),
                    },
                    AuditOutcome::Degraded,
                    &format!("Item '{}' quarantined for forensic review", item.slug),
                    true,
                );
                audit_logs.push(log);
            }
        }

        // Check CAS blobs
        let cas = self.cas.lock().map_err(|e| e.to_string())?;
        let corrupt_blobs = cas.audit_all_blobs()?;
        for blob in corrupt_blobs {
            report
                .issues
                .push(format!("Corrupt CAS blob detected: {blob}"));
            audit_logs.push(AuditRecord::new(
                AutonomousActionType::QuarantineIsolation {
                    item_id: blob.clone(),
                    reason: "CAS blob bitrot detected".to_string(),
                },
                AuditOutcome::Degraded,
                &format!("Bitrot detected in CAS blob {blob}"),
                false,
            ));
        }

        Ok((report, audit_logs))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::content::ContentItem;
    use crate::domain::interfaces::IContentStore;
    use crate::infrastructure::cas_store::CasStore;
    use crate::infrastructure::file_store::FileContentStore;
    use crate::infrastructure::state_reconciler::StateReconciler;
    use tempfile::tempdir;

    #[test]
    fn test_self_healing_from_valid_revision() {
        let dir = tempdir().unwrap();
        let store = Arc::new(Mutex::new(
            FileContentStore::new(dir.path().join("data")).unwrap(),
        ));
        let cas = Arc::new(Mutex::new(CasStore::new(dir.path().join("cas")).unwrap()));
        let reconciler = Arc::new(Mutex::new(
            StateReconciler::new(dir.path().join("quarantine")).unwrap(),
        ));

        let coordinator = SelfHealingCoordinator::new(store.clone(), cas, reconciler);

        // 1. Create item and revision
        let mut item = ContentItem::new("heal-me", "Valid Title", "Valid Body", "Admin").unwrap();
        let rev = item.to_initial_revision();
        {
            let mut s = store.lock().unwrap();
            s.save_item(&item).unwrap();
            s.save_revision(&rev).unwrap();
        }

        // 2. Corrupt the item's body on disk directly (simulating disk bitrot)
        item.body = "CORRUPTED CONTENT DIRECT EDIT".to_string();
        // Do not update hash!
        {
            let mut s = store.lock().unwrap();
            s.save_item(&item).unwrap();
        }

        // 3. Run self-healing
        let (report, logs) = coordinator.reconcile_and_heal().unwrap();
        assert_eq!(report.corrupted_count, 1);
        assert!(!logs.is_empty());
        assert_eq!(logs[0].outcome, AuditOutcome::Success);

        // 4. Verify item was restored to valid revision
        let s = store.lock().unwrap();
        let healed = s.get_item_by_slug("heal-me").unwrap().unwrap();
        assert_eq!(healed.body, "Valid Body");
        assert!(healed.verify_integrity());
    }
}
