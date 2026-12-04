<!-- [LAYER: UI] -->
# Public Rust API Reference (`heav3ns_press`)

<p align="center">
  <a href="README.md">API Hub</a> ·
  <a href="../PROJECT_MAP.md">Project Map</a> ·
  <a href="../wiki/rust-recipes.md">Rust Recipes</a> ·
  <a href="cli.md">CLI Reference</a>
</p>

Documentation for the public Rust library interface of the `heav3ns-press` crate (`src/lib.rs`).

---

## 1. Domain Interfaces (`src/domain/interfaces/`)

Formal trait contracts for dependency inversion:

### `IContentStore`
```rust
pub trait IContentStore: Send + Sync {
    fn get_item(&self, slug: &str) -> Result<Option<ContentItem>, StoreError>;
    fn put_item(&self, item: &ContentItem) -> Result<(), StoreError>;
    fn list_items(&self) -> Result<Vec<ContentItem>, StoreError>;
    fn list_scheduled(&self, now_utc: &str) -> Result<Vec<ContentItem>, StoreError>;
    fn delete_item(&self, slug: &str) -> Result<bool, StoreError>;
    fn get_revisions(&self, slug: &str) -> Result<Vec<ContentRevision>, StoreError>;
    fn add_revision(&self, slug: &str, revision: &ContentRevision) -> Result<(), StoreError>;
}
```

### `ICasStorage`
```rust
pub trait ICasStorage: Send + Sync {
    fn put_blob(&self, data: &[u8]) -> Result<String, CasError>;
    fn get_blob(&self, hash: &str) -> Result<Option<Vec<u8>>, CasError>;
    fn verify_blob_integrity(&self, hash: &str) -> Result<bool, CasError>;
    fn delete_blob(&self, hash: &str) -> Result<bool, CasError>;
    fn list_blobs(&self) -> Result<Vec<String>, CasError>;
}
```

### `IEnvironmentValidator`
```rust
pub trait IEnvironmentValidator: Send + Sync {
    fn check_environment(&self, path: &Path) -> Result<EnvironmentReport, EnvironmentError>;
}
```

### `IBackupEngine`
```rust
pub trait IBackupEngine: Send + Sync {
    fn create_backup(&self, manifest: &BackupManifest) -> Result<String, BackupError>;
    fn list_backups(&self) -> Result<Vec<BackupManifest>, BackupError>;
    fn restore_backup(&self, backup_id: &str) -> Result<(), BackupError>;
    fn verify_backup(&self, backup_id: &str) -> Result<bool, BackupError>;
}
```

### `IStateReconciler`
```rust
pub trait IStateReconciler: Send + Sync {
    fn record_quarantine(&self, record: &QuarantineRecord, raw_payload: &[u8]) -> Result<(), ReconcilerError>;
    fn list_quarantined(&self) -> Result<Vec<QuarantineRecord>, ReconcilerError>;
    fn resolve_quarantine(&self, id: &str) -> Result<bool, ReconcilerError>;
}
```

### `IJoyRideCache`
```rust
pub trait IJoyRideCache: Send + Sync {
    fn get(&mut self, key: &str) -> Option<String>;
    fn put(&mut self, key: &str, kind: JoyRideKind, value: String, ttl_seconds: Option<u64>, scope: Option<&str>, owner_task_id: Option<&str>) -> Result<(), String>;
    fn put_with_tags(&mut self, key: &str, kind: JoyRideKind, value: String, ttl_seconds: Option<u64>, scope: Option<&str>, owner_task_id: Option<&str>, tags: Vec<String>) -> Result<(), String>;
    fn has(&self, key: &str) -> bool;
    fn inspect(&self, key: &str) -> Option<JoyRideEntry>;
    fn explain(&self, key: &str) -> Option<JoyRideExplanation>;
    fn invalidate(&mut self, key: &str) -> bool;
    fn invalidate_prefix(&mut self, prefix: &str) -> usize;
    fn invalidate_tag(&mut self, tag: &str) -> usize;
    fn invalidate_scope(&mut self, scope: &str) -> usize;
    fn flush_task(&mut self, task_id: &str) -> usize;
    fn invalidate_kind(&mut self, kind: JoyRideKind) -> usize;
    fn mark_stale(&mut self, key: &str) -> bool;
    fn purge_expired(&mut self) -> usize;
    fn advance_generation(&mut self) -> u64;
    fn handle_memory_pressure(&mut self, target_bytes: Option<usize>) -> usize;
    fn keys(&self, prefix: Option<&str>) -> Vec<String>;
    fn stats(&self) -> JoyRideStats;
    fn clear(&mut self);
}
```

### `IJobQueue`
```rust
pub trait IJobQueue: Send + Sync {
    fn enqueue(&mut self, queue_name: &str, payload: Value, priority: Option<i32>, delay_ms: Option<u64>, idempotency_key: Option<&str>) -> Result<String, String>;
    fn claim(&mut self, worker_id: &str, limit: usize) -> Result<Vec<JobRecord>, String>;
    fn renew_lease(&mut self, job_id: &str, claim_token: &str, extension_ms: u64) -> Result<(), String>;
    fn update_progress(&mut self, job_id: &str, claim_token: &str, progress: u8, message: Option<&str>) -> Result<(), String>;
    fn complete(&mut self, job_id: &str, claim_token: &str, result: Option<Value>) -> Result<(), String>;
    fn fail(&mut self, job_id: &str, claim_token: &str, error: &str) -> Result<JobState, String>;
    fn retry(&mut self, job_id: &str) -> Result<JobRecord, String>;
    fn retry_all_failed(&mut self, queue_name: Option<&str>) -> Result<usize, String>;
    fn drain(&mut self, queue_name: &str) -> Result<usize, String>;
    fn cancel(&mut self, job_id: &str) -> Result<(), String>;
    fn pause(&mut self, queue_name: &str);
    fn resume(&mut self, queue_name: &str);
    fn is_paused(&self, queue_name: &str) -> bool;
    fn recover_stalled_leases(&mut self) -> Result<usize, String>;
    fn prune_terminal_jobs(&mut self, retention_ms: u64, limit: usize) -> Result<usize, String>;
    fn get_job(&self, job_id: &str) -> Option<JobRecord>;
    fn list_jobs(&self, queue_name: Option<&str>, state: Option<JobState>, limit: usize) -> Vec<JobRecord>;
    fn stats(&self, queue_name: Option<&str>) -> QueueStats;
}
```

---

## 2. Core Orchestrators (`src/core/`)

### `JoyRideCache`
Bounded in-memory execution cache implementing `IJoyRideCache`.

### `BroccoliQueueEngine`
High-throughput background task processor implementing `IJobQueue`.

### `AutonomousEngine`
The continuous background supervisor daemon.
```rust
pub struct AutonomousEngine { /* fields private */ }

impl AutonomousEngine {
    pub fn new(
        content_store: Arc<dyn IContentStore>,
        cas_store: Arc<dyn ICasStorage>,
        validator: Arc<dyn IEnvironmentValidator>,
        reconciler: Arc<dyn IStateReconciler>,
    ) -> Self;

    pub async fn tick(&self) -> Result<TickReport, EngineError>;
    pub async fn run_loop(&self, interval: Duration, shutdown: CancellationToken) -> Result<(), EngineError>;
}
```

### `ContentService`
High-level content operations and policy validation.
```rust
pub struct ContentService { /* fields private */ }

impl ContentService {
    pub fn create_post(&self, req: CreatePostRequest) -> Result<ContentItem, ContentServiceError>;
    pub fn get_post(&self, slug: &str) -> Result<Option<ContentItem>, ContentServiceError>;
    pub fn list_posts(&self, filter: Option<ContentStatus>) -> Result<Vec<ContentItem>, ContentServiceError>;
    pub fn rollback(&self, slug: &str, revision_num: u64) -> Result<ContentItem, ContentServiceError>;
}
```

