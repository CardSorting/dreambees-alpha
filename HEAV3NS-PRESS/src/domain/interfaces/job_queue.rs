// [LAYER: DOMAIN]
//! Domain Interface contract for the BroccoliQueue background execution substrate.
//! Core and UI depend on this abstraction. 0% I/O invariant strictly enforced.

use crate::domain::queue::{JobRecord, JobState, QueueStats};

/// Formal trait contract for the BroccoliQueue background job processor.
pub trait IJobQueue: Send + Sync {
    /// Enqueues a new background task, returning the assigned job ID.
    fn enqueue(
        &mut self,
        queue_name: &str,
        payload: serde_json::Value,
        priority: Option<i32>,
        delay_ms: Option<u64>,
        idempotency_key: Option<&str>,
    ) -> Result<String, String>;

    /// Claims up to `limit` waiting/delayed jobs for a worker across all unpaused queues.
    fn claim(&mut self, worker_id: &str, limit: usize) -> Result<Vec<JobRecord>, String>;

    /// Claims up to `limit` waiting/delayed jobs specifically from the designated queue namespace.
    fn claim_from_queue(
        &mut self,
        queue_name: &str,
        worker_id: &str,
        limit: usize,
    ) -> Result<Vec<JobRecord>, String>;

    /// Renews an active worker lease (heartbeat) guarded by fencing token.
    fn renew_lease(
        &mut self,
        job_id: &str,
        claim_token: &str,
        extension_ms: u64,
    ) -> Result<(), String>;

    /// Updates worker execution progress (0-100%) and optional status message, guarded by fencing token.
    fn update_progress(
        &mut self,
        job_id: &str,
        claim_token: &str,
        progress: u8,
        message: Option<&str>,
    ) -> Result<(), String>;

    /// Successfully settles a job with an optional result payload, guarded by fencing token.
    fn complete(
        &mut self,
        job_id: &str,
        claim_token: &str,
        result: Option<serde_json::Value>,
    ) -> Result<(), String>;

    /// Records failure for a job. Either transitions to Delayed for retry, or to terminal Failed.
    fn fail(&mut self, job_id: &str, claim_token: &str, error: &str) -> Result<JobState, String>;

    /// Retries a terminal Failed or Cancelled job, resetting its attempts and returning to Waiting.
    fn retry(&mut self, job_id: &str) -> Result<JobRecord, String>;

    /// Retries all terminal Failed jobs in the given queue (or across all queues if None).
    fn retry_all_failed(&mut self, queue_name: Option<&str>) -> Result<usize, String>;

    /// Clears and purges terminal Failed jobs from the Dead-Letter Queue.
    fn clear_failed(&mut self, queue_name: Option<&str>) -> Result<usize, String>;

    /// Scans Delayed jobs whose backoff or schedule timer has expired and promotes them to Waiting state.
    fn promote_delayed(&mut self, queue_name: Option<&str>) -> Result<usize, String>;

    /// Drains and discards all Waiting and Delayed jobs from the specified queue.
    fn drain(&mut self, queue_name: &str) -> Result<usize, String>;

    /// Cancels a non-terminal job by ID.
    fn cancel(&mut self, job_id: &str) -> Result<(), String>;

    /// Pauses claims for a specific queue namespace.
    fn pause(&mut self, queue_name: &str);

    /// Resumes claims for a specific queue namespace.
    fn resume(&mut self, queue_name: &str);

    /// Checks if a queue namespace is paused.
    fn is_paused(&self, queue_name: &str) -> bool;

    /// Scans for active leases that expired without acknowledgement and recovers them.
    fn recover_stalled_leases(&mut self) -> Result<usize, String>;

    /// Prunes terminal jobs (Completed, Failed, Cancelled) older than retention window.
    fn prune_terminal_jobs(&mut self, retention_ms: u64, limit: usize) -> Result<usize, String>;

    /// Retrieves an individual job record by ID.
    fn get_job(&self, job_id: &str) -> Option<JobRecord>;

    /// Lists jobs matching optional queue name and state filters.
    fn list_jobs(
        &self,
        queue_name: Option<&str>,
        state: Option<JobState>,
        limit: usize,
    ) -> Vec<JobRecord>;

    /// Returns queue counts and telemetry metrics.
    fn stats(&self, queue_name: Option<&str>) -> QueueStats;
}
