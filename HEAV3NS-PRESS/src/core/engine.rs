// [LAYER: CORE]
//! Autonomous Engine: The Continuous Supervisor of HEAV3NS-PRESS.
//! Coordinates self-governance, self-healing, self-administration, and self-preservation.

use std::sync::{Arc, Mutex};
use std::time::Instant;

use crate::core::content_service::ContentService;
use crate::core::joyride::JoyRideCache;
use crate::core::preservation::PreservationEngine;
use crate::core::queue::BroccoliQueueEngine;
use crate::core::self_healing::SelfHealingCoordinator;
use crate::domain::audit::{AuditOutcome, AuditRecord, AutonomousActionType};
use crate::domain::content::{ContentItem, ContentStatus};
use crate::domain::health::{HealthCheckResult, SystemDiagnostics};
use crate::domain::interfaces::{
    IBackupEngine, ICasStorage, IContentStore, IEnvironmentValidator, IJobQueue, IJoyRideCache,
    IStateReconciler,
};
use crate::domain::policy::{PublishingPolicy, ResourceLimits, RetentionPolicy};
use crate::plumbing::time::{format_iso8601, now_utc};

pub struct AutonomousEngine {
    store: Arc<Mutex<dyn IContentStore>>,
    cas: Arc<Mutex<dyn ICasStorage>>,
    backup: Arc<Mutex<dyn IBackupEngine>>,
    validator: Arc<dyn IEnvironmentValidator>,
    reconciler: Arc<Mutex<dyn IStateReconciler>>,
    content_service: Arc<ContentService>,
    self_healing: Arc<SelfHealingCoordinator>,
    preservation: Arc<PreservationEngine>,
    cache: Arc<Mutex<dyn IJoyRideCache>>,
    queue: Arc<Mutex<dyn IJobQueue>>,
    policy: PublishingPolicy,
    retention: RetentionPolicy,
    limits: ResourceLimits,
    start_time: Instant,
    ticks_total: u64,
    audit_trail: Arc<Mutex<Vec<AuditRecord>>>,
    diagnostics: Arc<Mutex<SystemDiagnostics>>,
}

impl AutonomousEngine {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        store: Arc<Mutex<dyn IContentStore>>,
        cas: Arc<Mutex<dyn ICasStorage>>,
        backup: Arc<Mutex<dyn IBackupEngine>>,
        validator: Arc<dyn IEnvironmentValidator>,
        reconciler: Arc<Mutex<dyn IStateReconciler>>,
        policy: PublishingPolicy,
        retention: RetentionPolicy,
        limits: ResourceLimits,
    ) -> Self {
        let cache = Arc::new(Mutex::new(JoyRideCache::new()));
        let queue = Arc::new(Mutex::new(BroccoliQueueEngine::new()));
        Self::with_cache_and_queue(
            store, cas, backup, validator, reconciler, policy, retention, limits, cache, queue,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn with_cache_and_queue(
        store: Arc<Mutex<dyn IContentStore>>,
        cas: Arc<Mutex<dyn ICasStorage>>,
        backup: Arc<Mutex<dyn IBackupEngine>>,
        validator: Arc<dyn IEnvironmentValidator>,
        reconciler: Arc<Mutex<dyn IStateReconciler>>,
        policy: PublishingPolicy,
        retention: RetentionPolicy,
        limits: ResourceLimits,
        cache: Arc<Mutex<dyn IJoyRideCache>>,
        queue: Arc<Mutex<dyn IJobQueue>>,
    ) -> Self {
        let content_service = Arc::new(ContentService::new(store.clone(), policy.clone()));
        let self_healing = Arc::new(SelfHealingCoordinator::new(
            store.clone(),
            cas.clone(),
            reconciler.clone(),
        ));
        let preservation = Arc::new(PreservationEngine::new(
            store.clone(),
            cas.clone(),
            backup.clone(),
            policy.clone(),
            retention.clone(),
        ));

        let diag = SystemDiagnostics::new(0);

        Self {
            store,
            cas,
            backup,
            validator,
            reconciler,
            content_service,
            self_healing,
            preservation,
            cache,
            queue,
            policy,
            retention,
            limits,
            start_time: Instant::now(),
            ticks_total: 0,
            audit_trail: Arc::new(Mutex::new(Vec::new())),
            diagnostics: Arc::new(Mutex::new(diag)),
        }
    }

    /// Access to high-level content operations.
    pub fn content_service(&self) -> Arc<ContentService> {
        self.content_service.clone()
    }

    /// Access to self-healing coordinator.
    pub fn self_healing(&self) -> Arc<SelfHealingCoordinator> {
        self.self_healing.clone()
    }

    /// Access to preservation engine.
    pub fn preservation(&self) -> Arc<PreservationEngine> {
        self.preservation.clone()
    }

    /// Access to JoyRide execution cache.
    pub fn cache(&self) -> Arc<Mutex<dyn IJoyRideCache>> {
        self.cache.clone()
    }

    /// Access to BroccoliQueue background job processor.
    pub fn queue(&self) -> Arc<Mutex<dyn IJobQueue>> {
        self.queue.clone()
    }

    /// Access to retention policy.
    pub fn retention(&self) -> &RetentionPolicy {
        &self.retention
    }

    /// Access to resource limits.
    pub fn limits(&self) -> &ResourceLimits {
        &self.limits
    }

    /// Access to backup engine.
    pub fn backup_engine(&self) -> Arc<Mutex<dyn IBackupEngine>> {
        self.backup.clone()
    }

    /// Access to state reconciler and quarantine ledger.
    pub fn reconciler(&self) -> Arc<Mutex<dyn IStateReconciler>> {
        self.reconciler.clone()
    }

    /// Bootstraps the autonomous system and seeds welcome content if empty.
    pub fn bootstrap(&mut self) -> Result<(), String> {
        // 1. Validate host environment
        let env_report = self.validator.validate_environment()?;
        if !env_report.system_healthy {
            return Err(format!(
                "Cannot bootstrap HEAV3NS-PRESS: environment unhealthy: {:?}",
                env_report.issues
            ));
        }

        // 2. Pre-seed welcome post if store is empty
        let count = {
            let store = self.store.lock().map_err(|e| e.to_string())?;
            store.storage_stats()?.total_items
        };

        if count == 0 {
            let welcome_body = r#"# Welcome to HEAV3NS-PRESS

## RUST-NATIVE. AUTONOMOUS. DEPLOY-AND-ABANDON.

HEAV3NS-PRESS is an aggressively compact, self-governing publishing infrastructure designed for long-term unattended operation.

### Autonomous Guarantees
- **Self-Governing:** Explicit policies, bounded behavior, automated lifecycle decisions.
- **Self-Healing:** Automatic state reconciliation, cryptographic bitrot detection, zero-loss quarantine.
- **Self-Administering:** Automatic storage compaction, resource management, zero manual maintenance.
- **Self-Preserving:** Cryptographically verified Merkle backups, portable Markdown exports.
- **Self-Observing:** Actionable diagnostics, zero-dependency health endpoints.

*Deploy. Abandon. Endure.*
"#;
            let mut welcome_item = ContentItem::new(
                "welcome",
                "Welcome to HEAV3NS-PRESS",
                welcome_body,
                "HEAV3NS-PRESS Autonomous Engine",
            )?;
            welcome_item.publish()?;
            self.policy.validate_item(&welcome_item)?;

            let initial_rev = welcome_item.to_initial_revision();
            let mut store = self.store.lock().map_err(|e| e.to_string())?;
            store.save_item(&welcome_item)?;
            store.save_revision(&initial_rev)?;

            self.record_audit(
                AutonomousActionType::BootstrapSystem,
                AuditOutcome::Success,
                "System bootstrapped and seeded with initial welcome post",
                true,
            );
        }

        // 3. Initial reconciliation
        self.tick()?;

        Ok(())
    }

    /// Executes a single autonomous operational cycle.
    pub fn tick(&mut self) -> Result<(), String> {
        self.ticks_total += 1;
        let now = now_utc();

        // 1. Environment & Resource Check
        let env_report = self.validator.validate_environment()?;
        let mut alerts = Vec::new();
        if env_report.disk.is_critical {
            alerts.push("Critical disk space threshold reached (<50MB available)".to_string());
        }

        // 2. Scheduled Publishing Automation
        let scheduled_to_publish: Vec<ContentItem> = {
            let store = self.store.lock().map_err(|e| e.to_string())?;
            let all = store.list_items(None)?;
            all.into_iter()
                .filter(|item| match item.status {
                    ContentStatus::Scheduled(target_time) => target_time <= now,
                    _ => false,
                })
                .collect()
        };

        let scheduled_count = scheduled_to_publish.len();
        for mut item in scheduled_to_publish {
            item.publish()?;
            let mut store = self.store.lock().map_err(|e| e.to_string())?;
            store.save_item(&item)?;
            self.record_audit(
                AutonomousActionType::ScheduledPublish {
                    item_id: item.id.clone(),
                    slug: item.slug.clone(),
                },
                AuditOutcome::Success,
                &format!("Scheduled item '{}' automatically published", item.slug),
                true,
            );
        }

        if scheduled_count > 0 {
            let mut cache = self.cache.lock().map_err(|e| e.to_string())?;
            cache.advance_generation();
        }

        // 3. State Reconciliation & Self-Healing
        let (recon_report, audit_logs) = self.self_healing.reconcile_and_heal()?;
        for log in audit_logs {
            let mut trail = self.audit_trail.lock().map_err(|e| e.to_string())?;
            trail.push(log);
        }

        // 4. Verified Storage Compaction
        let reclaimed = {
            let mut store = self.store.lock().map_err(|e| e.to_string())?;
            store.compact()?
        };
        if reclaimed > 1024 * 1024 {
            // Reclaimed > 1MB
            self.record_audit(
                AutonomousActionType::VerifiedStorageCompaction {
                    bytes_reclaimed: reclaimed,
                },
                AuditOutcome::Success,
                &format!("Compacted storage journal, reclaimed {reclaimed} bytes"),
                true,
            );
        }

        // 5. BroccoliQueue Stalled Lease Recovery & Retention Pruning
        let recovered_leases = {
            let mut q = self.queue.lock().map_err(|e| e.to_string())?;
            q.recover_stalled_leases()?
        };
        if recovered_leases > 0 {
            self.record_audit(
                AutonomousActionType::StateReconciliation {
                    items_checked: recovered_leases,
                    anomalies_found: 0,
                },
                AuditOutcome::Success,
                &format!("Recovered {recovered_leases} stalled BroccoliQueue worker leases"),
                true,
            );
        }

        {
            let mut q = self.queue.lock().map_err(|e| e.to_string())?;
            let retention_ms = 24 * 3600 * 1000;
            q.prune_terminal_jobs(retention_ms, 50)?;
            q.promote_delayed(None)?;
        }

        // 5b. Autonomous Background Queue Dispatcher (claims and processes up to 3 "system" jobs)
        let system_jobs = {
            let mut q = self.queue.lock().map_err(|e| e.to_string())?;
            if !q.is_paused("system") {
                q.claim_from_queue("system", "autonomous-supervisor", 3)?
            } else {
                Vec::new()
            }
        };

        for job in system_jobs {
            let action = job
                .payload
                .get("action")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let token = match &job.claim_token {
                Some(t) => t.clone(),
                None => continue,
            };

            let _now_iso = format_iso8601(&now);
            match action {
                "backup" => {
                    match self.preservation.create_verified_backup() {
                        Ok(backup_id) => {
                            let mut q = self.queue.lock().map_err(|e| e.to_string())?;
                            let _ = q.complete(
                                &job.id,
                                &token,
                                Some(serde_json::json!({ "backup_id": backup_id, "status": "verified" })),
                            );
                        }
                        Err(e) => {
                            let mut q = self.queue.lock().map_err(|e| e.to_string())?;
                            let _ = q.fail(&job.id, &token, &e);
                        }
                    }
                }
                "heal" | "reconcile" => match self.self_healing.reconcile_and_heal() {
                    Ok((rep, logs)) => {
                        for log in logs {
                            if let Ok(mut trail) = self.audit_trail.lock() {
                                trail.push(log);
                            }
                        }
                        let mut q = self.queue.lock().map_err(|e| e.to_string())?;
                        let _ = q.complete(
                            &job.id,
                            &token,
                            Some(serde_json::to_value(&rep).unwrap_or_default()),
                        );
                    }
                    Err(e) => {
                        let mut q = self.queue.lock().map_err(|e| e.to_string())?;
                        let _ = q.fail(&job.id, &token, &e);
                    }
                },
                "compact" => {
                    let res = {
                        let mut store = self.store.lock().map_err(|e| e.to_string())?;
                        store.compact()
                    };
                    match res {
                        Ok(reclaimed) => {
                            let mut q = self.queue.lock().map_err(|e| e.to_string())?;
                            let _ = q.complete(
                                &job.id,
                                &token,
                                Some(serde_json::json!({ "reclaimed_bytes": reclaimed })),
                            );
                        }
                        Err(e) => {
                            let mut q = self.queue.lock().map_err(|e| e.to_string())?;
                            let _ = q.fail(&job.id, &token, &e);
                        }
                    }
                }
                "cache_pressure" => {
                    let target = job
                        .payload
                        .get("target_bytes")
                        .and_then(|v| v.as_u64())
                        .map(|b| b as usize);
                    let mut c = self.cache.lock().map_err(|e| e.to_string())?;
                    let evicted = c.handle_memory_pressure(target);
                    let mut q = self.queue.lock().map_err(|e| e.to_string())?;
                    let _ = q.complete(
                        &job.id,
                        &token,
                        Some(serde_json::json!({ "evicted_entries": evicted })),
                    );
                }
                "purge_expired_cache" => {
                    let mut c = self.cache.lock().map_err(|e| e.to_string())?;
                    let evicted = c.purge_expired();
                    let mut q = self.queue.lock().map_err(|e| e.to_string())?;
                    let _ = q.complete(
                        &job.id,
                        &token,
                        Some(serde_json::json!({ "purged_entries": evicted })),
                    );
                }
                _ => {
                    let mut q = self.queue.lock().map_err(|e| e.to_string())?;
                    let _ = q.complete(
                        &job.id,
                        &token,
                        Some(serde_json::json!({ "notice": "noop_system_task" })),
                    );
                }
            }
        }

        // 6. JoyRide Cache Generational Drift & Memory Pressure
        if scheduled_count > 0 || recon_report.corrupted_count > 0 {
            let mut c = self.cache.lock().map_err(|e| e.to_string())?;
            c.advance_generation();
        }

        {
            let mut c = self.cache.lock().map_err(|e| e.to_string())?;
            c.handle_memory_pressure(None);
        }

        // 7. Update Diagnostics & Metrics
        let stats = {
            let store = self.store.lock().map_err(|e| e.to_string())?;
            store.storage_stats()?
        };

        let quarantine_count = {
            let rec = self.reconciler.lock().map_err(|e| e.to_string())?;
            rec.list_quarantine()?.len()
        };

        let cas_bytes = {
            let cas = self.cas.lock().map_err(|e| e.to_string())?;
            cas.total_bytes()
        };

        let cas_blobs = {
            let cas = self.cas.lock().map_err(|e| e.to_string())?;
            cas.list_blobs()?.len()
        };

        let cache_stats = {
            let c = self.cache.lock().map_err(|e| e.to_string())?;
            c.stats()
        };

        let queue_stats = {
            let q = self.queue.lock().map_err(|e| e.to_string())?;
            q.stats(None)
        };

        let mut diag = self.diagnostics.lock().map_err(|e| e.to_string())?;
        diag.uptime_seconds = self.start_time.elapsed().as_secs();
        diag.total_items = stats.total_items;
        diag.published_items = stats.published_items;
        diag.quarantined_items = quarantine_count;
        diag.cas_blobs = cas_blobs;
        diag.total_storage_bytes = stats.data_file_bytes + cas_bytes;
        diag.autonomous_ticks_total = self.ticks_total;
        diag.last_tick_at = Some(now);
        diag.active_alerts = alerts;
        diag.cache_stats = Some(cache_stats);
        diag.queue_stats = Some(queue_stats);

        diag.checks = vec![
            HealthCheckResult {
                name: "filesystem_write".to_string(),
                healthy: env_report.filesystem_writable,
                message: if env_report.filesystem_writable {
                    "Storage directory writable".to_string()
                } else {
                    "Storage directory write failure".to_string()
                },
                timestamp: now,
            },
            HealthCheckResult {
                name: "disk_headroom".to_string(),
                healthy: !env_report.disk.is_critical,
                message: format!(
                    "{} MB available on disk",
                    env_report.disk.available_bytes / (1024 * 1024)
                ),
                timestamp: now,
            },
            HealthCheckResult {
                name: "integrity_audit".to_string(),
                healthy: recon_report.corrupted_count == 0,
                message: format!(
                    "{}/{} content records intact",
                    recon_report.intact_count, recon_report.total_audited
                ),
                timestamp: now,
            },
        ];

        diag.recalculate_state();

        Ok(())
    }

    /// Retrieves current system diagnostics.
    pub fn diagnostics(&self) -> Result<SystemDiagnostics, String> {
        let diag = self.diagnostics.lock().map_err(|e| e.to_string())?;
        Ok(diag.clone())
    }

    /// Retrieves recent autonomous audit trail entries.
    pub fn audit_log(&self) -> Result<Vec<AuditRecord>, String> {
        let trail = self.audit_trail.lock().map_err(|e| e.to_string())?;
        Ok(trail.clone())
    }

    fn record_audit(
        &self,
        action: AutonomousActionType,
        outcome: AuditOutcome,
        details: &str,
        verified: bool,
    ) {
        let log = AuditRecord::new(action, outcome, details, verified);
        if let Ok(mut trail) = self.audit_trail.lock() {
            trail.push(log);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::HealthState;
    use crate::infrastructure::backup_manager::BackupManager;
    use crate::infrastructure::cas_store::CasStore;
    use crate::infrastructure::file_store::FileContentStore;
    use crate::infrastructure::state_reconciler::StateReconciler;
    use crate::infrastructure::sys_inspector::SysInspector;
    use tempfile::tempdir;

    #[test]
    fn test_autonomous_bootstrap_and_scheduled_publish() {
        let dir = tempdir().unwrap();
        let store = Arc::new(Mutex::new(
            FileContentStore::new(dir.path().join("data")).unwrap(),
        ));
        let cas = Arc::new(Mutex::new(CasStore::new(dir.path().join("cas")).unwrap()));
        let backup = Arc::new(Mutex::new(
            BackupManager::new(dir.path().join("backups")).unwrap(),
        ));
        let reconciler = Arc::new(Mutex::new(
            StateReconciler::new(dir.path().join("quarantine")).unwrap(),
        ));
        let validator = Arc::new(SysInspector::new(dir.path()));

        let mut engine = AutonomousEngine::new(
            store.clone(),
            cas,
            backup,
            validator,
            reconciler,
            PublishingPolicy::default(),
            RetentionPolicy::default(),
            ResourceLimits::default(),
        );

        // Bootstrap seeds welcome post
        engine.bootstrap().unwrap();
        let diag = engine.diagnostics().unwrap();
        assert_eq!(diag.state, HealthState::Green);
        assert_eq!(diag.total_items, 1);
        assert_eq!(diag.published_items, 1);

        // Schedule a future post
        let content_svc = engine.content_service();
        let past_time = now_utc() - chrono::Duration::seconds(10);
        let scheduled = content_svc
            .create_draft("scheduled-item", "Scheduled Item", "Body", "Admin")
            .unwrap();

        // Put in scheduled state with past time
        {
            let mut s = store.lock().unwrap();
            let mut item = s.get_item(&scheduled.id).unwrap().unwrap();
            item.status = ContentStatus::Scheduled(past_time);
            s.save_item(&item).unwrap();
        }

        // Run autonomous tick: must detect and auto-publish!
        engine.tick().unwrap();

        let item_after = content_svc.get_by_slug("scheduled-item").unwrap().unwrap();
        assert!(item_after.is_publicly_visible());
    }
}
