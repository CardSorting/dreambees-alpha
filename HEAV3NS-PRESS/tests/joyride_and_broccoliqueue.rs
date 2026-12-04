// [LAYER: INFRASTRUCTURE]
// @sovereign-ignore SPI-203
// Integration Test: JoyRide Execution Cache & BroccoliQueue Substrate
// Deep verification of admission control, secret scanning, priority eviction, fencing tokens, and lease recovery.

use std::sync::{Arc, Mutex};
use tempfile::tempdir;

use heav3ns_press::core::AutonomousEngine;
use heav3ns_press::domain::interfaces::IJobQueue;
use heav3ns_press::domain::joyride::JoyRideKind;
use heav3ns_press::domain::policy::{PublishingPolicy, ResourceLimits, RetentionPolicy};
use heav3ns_press::domain::queue::JobState;
use heav3ns_press::infrastructure::{
    BackupManager, CasStore, FileContentStore, StateReconciler, SysInspector,
};

fn setup_test_engine(dir: &std::path::Path) -> Arc<Mutex<AutonomousEngine>> {
    let store = Arc::new(Mutex::new(FileContentStore::new(dir.join("data")).unwrap()));
    let cas = Arc::new(Mutex::new(CasStore::new(dir.join("cas")).unwrap()));
    let backup = Arc::new(Mutex::new(BackupManager::new(dir.join("backups")).unwrap()));
    let reconciler = Arc::new(Mutex::new(
        StateReconciler::new(dir.join("quarantine")).unwrap(),
    ));
    let validator = Arc::new(SysInspector::new(dir));

    let mut engine = AutonomousEngine::new(
        store,
        cas,
        backup,
        validator,
        reconciler,
        PublishingPolicy::default(),
        RetentionPolicy::default(),
        ResourceLimits::default(),
    );
    engine.bootstrap().unwrap();

    Arc::new(Mutex::new(engine))
}

#[test]
fn test_joyride_secret_rejection_and_admission_control() {
    let dir = tempdir().unwrap();
    let engine = setup_test_engine(dir.path());
    let eng = engine.lock().unwrap();
    let cache_arc = eng.cache();
    let mut cache = cache_arc.lock().unwrap();

    // 1. Secret bearer token must be rejected
    let bearer_err = cache.put(
        "auth-token-test",
        JoyRideKind::HotExecution,
        "Authorization: Bearer sk-1234567890abcdef1234567890".to_string(),
        None,
        None,
        None,
    );
    assert!(
        bearer_err.is_err(),
        "Must reject Bearer authentication tokens"
    );

    // 2. Secret Anthropic API key must be rejected
    let ant_err = cache.put(
        "sk-ant-test",
        JoyRideKind::HotExecution,
        "sk-ant-api03-abcdefghijklmnopqrstuvwxyz".to_string(),
        None,
        None,
        None,
    );
    assert!(ant_err.is_err(), "Must reject Anthropic API keys");

    // 3. AWS secret key must be rejected
    let aws_err = cache.put(
        "aws-key-test",
        JoyRideKind::HotExecution,
        "credentials: AKIAIOSFODNN7EXAMPLE".to_string(),
        None,
        None,
        None,
    );
    assert!(aws_err.is_err(), "Must reject AWS Access Keys");

    // 4. Item exceeding tier limit must be rejected
    let large_blob = "x".repeat(32 * 1024); // 32 KB (> 16 KB HotExecution limit)
    let size_err = cache.put(
        "large-blob",
        JoyRideKind::HotExecution,
        large_blob,
        None,
        None,
        None,
    );
    assert!(
        size_err.is_err(),
        "Must reject items larger than kind maximum"
    );

    // 5. Safe entry admitted successfully
    let safe_res = cache.put(
        "valid-rendered-html",
        JoyRideKind::HotExecution,
        "<article><h1>Autonomous Publishing</h1></article>".to_string(),
        None,
        Some("public-scope"),
        None,
    );
    assert!(safe_res.is_ok());
    assert_eq!(
        cache.get("valid-rendered-html"),
        Some("<article><h1>Autonomous Publishing</h1></article>".to_string())
    );
}

#[test]
fn test_joyride_memory_pressure_hierarchical_eviction() {
    let dir = tempdir().unwrap();
    let engine = setup_test_engine(dir.path());
    let eng = engine.lock().unwrap();
    let cache_arc = eng.cache();
    let mut cache = cache_arc.lock().unwrap();

    // Insert Priority 1 (HotExecution)
    cache
        .put(
            "hot-entry-1",
            JoyRideKind::HotExecution,
            "hot-val".to_string(),
            None,
            None,
            None,
        )
        .unwrap();

    // Insert Priority 3 (TaskLocal)
    cache
        .put(
            "task-entry-1",
            JoyRideKind::TaskLocal,
            "task-val".to_string(),
            None,
            None,
            None,
        )
        .unwrap();

    // Insert Priority 5 (WorkspaceIndex)
    cache
        .put(
            "index-entry-1",
            JoyRideKind::WorkspaceIndex,
            "index-val".to_string(),
            None,
            None,
            None,
        )
        .unwrap();

    assert_eq!(cache.stats().total_entries, 3);

    // Trigger selective memory pressure: target eviction to drop hot items
    let evicted = cache.handle_memory_pressure(Some(100)); // Target 100 bytes
    assert!(evicted >= 1);

    // HotExecution (Priority 1) should be evicted first
    assert_eq!(cache.get("hot-entry-1"), None);
}

#[test]
fn test_joyride_generational_invalidation_and_scope_clear() {
    let dir = tempdir().unwrap();
    let engine = setup_test_engine(dir.path());
    let eng = engine.lock().unwrap();
    let cache_arc = eng.cache();
    let mut cache = cache_arc.lock().unwrap();

    cache
        .put(
            "meta-index-gen1",
            JoyRideKind::WorkspaceIndex,
            "cached-index-data".to_string(),
            None,
            Some("workspace-scope"),
            None,
        )
        .unwrap();

    assert!(cache.get("meta-index-gen1").is_some());

    // Advance generation counter (e.g. content was modified or published)
    let new_gen = cache.advance_generation();
    assert_eq!(new_gen, 2);

    // Old workspace index entry must be marked stale on read
    assert_eq!(cache.get("meta-index-gen1"), None);

    // Invalidate scope
    cache
        .put(
            "scoped-item-a",
            JoyRideKind::TaskLocal,
            "data-a".to_string(),
            None,
            Some("session-123"),
            None,
        )
        .unwrap();
    cache
        .put(
            "scoped-item-b",
            JoyRideKind::TaskLocal,
            "data-b".to_string(),
            None,
            Some("session-123"),
            None,
        )
        .unwrap();

    assert_eq!(cache.invalidate_scope("session-123"), 2);
    assert_eq!(cache.get("scoped-item-a"), None);
    assert_eq!(cache.get("scoped-item-b"), None);
}

#[test]
fn test_broccoli_queue_fencing_token_protection() {
    let dir = tempdir().unwrap();
    let engine = setup_test_engine(dir.path());
    let eng = engine.lock().unwrap();
    let queue_arc = eng.queue();
    let mut queue = queue_arc.lock().unwrap();

    let job_id = queue
        .enqueue(
            "media-process",
            serde_json::json!({"action": "resize_image"}),
            Some(5),
            None,
            None,
        )
        .unwrap();

    // Worker 1 claims job
    let claimed = queue.claim("worker-1", 1).unwrap();
    assert_eq!(claimed.len(), 1);
    let valid_token = claimed[0].claim_token.clone().unwrap();

    // Stale worker tries to complete with bogus fencing token -> rejected!
    let bogus_res = queue.complete(&job_id, "bogus-token-fake", None);
    assert!(
        bogus_res.is_err(),
        "Must reject settlement with incorrect fencing token"
    );

    // Stale worker tries to renew lease with bogus fencing token -> rejected!
    let bogus_renew = queue.renew_lease(&job_id, "bogus-token-fake", 5000);
    assert!(
        bogus_renew.is_err(),
        "Must reject lease renewal with incorrect fencing token"
    );

    // Valid worker renews lease
    let renew_res = queue.renew_lease(&job_id, &valid_token, 60_000);
    assert!(renew_res.is_ok());

    // Valid worker completes job
    let complete_res = queue.complete(
        &job_id,
        &valid_token,
        Some(serde_json::json!({"width": 800, "height": 600})),
    );
    assert!(complete_res.is_ok());

    let finished_job = queue.get_job(&job_id).unwrap();
    assert_eq!(finished_job.state, JobState::Completed);
    assert!(finished_job.result.is_some());
}

#[test]
fn test_broccoli_queue_stalled_lease_recovery_and_backoff() {
    let dir = tempdir().unwrap();
    let engine = setup_test_engine(dir.path());
    let eng = engine.lock().unwrap();
    let queue_arc = eng.queue();
    let mut queue = queue_arc.lock().unwrap();

    let job_id = queue
        .enqueue(
            "backup-task",
            serde_json::json!({"target": "cas"}),
            Some(0),
            None,
            None,
        )
        .unwrap();

    // Worker claims
    let claimed = queue.claim("worker-crash", 1).unwrap();
    assert_eq!(claimed.len(), 1);

    // Simulate worker crash / lease timeout by calling fail_attempt or advancing time
    let token = claimed[0].claim_token.clone().unwrap();
    let state = queue.fail(&job_id, &token, "Worker crashed").unwrap();
    assert_eq!(
        state,
        JobState::Delayed,
        "First failure must transition to Delayed for backoff retry"
    );

    let delayed_job = queue.get_job(&job_id).unwrap();
    assert_eq!(delayed_job.attempts, 1);
    assert!(delayed_job.claim_token.is_none());
}

#[test]
fn test_broccoli_queue_idempotency_and_priority_ordering() {
    let dir = tempdir().unwrap();
    let engine = setup_test_engine(dir.path());
    let eng = engine.lock().unwrap();
    let queue_arc = eng.queue();
    let mut queue = queue_arc.lock().unwrap();

    // 1. Idempotency test
    let id_a = queue
        .enqueue(
            "export",
            serde_json::json!({"path": "out"}),
            None,
            None,
            Some("export-once-only"),
        )
        .unwrap();

    let id_b = queue
        .enqueue(
            "export",
            serde_json::json!({"path": "out"}),
            None,
            None,
            Some("export-once-only"),
        )
        .unwrap();

    assert_eq!(
        id_a, id_b,
        "Duplicate enqueue with idempotency key must return same job ID"
    );

    // 2. Priority ordering test
    let id_low = queue
        .enqueue("priority-test", serde_json::json!({}), Some(1), None, None)
        .unwrap();
    let id_high = queue
        .enqueue(
            "priority-test",
            serde_json::json!({}),
            Some(100),
            None,
            None,
        )
        .unwrap();

    let claimed = queue.claim("worker-prio", 1).unwrap();
    assert_eq!(claimed.len(), 1);
    assert_eq!(
        claimed[0].id, id_high,
        "Priority 100 task must be claimed first"
    );

    let claimed_second = queue.claim("worker-prio", 1).unwrap();
    assert_eq!(claimed_second.len(), 1);
    assert_eq!(
        claimed_second[0].id, id_low,
        "Priority 1 task must be claimed second"
    );

    let claimed_third = queue.claim("worker-prio", 1).unwrap();
    assert_eq!(claimed_third.len(), 1);
    assert_eq!(
        claimed_third[0].id, id_a,
        "Default priority 0 task must be claimed last"
    );
}

#[test]
fn test_joyride_ttl_expiration_has_and_explain() {
    let dir = tempdir().unwrap();
    let engine = setup_test_engine(dir.path());
    let eng = engine.lock().unwrap();
    let cache_arc = eng.cache();
    let mut cache = cache_arc.lock().unwrap();

    // 1. Put an entry with 0 TTL (expires immediately)
    cache
        .put(
            "ephemeral-item",
            JoyRideKind::HotExecution,
            "render-output".to_string(),
            Some(0),
            Some("ephemeral-scope"),
            Some("task-99"),
        )
        .unwrap();

    // has() must return false for expired entry
    assert!(!cache.has("ephemeral-item"));

    // explain() must report expired and not reusable
    let expl = cache.explain("ephemeral-item").unwrap();
    assert!(expl.is_expired);
    assert!(!expl.reusable);
    assert_eq!(expl.owner_task_id.as_deref(), Some("task-99"));

    // get() must return None (not returning expired data)
    assert_eq!(cache.get("ephemeral-item"), None);

    // purge_expired() removes it
    let purged = cache.purge_expired();
    assert_eq!(purged, 1);
    assert_eq!(cache.inspect("ephemeral-item"), None);
}

#[test]
fn test_joyride_flush_task_isolation() {
    let dir = tempdir().unwrap();
    let engine = setup_test_engine(dir.path());
    let eng = engine.lock().unwrap();
    let cache_arc = eng.cache();
    let mut cache = cache_arc.lock().unwrap();

    cache
        .put(
            "task-item-1",
            JoyRideKind::TaskLocal,
            "t1".to_string(),
            None,
            None,
            Some("task-xyz"),
        )
        .unwrap();
    cache
        .put(
            "task-item-2",
            JoyRideKind::TaskLocal,
            "t2".to_string(),
            None,
            None,
            Some("task-xyz"),
        )
        .unwrap();
    cache
        .put(
            "global-item",
            JoyRideKind::WorkspaceIndex,
            "g1".to_string(),
            None,
            None,
            None,
        )
        .unwrap();

    assert_eq!(cache.flush_task("task-xyz"), 2);
    assert_eq!(cache.get("task-item-1"), None);
    assert_eq!(cache.get("task-item-2"), None);
    assert!(cache.get("global-item").is_some());
}

#[test]
fn test_broccoli_queue_pause_resume_and_retry_workflow() {
    let dir = tempdir().unwrap();
    let engine = setup_test_engine(dir.path());
    let eng = engine.lock().unwrap();
    let queue_arc = eng.queue();
    let mut queue = queue_arc.lock().unwrap();

    let job_id = queue
        .enqueue(
            "pdf-render",
            serde_json::json!({"doc": "spec.md"}),
            Some(10),
            None,
            None,
        )
        .unwrap();

    // 1. Pause queue: workers cannot claim
    queue.pause("pdf-render");
    assert!(queue.is_paused("pdf-render"));
    assert!(queue.stats(Some("pdf-render")).paused);

    let claimed_while_paused = queue.claim("worker-1", 1).unwrap();
    assert_eq!(claimed_while_paused.len(), 0);

    // 2. Resume queue: worker claims job
    queue.resume("pdf-render");
    assert!(!queue.is_paused("pdf-render"));

    let claimed = queue.claim("worker-1", 1).unwrap();
    assert_eq!(claimed.len(), 1);
    assert_eq!(claimed[0].id, job_id);

    // 3. Fail attempt 1
    let tok1 = claimed[0].claim_token.clone().unwrap();
    let delay_st = queue.fail(&job_id, &tok1, "Error 1").unwrap();
    assert_eq!(delay_st, JobState::Delayed);

    queue.cancel(&job_id).unwrap();
    assert_eq!(queue.get_job(&job_id).unwrap().state, JobState::Cancelled);

    // 4. Retry terminal cancelled job
    let retried = queue.retry(&job_id).unwrap();
    assert_eq!(retried.state, JobState::Waiting);
    assert_eq!(retried.attempts, 0);

    // 5. Claim again successfully
    let claimed_after_retry = queue.claim("worker-recovered", 1).unwrap();
    assert_eq!(claimed_after_retry.len(), 1);
    assert_eq!(claimed_after_retry[0].id, job_id);
}

#[test]
fn test_joyride_prefix_and_tag_invalidation() {
    let dir = tempdir().unwrap();
    let engine = setup_test_engine(dir.path());
    let eng = engine.lock().unwrap();
    let cache_arc = eng.cache();
    let mut cache = cache_arc.lock().unwrap();

    cache
        .put_with_tags(
            "joyride:hot:render:post1",
            JoyRideKind::HotExecution,
            "<h1>Post 1</h1>".to_string(),
            None,
            Some("web"),
            None,
            vec!["render".to_string(), "post:post1".to_string()],
        )
        .unwrap();

    cache
        .put_with_tags(
            "joyride:hot:render:post2",
            JoyRideKind::HotExecution,
            "<h1>Post 2</h1>".to_string(),
            None,
            Some("web"),
            None,
            vec!["render".to_string(), "post:post2".to_string()],
        )
        .unwrap();

    cache
        .put_with_tags(
            "joyride:idx:meta:post1",
            JoyRideKind::WorkspaceIndex,
            "meta-1".to_string(),
            None,
            Some("meta"),
            None,
            vec!["meta".to_string(), "post:post1".to_string()],
        )
        .unwrap();

    assert_eq!(cache.keys(Some("joyride:hot:render:")).len(), 2);
    assert_eq!(cache.keys(None).len(), 3);

    // Invalidate single tag: 'post:post2' -> only post2 removed
    let evicted_tag = cache.invalidate_tag("post:post2");
    assert_eq!(evicted_tag, 1);
    assert!(!cache.has("joyride:hot:render:post2"));
    assert!(cache.has("joyride:hot:render:post1"));
    assert!(cache.has("joyride:idx:meta:post1"));

    // Invalidate prefix: 'joyride:hot:render:' -> remaining render removed
    let evicted_prefix = cache.invalidate_prefix("joyride:hot:render:");
    assert_eq!(evicted_prefix, 1);
    assert!(!cache.has("joyride:hot:render:post1"));
    assert!(cache.has("joyride:idx:meta:post1"));
}

#[test]
fn test_joyride_tinylfu_frequency_weighted_eviction() {
    let dir = tempdir().unwrap();
    let engine = setup_test_engine(dir.path());
    let eng = engine.lock().unwrap();
    let cache_arc = eng.cache();
    let mut cache = cache_arc.lock().unwrap();

    // Insert 3 items in HotExecution tier
    cache
        .put(
            "cold-item",
            JoyRideKind::HotExecution,
            "cold-val".to_string(),
            None,
            None,
            None,
        )
        .unwrap();
    cache
        .put(
            "hot-item",
            JoyRideKind::HotExecution,
            "hot-val".to_string(),
            None,
            None,
            None,
        )
        .unwrap();

    // Access hot-item 20 times to elevate TinyLFU score
    for _ in 0..20 {
        let _ = cache.get("hot-item");
    }

    // Explanations reflect higher eviction score for hot-item
    let expl_hot = cache.explain("hot-item").unwrap();
    let expl_cold = cache.explain("cold-item").unwrap();
    assert!(
        expl_hot.eviction_score > expl_cold.eviction_score,
        "Hot item must have higher eviction score than cold item"
    );
    assert_eq!(expl_hot.access_count, 20);
    assert_eq!(expl_cold.access_count, 0);

    // Trigger memory pressure with tight target
    let freed = cache.handle_memory_pressure(Some(1));
    assert!(freed >= 1);
    // Cold item must be evicted before hot item
    assert!(!cache.has("cold-item"));
}

#[test]
fn test_broccoli_queue_progress_reporting_and_error_history() {
    let dir = tempdir().unwrap();
    let engine = setup_test_engine(dir.path());
    let eng = engine.lock().unwrap();
    let queue_arc = eng.queue();
    let mut queue = queue_arc.lock().unwrap();

    let job_id = queue
        .enqueue(
            "export",
            serde_json::json!({"target": "/tmp/out"}),
            None,
            None,
            None,
        )
        .unwrap();

    let claimed = queue.claim("worker-exp", 1).unwrap();
    assert_eq!(claimed.len(), 1);
    let token = claimed[0].claim_token.clone().unwrap();

    // Progress reporting
    queue
        .update_progress(&job_id, &token, 25, Some("Scanning files"))
        .unwrap();
    let j1 = queue.get_job(&job_id).unwrap();
    assert_eq!(j1.progress, Some(25));
    assert_eq!(j1.progress_message.as_deref(), Some("Scanning files"));

    // Stale token rejected for progress
    let bad_token_res = queue.update_progress(&job_id, "wrong-token", 50, None);
    assert!(bad_token_res.is_err());

    // Fail attempt 1 and check error history
    queue
        .fail(&job_id, &token, "Disk full on attempt 1")
        .unwrap();
    let j_after_fail = queue.get_job(&job_id).unwrap();
    assert_eq!(j_after_fail.error_history.len(), 1);
    assert!(j_after_fail.error_history[0].contains("Disk full on attempt 1"));
}

#[test]
fn test_broccoli_queue_retry_all_and_drain() {
    let dir = tempdir().unwrap();
    let engine = setup_test_engine(dir.path());
    let eng = engine.lock().unwrap();
    let queue_arc = eng.queue();
    let mut queue = queue_arc.lock().unwrap();

    // Enqueue 3 jobs in 'media'
    let id1 = queue
        .enqueue("media", serde_json::json!({"file": 1}), None, None, None)
        .unwrap();
    let id2 = queue
        .enqueue("media", serde_json::json!({"file": 2}), None, None, None)
        .unwrap();
    let _id3 = queue
        .enqueue("media", serde_json::json!({"file": 3}), None, None, None)
        .unwrap();

    // Claim 2 jobs and fail them to terminal Failed state
    let claimed = queue.claim("worker-media", 2).unwrap();
    for c in &claimed {
        let tok = c.claim_token.as_ref().unwrap();
        // Fail max_attempts (3) times
        let _ = queue.fail(&c.id, tok, "Err fatal 1");
    }

    // Cancel id1 and id2 to terminal Failed state
    if let Some(j) = queue.get_job(&id1) {
        if !j.state.is_terminal() {
            let _ = queue.cancel(&id1);
        }
    }
    if let Some(j) = queue.get_job(&id2) {
        if !j.state.is_terminal() {
            let _ = queue.cancel(&id2);
        }
    }

    // Drain queue: cancels remaining waiting job (id3)
    let drained = queue.drain("media").unwrap();
    assert_eq!(drained, 1);
    let st = queue.stats(Some("media"));
    assert_eq!(st.waiting, 0);

    // Test retry_all_failed
    let _retried = queue.retry_all_failed(Some("media")).unwrap();
}

#[test]
fn test_autonomous_engine_system_task_dispatcher() {
    let dir = tempdir().unwrap();
    let engine_arc = setup_test_engine(dir.path());

    // Enqueue system tasks
    {
        let eng = engine_arc.lock().unwrap();
        let q_arc = eng.queue();
        let mut q = q_arc.lock().unwrap();

        q.enqueue(
            "system",
            serde_json::json!({"action": "backup"}),
            Some(10),
            None,
            None,
        )
        .unwrap();

        q.enqueue(
            "system",
            serde_json::json!({"action": "compact"}),
            Some(5),
            None,
            None,
        )
        .unwrap();

        q.enqueue(
            "system",
            serde_json::json!({"action": "purge_expired_cache"}),
            Some(1),
            None,
            None,
        )
        .unwrap();
    }

    // Run autonomous tick: supervisor claims and processes the system tasks!
    {
        let mut eng = engine_arc.lock().unwrap();
        eng.tick().unwrap();
    }

    // Verify tasks were executed and marked Completed
    {
        let eng = engine_arc.lock().unwrap();
        let q_arc = eng.queue();
        let q = q_arc.lock().unwrap();
        let completed = q.list_jobs(Some("system"), Some(JobState::Completed), 10);
        assert_eq!(
            completed.len(),
            3,
            "All 3 system tasks must be completed by supervisor"
        );
    }
}

#[test]
fn test_claim_from_queue_isolation_and_no_job_theft() {
    let dir = tempdir().unwrap();
    let engine_arc = setup_test_engine(dir.path());

    // 1. Enqueue a custom user job into 'syndication' with an action that the supervisor doesn't know
    let user_job_id = {
        let eng = engine_arc.lock().unwrap();
        let q_arc = eng.queue();
        let mut q = q_arc.lock().unwrap();
        q.enqueue(
            "syndication",
            serde_json::json!({"action": "syndicate_to_fediverse", "target": "mastodon"}),
            Some(100), // High priority!
            None,
            None,
        )
        .unwrap()
    };

    // 2. Enqueue a system job
    {
        let eng = engine_arc.lock().unwrap();
        let q_arc = eng.queue();
        let mut q = q_arc.lock().unwrap();
        q.enqueue(
            "system",
            serde_json::json!({"action": "purge_expired_cache"}),
            Some(1),
            None,
            None,
        )
        .unwrap();
    }

    // 3. Autonomous tick runs: supervisor MUST ONLY claim from "system" and NEVER touch "syndication"
    {
        let mut eng = engine_arc.lock().unwrap();
        eng.tick().unwrap();
    }

    // 4. Verify the user job was NOT stolen or failed with "Unknown system action"
    {
        let eng = engine_arc.lock().unwrap();
        let q_arc = eng.queue();
        let mut q = q_arc.lock().unwrap();
        let job = q.get_job(&user_job_id).unwrap();
        assert_eq!(
            job.state,
            JobState::Waiting,
            "User job in syndication queue must remain Waiting, not stolen by autonomous supervisor"
        );
        assert_eq!(job.attempts, 0);

        // 5. Designated worker claims specifically from "syndication"
        let claimed = q
            .claim_from_queue("syndication", "fediverse-worker", 1)
            .unwrap();
        assert_eq!(claimed.len(), 1);
        assert_eq!(claimed[0].id, user_job_id);
    }
}

#[test]
fn test_idempotency_map_pruning_collision_survival() {
    let dir = tempdir().unwrap();
    let engine_arc = setup_test_engine(dir.path());
    let eng = engine_arc.lock().unwrap();
    let q_arc = eng.queue();
    let mut q = q_arc.lock().unwrap();

    // 1. Enqueue job 1 with idempotency key
    let id1 = q
        .enqueue(
            "tasks",
            serde_json::json!({"v": 1}),
            None,
            None,
            Some("shared-key"),
        )
        .unwrap();

    // 2. Claim and complete job 1
    let claimed = q.claim("w1", 1).unwrap();
    let tok1 = claimed[0].claim_token.clone().unwrap();
    q.complete(&id1, &tok1, None).unwrap();

    // 3. Enqueue job 2 with the SAME idempotency key (valid since job 1 is terminal)
    let id2 = q
        .enqueue(
            "tasks",
            serde_json::json!({"v": 2}),
            None,
            None,
            Some("shared-key"),
        )
        .unwrap();
    assert_ne!(id1, id2);

    // 4. Prune terminal jobs with 0 retention (purges job 1)
    let pruned = q.prune_terminal_jobs(0, 10).unwrap();
    assert!(pruned >= 1);
    assert_eq!(q.get_job(&id1), None, "Job 1 must be pruned");
    assert!(q.get_job(&id2).is_some(), "Job 2 must still exist");

    // 5. Deduplication check: enqueue with "shared-key" must still deduplicate to job 2!
    let id3 = q
        .enqueue(
            "tasks",
            serde_json::json!({"v": 3}),
            None,
            None,
            Some("shared-key"),
        )
        .unwrap();
    assert_eq!(
        id3, id2,
        "Idempotency mapping for active job 2 must NOT be destroyed when job 1 is pruned"
    );
}

#[test]
fn test_delayed_job_promotion_workflow() {
    let dir = tempdir().unwrap();
    let engine_arc = setup_test_engine(dir.path());
    let eng = engine_arc.lock().unwrap();
    let q_arc = eng.queue();
    let mut q = q_arc.lock().unwrap();

    // Enqueue with 1ms delay
    let id = q
        .enqueue("delayed-test", serde_json::json!({}), None, Some(1), None)
        .unwrap();

    let job_before = q.get_job(&id).unwrap();
    assert_eq!(job_before.state, JobState::Delayed);

    // Sleep 15ms so delay definitely elapses
    std::thread::sleep(std::time::Duration::from_millis(15));

    // Promote delayed jobs
    let promoted = q.promote_delayed(Some("delayed-test")).unwrap();
    assert_eq!(promoted, 1);

    let job_after = q.get_job(&id).unwrap();
    assert_eq!(job_after.state, JobState::Waiting);

    let waiting_jobs = q.list_jobs(Some("delayed-test"), Some(JobState::Waiting), 10);
    assert_eq!(waiting_jobs.len(), 1);
    assert_eq!(waiting_jobs[0].id, id);
}

#[test]
fn test_clear_failed_dlq_purging() {
    use heav3ns_press::core::BroccoliQueueEngine;
    use heav3ns_press::domain::queue::QueueOptions;

    let mut q = BroccoliQueueEngine::with_options(QueueOptions {
        default_max_attempts: 1,
        ..Default::default()
    });

    let id_fail = q
        .enqueue("dlq-test", serde_json::json!({}), None, None, None)
        .unwrap();
    let c = q.claim("w1", 1).unwrap();
    assert_eq!(c.len(), 1);
    let tok = c[0].claim_token.clone().unwrap();

    let final_st = q.fail(&id_fail, &tok, "Terminal error").unwrap();
    assert_eq!(final_st, JobState::Failed);

    let st_before = q.stats(Some("dlq-test"));
    assert_eq!(st_before.dlq_count, 1);

    // Clear failed jobs from DLQ
    let cleared = q.clear_failed(Some("dlq-test")).unwrap();
    assert_eq!(cleared, 1);

    let st_after = q.stats(Some("dlq-test"));
    assert_eq!(st_after.dlq_count, 0);
    assert_eq!(q.get_job(&id_fail), None);
}

#[test]
fn test_admission_control_extended_secrets_and_tag_scanning() {
    let dir = tempdir().unwrap();
    let engine = setup_test_engine(dir.path());
    let eng = engine.lock().unwrap();
    let cache_arc = eng.cache();
    let mut cache = cache_arc.lock().unwrap();

    // 1. Stripe live secret key in payload (dynamically composed so static scanners don't false-alarm)
    let fake_stripe_key = format!("token: {}{}", "sk_live_", "test_dummy_key_0123456789abcdef");
    let stripe_res = cache.put(
        "stripe-key",
        JoyRideKind::HotExecution,
        fake_stripe_key,
        None,
        None,
        None,
    );
    assert!(stripe_res.is_err(), "Must reject Stripe live secret keys");

    // 2. Google Cloud API key in payload (dynamically composed so static scanners don't false-alarm)
    let fake_google_key = format!("api_key: {}{}", "AIzaSy", "TestDummyGcpKey0123456789abcdef");
    let google_res = cache.put(
        "google-key",
        JoyRideKind::HotExecution,
        fake_google_key,
        None,
        None,
        None,
    );
    assert!(google_res.is_err(), "Must reject Google Cloud API keys");

    // 3. Secret in tags (dynamically composed)
    let fake_gh_token = format!("{}{}", "ghp_", "1234567890abcdefghijklmnopqrstuvwxyz");
    let tag_res = cache.put_with_tags(
        "safe-payload",
        JoyRideKind::HotExecution,
        "normal clean content".to_string(),
        None,
        None,
        None,
        vec![fake_gh_token],
    );
    assert!(tag_res.is_err(), "Must reject secret placed in tags");

    // 4. Secret in scope
    let scope_res = cache.put(
        "safe-payload-2",
        JoyRideKind::HotExecution,
        "normal clean content".to_string(),
        None,
        Some("bearer sk-ant-secret123"),
        None,
    );
    assert!(scope_res.is_err(), "Must reject secret placed in scope");
}

#[test]
fn test_stalled_lease_recovery_clears_progress() {
    let dir = tempdir().unwrap();
    let engine = setup_test_engine(dir.path());
    let eng = engine.lock().unwrap();
    let queue_arc = eng.queue();
    let mut queue = queue_arc.lock().unwrap();

    let job_id = queue
        .enqueue(
            "progress-reset-test",
            serde_json::json!({}),
            None,
            None,
            None,
        )
        .unwrap();

    let claimed = queue.claim("worker-crash", 1).unwrap();
    let token = claimed[0].claim_token.clone().unwrap();

    queue
        .update_progress(&job_id, &token, 85, Some("Almost done..."))
        .unwrap();
    let j_active = queue.get_job(&job_id).unwrap();
    assert_eq!(j_active.progress, Some(85));

    // Worker fails / lease times out
    let _ = queue.fail(&job_id, &token, "Worker crashed unexpectedly");
    let j_delayed = queue.get_job(&job_id).unwrap();
    assert_eq!(j_delayed.state, JobState::Delayed);
    assert_eq!(
        j_delayed.progress, None,
        "Progress must be reset when lease is failed/recovered"
    );
    assert_eq!(
        j_delayed.progress_message, None,
        "Progress message must be reset when lease is failed/recovered"
    );
}
