// [LAYER: DOMAIN]
// @sovereign-ignore SPI-203
//! BroccoliQueue Background Task Models, State Machine, and Invariants.
//! High-throughput, crash-resilient in-process job queue substrate with fencing tokens and lease recovery.
//! 0% I/O invariant strictly enforced.

use serde::{Deserialize, Serialize};
use std::fmt;

/// The explicit 6-state lifecycle of a BroccoliQueue background job.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobState {
    /// Enqueued and eligible for immediate worker claim.
    Waiting,
    /// Currently leased to an active worker under a unique fencing token.
    Active,
    /// Scheduled for future execution or delayed for retry with backoff.
    Delayed,
    /// Successfully finished and acknowledged with a matching fencing token.
    Completed,
    /// Terminal failure after all retry attempts were exhausted.
    Failed,
    /// Explicitly cancelled before or during execution.
    Cancelled,
}

impl JobState {
    /// Indicates whether this state is terminal (non-schedulable).
    pub fn is_terminal(&self) -> bool {
        matches!(self, Self::Completed | Self::Failed | Self::Cancelled)
    }

    /// Enforces state machine transition validity.
    pub fn can_transition_to(&self, next: JobState) -> bool {
        match (self, next) {
            // Waiting jobs can be claimed or cancelled
            (Self::Waiting, Self::Active) => true,
            (Self::Waiting, Self::Cancelled) => true,

            // Active leased jobs can complete, fail, backoff to delayed, or be cancelled
            (Self::Active, Self::Completed) => true,
            (Self::Active, Self::Failed) => true,
            (Self::Active, Self::Delayed) => true,
            (Self::Active, Self::Cancelled) => true,
            // Stalled recovery returns active job to waiting or delayed
            (Self::Active, Self::Waiting) => true,

            // Delayed jobs can become active or be cancelled
            (Self::Delayed, Self::Active) => true,
            (Self::Delayed, Self::Waiting) => true,
            (Self::Delayed, Self::Cancelled) => true,

            // Terminal states can only transition if manually retried (Failed -> Waiting, Cancelled -> Waiting)
            (Self::Failed, Self::Waiting) => true,
            (Self::Cancelled, Self::Waiting) => true,

            _ => false,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Waiting => "waiting",
            Self::Active => "active",
            Self::Delayed => "delayed",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }
}

impl fmt::Display for JobState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

/// An immutable, verifiable record of a queued background job.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JobRecord {
    pub id: String,
    pub queue_name: String,
    pub state: JobState,
    pub payload: serde_json::Value,
    pub result: Option<serde_json::Value>,
    /// Priority level (higher numbers executed first, default 0).
    pub priority: i32,
    /// Monotonic FIFO sequence counter for tie-breaking equal priorities.
    pub sequence: u64,
    /// Total execution attempts executed so far.
    pub attempts: u32,
    /// Maximum allowed attempts before marking as terminal Failed.
    pub max_attempts: u32,
    /// Base backoff interval in milliseconds.
    pub backoff_ms: u64,
    /// Worker identifier currently holding the lease.
    pub worker_id: Option<String>,
    /// Fencing token generated on claim; stale tokens cannot settle jobs.
    pub claim_token: Option<String>,
    /// ISO 8601 timestamp of creation.
    pub created_at: String,
    /// ISO 8601 timestamp when the job becomes eligible for claim.
    pub available_at: String,
    /// ISO 8601 timestamp when the current lease expires.
    pub leased_until: Option<String>,
    /// ISO 8601 timestamp of terminal completion/failure.
    pub finished_at: Option<String>,
    /// Optional idempotency deduplication key.
    pub idempotency_key: Option<String>,
    /// Error message from the last failed attempt.
    pub error_message: Option<String>,
    /// Chronological history of attempt failure errors.
    pub error_history: Vec<String>,
    /// Percentage execution progress reported by worker (0 to 100).
    pub progress: Option<u8>,
    /// Human-readable progress message reported by active worker.
    pub progress_message: Option<String>,
}

impl JobRecord {
    /// Creates a newly initialized Waiting or Delayed job.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: impl Into<String>,
        queue_name: impl Into<String>,
        payload: serde_json::Value,
        priority: i32,
        sequence: u64,
        max_attempts: u32,
        backoff_ms: u64,
        now_iso: impl Into<String>,
        available_at_iso: impl Into<String>,
        idempotency_key: Option<String>,
    ) -> Self {
        let now_str = now_iso.into();
        let avail_str = available_at_iso.into();
        let initial_state = if avail_str > now_str {
            JobState::Delayed
        } else {
            JobState::Waiting
        };

        Self {
            id: id.into(),
            queue_name: queue_name.into(),
            state: initial_state,
            payload,
            result: None,
            priority,
            sequence,
            attempts: 0,
            max_attempts: max_attempts.max(1),
            backoff_ms,
            worker_id: None,
            claim_token: None,
            created_at: now_str,
            available_at: avail_str,
            leased_until: None,
            finished_at: None,
            idempotency_key,
            error_message: None,
            error_history: Vec::new(),
            progress: None,
            progress_message: None,
        }
    }

    /// Claims the job for a worker, issuing an unpredictable fencing token and lease expiration.
    pub fn claim(
        &mut self,
        worker_id: &str,
        fencing_token: &str,
        leased_until_iso: &str,
    ) -> Result<(), String> {
        if !self.state.can_transition_to(JobState::Active) {
            return Err(format!(
                "Cannot claim job '{}': invalid state transition from {:?}",
                self.id, self.state
            ));
        }

        self.state = JobState::Active;
        self.worker_id = Some(worker_id.to_string());
        self.claim_token = Some(fencing_token.to_string());
        self.leased_until = Some(leased_until_iso.to_string());
        self.attempts += 1;
        Ok(())
    }

    /// Extends an active worker lease (heartbeat), guarded by fencing token.
    pub fn renew_lease(&mut self, token: &str, new_lease_until_iso: &str) -> Result<(), String> {
        if self.state != JobState::Active {
            return Err(format!(
                "Cannot renew lease for job '{}': job is not Active (state: {:?})",
                self.id, self.state
            ));
        }

        if self.claim_token.as_deref() != Some(token) {
            return Err(format!(
                "Fencing token mismatch for job '{}': lease cannot be renewed by stale worker",
                self.id
            ));
        }

        self.leased_until = Some(new_lease_until_iso.to_string());
        Ok(())
    }

    /// Reports intermediate job progress (0-100%) and optional status message, guarded by fencing token.
    pub fn update_progress(
        &mut self,
        token: &str,
        percent: u8,
        message: Option<String>,
    ) -> Result<(), String> {
        if self.state != JobState::Active {
            return Err(format!(
                "Cannot report progress for job '{}': job is not Active (state: {:?})",
                self.id, self.state
            ));
        }

        if self.claim_token.as_deref() != Some(token) {
            return Err(format!(
                "Fencing token mismatch on job '{}': stale worker cannot report progress",
                self.id
            ));
        }

        self.progress = Some(percent.min(100));
        self.progress_message = message;
        Ok(())
    }

    /// Successfully settles the job with a result payload, guarded by fencing token.
    pub fn complete(
        &mut self,
        token: &str,
        result: Option<serde_json::Value>,
        finished_at_iso: &str,
    ) -> Result<(), String> {
        if self.state != JobState::Active {
            return Err(format!(
                "Cannot complete job '{}': job is not Active (state: {:?})",
                self.id, self.state
            ));
        }

        if self.claim_token.as_deref() != Some(token) {
            return Err(format!(
                "Fencing token mismatch on job '{}': stale worker cannot settle job",
                self.id
            ));
        }

        self.state = JobState::Completed;
        self.result = result;
        self.finished_at = Some(finished_at_iso.to_string());
        self.progress = Some(100);
        self.leased_until = None;
        Ok(())
    }

    /// Records a failed attempt. If attempts remain, calculates exponential backoff; otherwise marks Failed.
    pub fn fail_attempt(
        &mut self,
        token: &str,
        error_msg: &str,
        now_iso: &str,
        retry_at_iso: &str,
    ) -> Result<JobState, String> {
        if self.state != JobState::Active {
            return Err(format!(
                "Cannot record failure for job '{}': job is not Active (state: {:?})",
                self.id, self.state
            ));
        }

        if self.claim_token.as_deref() != Some(token) {
            return Err(format!(
                "Fencing token mismatch on job '{}': stale worker cannot report failure",
                self.id
            ));
        }

        self.error_message = Some(error_msg.to_string());
        self.error_history.push(format!(
            "{now_iso} (Attempt {}): {error_msg}",
            self.attempts
        ));
        self.leased_until = None;
        self.claim_token = None;
        self.worker_id = None;
        self.progress = None;
        self.progress_message = None;

        if self.attempts < self.max_attempts {
            self.state = JobState::Delayed;
            self.available_at = retry_at_iso.to_string();
            Ok(JobState::Delayed)
        } else {
            self.state = JobState::Failed;
            self.finished_at = Some(now_iso.to_string());
            Ok(JobState::Failed)
        }
    }

    /// Recovers a stalled lease after expiration, returning job to Delayed or Failed.
    pub fn recover_expired_lease(
        &mut self,
        now_iso: &str,
        retry_at_iso: &str,
    ) -> Result<JobState, String> {
        if self.state != JobState::Active {
            return Err(format!(
                "Cannot recover lease for job '{}': job is not in Active state",
                self.id
            ));
        }

        let msg = "Worker lease expired without acknowledgement (reclaimed)".to_string();
        self.error_message = Some(msg.clone());
        self.error_history
            .push(format!("{now_iso} (Attempt {}): {msg}", self.attempts));
        self.leased_until = None;
        self.claim_token = None;
        self.worker_id = None;
        self.progress = None;
        self.progress_message = None;

        if self.attempts < self.max_attempts {
            self.state = JobState::Delayed;
            self.available_at = retry_at_iso.to_string();
            Ok(JobState::Delayed)
        } else {
            self.state = JobState::Failed;
            self.finished_at = Some(now_iso.to_string());
            Ok(JobState::Failed)
        }
    }

    /// Retries a terminal Failed or Cancelled job, resetting its attempts and returning to Waiting.
    pub fn retry(&mut self, now_iso: &str) -> Result<(), String> {
        if !matches!(self.state, JobState::Failed | JobState::Cancelled) {
            return Err(format!(
                "Cannot retry job '{}': only Failed or Cancelled jobs can be retried (current state: {:?})",
                self.id, self.state
            ));
        }

        self.state = JobState::Waiting;
        self.attempts = 0;
        self.error_message = None;
        self.worker_id = None;
        self.claim_token = None;
        self.leased_until = None;
        self.finished_at = None;
        self.progress = None;
        self.progress_message = None;
        self.available_at = now_iso.to_string();
        Ok(())
    }
}

/// Operational statistics for a BroccoliQueue namespace.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct QueueStats {
    pub queue_name: String,
    pub waiting: usize,
    pub active: usize,
    pub delayed: usize,
    pub completed: usize,
    pub failed: usize,
    pub cancelled: usize,
    pub dlq_count: usize,
    pub total_processed: u64,
    pub paused: bool,
}

/// Bounded runtime configuration options for BroccoliQueue.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueueOptions {
    pub max_concurrency: usize,
    pub default_lease_ms: u64,
    pub default_max_attempts: u32,
    pub default_backoff_ms: u64,
    pub retention_ms: u64,
    pub max_payload_bytes: usize,
    pub max_bulk_items: usize,
}

impl Default for QueueOptions {
    fn default() -> Self {
        Self {
            max_concurrency: 4,
            default_lease_ms: 30_000, // 30 seconds
            default_max_attempts: 3,
            default_backoff_ms: 1_000,         // 1 second base backoff
            retention_ms: 24 * 60 * 60 * 1000, // 24 hours
            max_payload_bytes: 256 * 1024,     // 256 KB
            max_bulk_items: 100,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_job_lifecycle_happy_path() {
        let mut job = JobRecord::new(
            "job-001",
            "syndication",
            serde_json::json!({"action": "rebuild_rss"}),
            10,
            1,
            3,
            1000,
            "2026-11-09T10:00:00Z",
            "2026-11-09T10:00:00Z",
            None,
        );

        assert_eq!(job.state, JobState::Waiting);

        // Claim
        job.claim("worker-1", "token-xyz", "2026-11-09T10:00:30Z")
            .unwrap();
        assert_eq!(job.state, JobState::Active);
        assert_eq!(job.attempts, 1);

        // Renew
        job.renew_lease("token-xyz", "2026-11-09T10:01:00Z")
            .unwrap();

        // Complete
        job.complete(
            "token-xyz",
            Some(serde_json::json!({"ok": true})),
            "2026-11-09T10:00:15Z",
        )
        .unwrap();
        assert_eq!(job.state, JobState::Completed);
        assert!(job.state.is_terminal());
    }

    #[test]
    fn test_fencing_token_rejects_stale_worker() {
        let mut job = JobRecord::new(
            "job-002",
            "backup",
            serde_json::json!({}),
            0,
            2,
            3,
            1000,
            "2026-11-09T10:00:00Z",
            "2026-11-09T10:00:00Z",
            None,
        );

        job.claim("worker-1", "valid-token", "2026-11-09T10:00:30Z")
            .unwrap();

        // Stale worker tries to complete
        let err = job.complete("stale-token", None, "2026-11-09T10:00:10Z");
        assert!(
            err.is_err(),
            "Must reject settlement with mismatched fencing token"
        );
        assert_eq!(job.state, JobState::Active);
    }

    #[test]
    fn test_job_retry_backoff_and_exhaustion() {
        let mut job = JobRecord::new(
            "job-003",
            "media",
            serde_json::json!({}),
            0,
            3,
            2, // max 2 attempts
            1000,
            "2026-11-09T10:00:00Z",
            "2026-11-09T10:00:00Z",
            None,
        );

        // Attempt 1 fails -> Delayed
        job.claim("w1", "tok-1", "2026-11-09T10:00:30Z").unwrap();
        let state1 = job
            .fail_attempt(
                "tok-1",
                "Network timeout",
                "2026-11-09T10:00:05Z",
                "2026-11-09T10:00:07Z",
            )
            .unwrap();
        assert_eq!(state1, JobState::Delayed);
        assert_eq!(job.state, JobState::Delayed);

        // Attempt 2 fails -> Failed (attempts exhausted)
        job.claim("w2", "tok-2", "2026-11-09T10:00:37Z").unwrap();
        let state2 = job
            .fail_attempt(
                "tok-2",
                "Connection refused",
                "2026-11-09T10:00:10Z",
                "2026-11-09T10:00:15Z",
            )
            .unwrap();
        assert_eq!(state2, JobState::Failed);
        assert_eq!(job.state, JobState::Failed);
        assert!(job.state.is_terminal());

        // Manual retry of failed job resets it to Waiting
        job.retry("2026-11-09T10:00:20Z").unwrap();
        assert_eq!(job.state, JobState::Waiting);
        assert_eq!(job.attempts, 0);
        assert!(job.error_message.is_none());
    }
}
