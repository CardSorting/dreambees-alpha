// [LAYER: CORE]
//! BroccoliQueue High-Throughput Embedded Task & Job Processor.
//! Implements visible state transitions, fencing token lease protection,
//! priority scheduling, and crash-resilient maintenance pumps.
//! Never imports UI.

use std::collections::{HashMap, HashSet};

use uuid::Uuid;

use crate::domain::interfaces::IJobQueue;
use crate::domain::queue::{JobRecord, JobState, QueueOptions, QueueStats};
use crate::plumbing::time::{format_iso8601, now_iso8601, now_utc};

const MAX_QUEUE_DELAY_MS: u64 = 30 * 86_400_000;
const MAX_QUEUED_JOBS: usize = 10_000;

fn checked_offset_iso(base: chrono::DateTime<chrono::Utc>, ms: u64) -> Result<String, String> {
    let clamped = i64::try_from(ms.min(MAX_QUEUE_DELAY_MS))
        .map_err(|_| "Queue timestamp offset overflow".to_string())?;
    let delta = chrono::Duration::try_milliseconds(clamped)
        .ok_or_else(|| "Queue duration out of range".to_string())?;
    base.checked_add_signed(delta)
        .map(|dt| format_iso8601(&dt))
        .ok_or_else(|| "Queue timestamp overflow".to_string())
}

/// Embedded, high-throughput background job engine.
pub struct BroccoliQueueEngine {
    jobs: HashMap<String, JobRecord>,
    idempotency_map: HashMap<String, String>,
    paused_queues: HashSet<String>,
    sequence_counter: u64,
    options: QueueOptions,
    total_processed: u64,
}

impl BroccoliQueueEngine {
    /// Creates a new BroccoliQueueEngine with default queue options.
    pub fn new() -> Self {
        Self::with_options(QueueOptions::default())
    }

    /// Creates a new BroccoliQueueEngine with custom queue options.
    pub fn with_options(options: QueueOptions) -> Self {
        Self {
            jobs: HashMap::new(),
            idempotency_map: HashMap::new(),
            paused_queues: HashSet::new(),
            sequence_counter: 0,
            options,
            total_processed: 0,
        }
    }

    /// Returns a reference to the active queue options.
    pub fn options(&self) -> &QueueOptions {
        &self.options
    }

    fn claim_internal(
        &mut self,
        queue_name: Option<&str>,
        worker_id: &str,
        limit: usize,
    ) -> Result<Vec<JobRecord>, String> {
        let max_claim = limit.min(self.options.max_concurrency);
        if max_claim == 0 {
            return Ok(Vec::new());
        }

        let now = now_utc();
        let now_iso = format_iso8601(&now);
        let lease_duration = chrono::Duration::milliseconds(self.options.default_lease_ms as i64);
        let leased_until = format_iso8601(&(now + lease_duration));

        // Find eligible jobs:
        // 1. Waiting jobs
        // 2. Delayed jobs whose available_at <= now_iso
        // Filter out paused queues, and optionally filter by queue_name
        let mut candidates: Vec<(String, i32, u64)> = self
            .jobs
            .iter()
            .filter(|(_, job)| {
                if let Some(target_q) = queue_name {
                    if job.queue_name != target_q {
                        return false;
                    }
                }
                if self.paused_queues.contains(&job.queue_name) {
                    return false;
                }
                match job.state {
                    JobState::Waiting => true,
                    JobState::Delayed => job.available_at <= now_iso,
                    _ => false,
                }
            })
            .map(|(id, job)| (id.clone(), job.priority, job.sequence))
            .collect();

        // Sort candidates: highest priority first, then lowest sequence (FIFO)
        candidates.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.2.cmp(&b.2)));

        let mut claimed = Vec::new();

        for (id, _, _) in candidates.into_iter().take(max_claim) {
            let fencing_token = Uuid::new_v4().to_string();
            if let Some(job) = self.jobs.get_mut(&id) {
                job.claim(worker_id, &fencing_token, &leased_until)?;
                claimed.push(job.clone());
            }
        }

        Ok(claimed)
    }
}

impl Default for BroccoliQueueEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl IJobQueue for BroccoliQueueEngine {
    fn enqueue(
        &mut self,
        queue_name: &str,
        payload: serde_json::Value,
        priority: Option<i32>,
        delay_ms: Option<u64>,
        idempotency_key: Option<&str>,
    ) -> Result<String, String> {
        // 1. Idempotency deduplication check
        if let Some(key) = idempotency_key {
            if let Some(existing_id) = self.idempotency_map.get(key) {
                if let Some(existing_job) = self.jobs.get(existing_id) {
                    // If job is still waiting, active, or delayed, return existing ID
                    if !existing_job.state.is_terminal() {
                        return Ok(existing_id.clone());
                    }
                }
            }
        }

        if self.jobs.len() >= MAX_QUEUED_JOBS {
            return Err(format!(
                "Queue capacity reached ({MAX_QUEUED_JOBS} jobs); prune completed/failed jobs first"
            ));
        }

        // 2. Validate payload bounds
        let payload_str = serde_json::to_string(&payload).map_err(|e| e.to_string())?;
        if payload_str.len() > self.options.max_payload_bytes {
            return Err(format!(
                "Payload size ({} bytes) exceeds maximum allowed ({} bytes)",
                payload_str.len(),
                self.options.max_payload_bytes
            ));
        }

        self.sequence_counter += 1;
        let job_id = format!("job_{}_{}", queue_name, Uuid::new_v4().simple());
        let now = now_utc();
        let now_iso = format_iso8601(&now);

        let available_at = match delay_ms {
            Some(ms) if ms > 0 => checked_offset_iso(now, ms)?,
            _ => now_iso.clone(),
        };

        let job = JobRecord::new(
            &job_id,
            queue_name,
            payload,
            priority.unwrap_or(0),
            self.sequence_counter,
            self.options.default_max_attempts,
            self.options.default_backoff_ms,
            &now_iso,
            &available_at,
            idempotency_key.map(|k| k.to_string()),
        );

        if let Some(key) = idempotency_key {
            self.idempotency_map.insert(key.to_string(), job_id.clone());
        }

        self.jobs.insert(job_id.clone(), job);
        Ok(job_id)
    }

    fn claim(&mut self, worker_id: &str, limit: usize) -> Result<Vec<JobRecord>, String> {
        self.claim_internal(None, worker_id, limit)
    }

    fn claim_from_queue(
        &mut self,
        queue_name: &str,
        worker_id: &str,
        limit: usize,
    ) -> Result<Vec<JobRecord>, String> {
        self.claim_internal(Some(queue_name), worker_id, limit)
    }

    fn renew_lease(
        &mut self,
        job_id: &str,
        claim_token: &str,
        extension_ms: u64,
    ) -> Result<(), String> {
        let job = self
            .jobs
            .get_mut(job_id)
            .ok_or_else(|| format!("Job '{job_id}' not found"))?;

        let now = now_utc();
        let new_lease = checked_offset_iso(now, extension_ms)?;

        job.renew_lease(claim_token, &new_lease)
    }

    fn update_progress(
        &mut self,
        job_id: &str,
        claim_token: &str,
        progress: u8,
        message: Option<&str>,
    ) -> Result<(), String> {
        let job = self
            .jobs
            .get_mut(job_id)
            .ok_or_else(|| format!("Job '{job_id}' not found"))?;

        job.update_progress(claim_token, progress, message.map(|m| m.to_string()))
    }

    fn complete(
        &mut self,
        job_id: &str,
        claim_token: &str,
        result: Option<serde_json::Value>,
    ) -> Result<(), String> {
        let job = self
            .jobs
            .get_mut(job_id)
            .ok_or_else(|| format!("Job '{job_id}' not found"))?;

        let now_iso = now_iso8601();
        job.complete(claim_token, result, &now_iso)?;
        self.total_processed += 1;
        Ok(())
    }

    fn fail(&mut self, job_id: &str, claim_token: &str, error: &str) -> Result<JobState, String> {
        let job = self
            .jobs
            .get_mut(job_id)
            .ok_or_else(|| format!("Job '{job_id}' not found"))?;

        let now = now_utc();
        let now_iso = format_iso8601(&now);
        // Exponential backoff: backoff_ms * 2^(attempts - 1)
        let factor = 2u64.saturating_pow(job.attempts.saturating_sub(1));
        let delay = job.backoff_ms.saturating_mul(factor);
        let retry_at = checked_offset_iso(now, delay)?;

        let new_state = job.fail_attempt(claim_token, error, &now_iso, &retry_at)?;
        if new_state == JobState::Failed {
            self.total_processed += 1;
        }
        Ok(new_state)
    }

    fn retry(&mut self, job_id: &str) -> Result<JobRecord, String> {
        let now_iso = now_iso8601();
        let job = self
            .jobs
            .get_mut(job_id)
            .ok_or_else(|| format!("Job '{job_id}' not found"))?;
        job.retry(&now_iso)?;
        Ok(job.clone())
    }

    fn retry_all_failed(&mut self, queue_name: Option<&str>) -> Result<usize, String> {
        let now_iso = now_iso8601();
        let mut retried_count = 0;

        let failed_ids: Vec<String> = self
            .jobs
            .values()
            .filter(|j| {
                if j.state != JobState::Failed {
                    return false;
                }
                if let Some(q) = queue_name {
                    if j.queue_name != q {
                        return false;
                    }
                }
                true
            })
            .map(|j| j.id.clone())
            .collect();

        for id in failed_ids {
            if let Some(job) = self.jobs.get_mut(&id) {
                if job.retry(&now_iso).is_ok() {
                    retried_count += 1;
                }
            }
        }

        Ok(retried_count)
    }

    fn clear_failed(&mut self, queue_name: Option<&str>) -> Result<usize, String> {
        let failed_ids: Vec<String> = self
            .jobs
            .values()
            .filter(|j| {
                if j.state != JobState::Failed {
                    return false;
                }
                if let Some(q) = queue_name {
                    if j.queue_name != q {
                        return false;
                    }
                }
                true
            })
            .map(|j| j.id.clone())
            .collect();

        let count = failed_ids.len();
        for id in failed_ids {
            if let Some(removed) = self.jobs.remove(&id) {
                if let Some(key) = removed.idempotency_key {
                    if self.idempotency_map.get(&key) == Some(&id) {
                        self.idempotency_map.remove(&key);
                    }
                }
            }
        }

        Ok(count)
    }

    fn promote_delayed(&mut self, queue_name: Option<&str>) -> Result<usize, String> {
        let now_iso = now_iso8601();
        let mut promoted_count = 0;

        let target_ids: Vec<String> = self
            .jobs
            .values()
            .filter(|j| {
                if j.state != JobState::Delayed || j.available_at > now_iso {
                    return false;
                }
                if let Some(q) = queue_name {
                    if j.queue_name != q {
                        return false;
                    }
                }
                true
            })
            .map(|j| j.id.clone())
            .collect();

        for id in target_ids {
            if let Some(job) = self.jobs.get_mut(&id) {
                job.state = JobState::Waiting;
                promoted_count += 1;
            }
        }

        Ok(promoted_count)
    }

    fn drain(&mut self, queue_name: &str) -> Result<usize, String> {
        let now_iso = now_iso8601();
        let mut drained_count = 0;

        let target_ids: Vec<String> = self
            .jobs
            .values()
            .filter(|j| {
                j.queue_name == queue_name
                    && matches!(j.state, JobState::Waiting | JobState::Delayed)
            })
            .map(|j| j.id.clone())
            .collect();

        for id in target_ids {
            if let Some(job) = self.jobs.get_mut(&id) {
                job.state = JobState::Cancelled;
                job.finished_at = Some(now_iso.clone());
                job.leased_until = None;
                job.claim_token = None;
                drained_count += 1;
            }
        }

        self.total_processed += drained_count as u64;
        Ok(drained_count)
    }

    fn cancel(&mut self, job_id: &str) -> Result<(), String> {
        let job = self
            .jobs
            .get_mut(job_id)
            .ok_or_else(|| format!("Job '{job_id}' not found"))?;

        if job.state.is_terminal() {
            return Err(format!(
                "Job '{job_id}' is already terminal ({:?})",
                job.state
            ));
        }

        job.state = JobState::Cancelled;
        job.finished_at = Some(now_iso8601());
        job.leased_until = None;
        job.claim_token = None;
        self.total_processed += 1;
        Ok(())
    }

    fn pause(&mut self, queue_name: &str) {
        self.paused_queues.insert(queue_name.to_string());
    }

    fn resume(&mut self, queue_name: &str) {
        self.paused_queues.remove(queue_name);
    }

    fn is_paused(&self, queue_name: &str) -> bool {
        self.paused_queues.contains(queue_name)
    }

    fn recover_stalled_leases(&mut self) -> Result<usize, String> {
        let now = now_utc();
        let now_iso = format_iso8601(&now);
        let mut recovered_count = 0;

        let expired_ids: Vec<String> = self
            .jobs
            .iter()
            .filter(|(_, job)| {
                job.state == JobState::Active
                    && job
                        .leased_until
                        .as_ref()
                        .map(|until| until < &now_iso)
                        .unwrap_or(false)
            })
            .map(|(id, _)| id.clone())
            .collect();

        for id in expired_ids {
            if let Some(job) = self.jobs.get_mut(&id) {
                let factor = 2u64.saturating_pow(job.attempts.saturating_sub(1));
                let delay = job.backoff_ms.saturating_mul(factor);
                let retry_at = checked_offset_iso(now, delay)?;
                let state = job.recover_expired_lease(&now_iso, &retry_at)?;
                if state == JobState::Failed {
                    self.total_processed += 1;
                }
                recovered_count += 1;
            }
        }

        Ok(recovered_count)
    }

    fn prune_terminal_jobs(&mut self, retention_ms: u64, limit: usize) -> Result<usize, String> {
        let now = now_utc();
        let clamped_ms = i64::try_from(retention_ms.min(3650 * 86_400_000))
            .map_err(|_| "Retention duration overflow".to_string())?;
        let delta = chrono::Duration::try_milliseconds(clamped_ms)
            .ok_or_else(|| "Retention duration out of range".to_string())?;
        let cutoff = now
            .checked_sub_signed(delta)
            .map(|dt| format_iso8601(&dt))
            .ok_or_else(|| "Cutoff timestamp underflow".to_string())?;

        let candidates: Vec<String> = self
            .jobs
            .iter()
            .filter(|(_, job)| {
                job.state.is_terminal()
                    && job
                        .finished_at
                        .as_ref()
                        .map(|fin| fin < &cutoff)
                        .unwrap_or(false)
            })
            .map(|(id, _)| id.clone())
            .take(limit)
            .collect();

        let count = candidates.len();
        for id in candidates {
            if let Some(removed) = self.jobs.remove(&id) {
                if let Some(key) = removed.idempotency_key {
                    if self.idempotency_map.get(&key) == Some(&id) {
                        self.idempotency_map.remove(&key);
                    }
                }
            }
        }

        Ok(count)
    }

    fn get_job(&self, job_id: &str) -> Option<JobRecord> {
        self.jobs.get(job_id).cloned()
    }

    fn list_jobs(
        &self,
        queue_name: Option<&str>,
        state: Option<JobState>,
        limit: usize,
    ) -> Vec<JobRecord> {
        self.jobs
            .values()
            .filter(|j| {
                if let Some(q) = queue_name {
                    if j.queue_name != q {
                        return false;
                    }
                }
                if let Some(s) = state {
                    if j.state != s {
                        return false;
                    }
                }
                true
            })
            .take(limit)
            .cloned()
            .collect()
    }

    fn stats(&self, queue_name: Option<&str>) -> QueueStats {
        let is_paused = queue_name
            .map(|q| self.is_paused(q))
            .unwrap_or_else(|| !self.paused_queues.is_empty());
        let mut stats = QueueStats {
            queue_name: queue_name.unwrap_or("all").to_string(),
            waiting: 0,
            active: 0,
            delayed: 0,
            completed: 0,
            failed: 0,
            cancelled: 0,
            dlq_count: 0,
            total_processed: self.total_processed,
            paused: is_paused,
        };

        for job in self.jobs.values() {
            if let Some(q) = queue_name {
                if job.queue_name != q {
                    continue;
                }
            }
            match job.state {
                JobState::Waiting => stats.waiting += 1,
                JobState::Active => stats.active += 1,
                JobState::Delayed => stats.delayed += 1,
                JobState::Completed => stats.completed += 1,
                JobState::Failed => {
                    stats.failed += 1;
                    stats.dlq_count += 1;
                }
                JobState::Cancelled => stats.cancelled += 1,
            }
        }

        stats
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_broccoli_queue_enqueue_claim_and_priority() {
        let mut q = BroccoliQueueEngine::new();

        // Enqueue low priority job
        let id_low = q
            .enqueue(
                "syndication",
                serde_json::json!({"action": "feed"}),
                Some(0),
                None,
                None,
            )
            .unwrap();

        // Enqueue high priority job
        let id_high = q
            .enqueue(
                "syndication",
                serde_json::json!({"action": "urgent_post"}),
                Some(10),
                None,
                None,
            )
            .unwrap();

        // Claim 1 job -> high priority must be claimed first
        let claimed = q.claim("worker-1", 1).unwrap();
        assert_eq!(claimed.len(), 1);
        assert_eq!(claimed[0].id, id_high);
        assert!(claimed[0].claim_token.is_some());

        // Low priority remains waiting
        let low_job = q.get_job(&id_low).unwrap();
        assert_eq!(low_job.state, JobState::Waiting);
    }

    #[test]
    fn test_idempotency_key_deduplication() {
        let mut q = BroccoliQueueEngine::new();

        let id1 = q
            .enqueue(
                "render",
                serde_json::json!({}),
                None,
                None,
                Some("idemp-unique-123"),
            )
            .unwrap();

        // Duplicate enqueue must return identical job ID
        let id2 = q
            .enqueue(
                "render",
                serde_json::json!({}),
                None,
                None,
                Some("idemp-unique-123"),
            )
            .unwrap();

        assert_eq!(id1, id2);
        assert_eq!(q.stats(None).waiting, 1);
    }

    #[test]
    fn test_stalled_lease_recovery() {
        let mut q = BroccoliQueueEngine::new();

        let id = q
            .enqueue("heal", serde_json::json!({}), None, None, None)
            .unwrap();
        let claimed = q.claim("worker-ghost", 1).unwrap();
        assert_eq!(claimed.len(), 1);

        // Manually set leased_until into the past to simulate abandoned worker
        if let Some(job) = q.jobs.get_mut(&id) {
            job.leased_until = Some("2020-01-01T00:00:00Z".to_string());
        }

        let recovered = q.recover_stalled_leases().unwrap();
        assert_eq!(recovered, 1);

        let recovered_job = q.get_job(&id).unwrap();
        assert_eq!(recovered_job.state, JobState::Delayed);
        assert!(recovered_job.claim_token.is_none());
    }

    #[test]
    fn test_broccoli_queue_pause_resume_and_retry() {
        let opts = QueueOptions {
            default_backoff_ms: 0,
            ..Default::default()
        };
        let mut q = BroccoliQueueEngine::with_options(opts);

        let id = q
            .enqueue("backup", serde_json::json!({}), None, None, None)
            .unwrap();

        // Pause the queue
        q.pause("backup");
        assert!(q.is_paused("backup"));
        assert!(q.stats(Some("backup")).paused);

        // Workers cannot claim from paused queue
        let claimed_paused = q.claim("worker-1", 1).unwrap();
        assert_eq!(claimed_paused.len(), 0);

        // Resume queue
        q.resume("backup");
        assert!(!q.is_paused("backup"));

        // Now worker can claim
        let claimed = q.claim("worker-1", 1).unwrap();
        assert_eq!(claimed.len(), 1);
        let token = claimed[0].claim_token.clone().unwrap();

        // Fail until terminal
        q.fail(&id, &token, "Err 1").unwrap();
        // Claim attempt 2
        let claimed2 = q.claim("worker-1", 1).unwrap();
        let token2 = claimed2[0].claim_token.clone().unwrap();
        q.fail(&id, &token2, "Err 2").unwrap();
        // Claim attempt 3
        let claimed3 = q.claim("worker-1", 1).unwrap();
        let token3 = claimed3[0].claim_token.clone().unwrap();
        let final_state = q.fail(&id, &token3, "Err 3 fatal").unwrap();
        assert_eq!(final_state, JobState::Failed);

        // Retry the failed job
        let retried = q.retry(&id).unwrap();
        assert_eq!(retried.state, JobState::Waiting);
        assert_eq!(retried.attempts, 0);

        // It can be claimed again!
        let claimed_again = q.claim("worker-2", 1).unwrap();
        assert_eq!(claimed_again.len(), 1);
        assert_eq!(claimed_again[0].id, id);
    }
}
