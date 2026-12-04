// [LAYER: INFRASTRUCTURE]
// Integration Test: Model Context Protocol (MCP) Stdio Tools & Execution Engine

use std::sync::{Arc, Mutex};
use tempfile::tempdir;

use heav3ns_press::core::AutonomousEngine;
use heav3ns_press::domain::policy::{PublishingPolicy, ResourceLimits, RetentionPolicy};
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
fn test_mcp_lifecycle_and_tool_execution() {
    let dir = tempdir().unwrap();
    let engine = setup_test_engine(dir.path());

    // 1. Tool: publish_post
    {
        let eng = engine.lock().unwrap();
        let post = eng
            .content_service()
            .create_draft(
                "agent-created",
                "Agent Created Title",
                "Autonomous post written by agent.",
                "Antigravity",
            )
            .unwrap();
        let published = eng.content_service().publish_now(&post.slug).unwrap();
        assert_eq!(published.slug, "agent-created");
        assert!(published.is_publicly_visible());
    }

    // 2. Tool: get_post
    {
        let eng = engine.lock().unwrap();
        let item = eng
            .content_service()
            .get_by_slug("agent-created")
            .unwrap()
            .unwrap();
        assert_eq!(item.title, "Agent Created Title");
        assert_eq!(item.version, 1);
    }

    // 3. Tool: search_posts
    {
        let eng = engine.lock().unwrap();
        let results = eng.content_service().search("Autonomous post", 10).unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].slug, "agent-created");
    }

    // 4. Update post to version 2
    {
        let eng = engine.lock().unwrap();
        let updated = eng
            .content_service()
            .update_content(
                "agent-created",
                "Agent Created Title v2",
                "Updated body content.",
                "Antigravity",
            )
            .unwrap();
        assert_eq!(updated.version, 2);
    }

    // 5. Tool: list_revisions
    {
        let eng = engine.lock().unwrap();
        let item = eng
            .content_service()
            .get_by_slug("agent-created")
            .unwrap()
            .unwrap();
        let revs = eng.content_service().get_revisions(&item.id).unwrap();
        assert_eq!(revs.len(), 2);
    }

    // 6. Tool: rollback_revision to version 1
    {
        let eng = engine.lock().unwrap();
        let rolled_back = eng
            .content_service()
            .rollback_to_revision("agent-created", 1)
            .unwrap();
        assert_eq!(rolled_back.version, 3);
        assert_eq!(rolled_back.title, "Agent Created Title");
        assert_eq!(rolled_back.body, "Autonomous post written by agent.");
    }

    // 7. Tool: create_backup and list_backups
    {
        let eng = engine.lock().unwrap();
        let bkp_id = eng.preservation().create_verified_backup().unwrap();
        let bkp_engine = eng.backup_engine();
        let b = bkp_engine.lock().unwrap();
        let list = b.list_backups().unwrap();
        assert!(!list.is_empty());
        assert!(list
            .iter()
            .any(|bkp| bkp.backup_id == bkp_id && bkp.verified));
    }

    // 8. Tool: run_tick and get_diagnostics
    {
        let mut eng = engine.lock().unwrap();
        eng.tick().unwrap();
        let diag = eng.diagnostics().unwrap();
        assert_eq!(
            diag.state,
            heav3ns_press::domain::health::HealthState::Green
        );
        assert!(diag.total_items >= 2); // welcome + agent-created
        assert!(diag.autonomous_ticks_total >= 1);
        assert!(diag.cache_stats.is_some());
        assert!(diag.queue_stats.is_some());
    }

    // 9. JoyRide Execution Cache Integration
    {
        let eng = engine.lock().unwrap();
        let cache_arc = eng.cache();
        let mut cache = cache_arc.lock().unwrap();

        cache
            .put(
                "joyride:hot:test:1",
                heav3ns_press::domain::joyride::JoyRideKind::HotExecution,
                "cached-rendered-html".to_string(),
                None,
                Some("mcp-scope"),
                Some("task-42"),
            )
            .unwrap();

        let val = cache.get("joyride:hot:test:1");
        assert_eq!(val, Some("cached-rendered-html".to_string()));

        let stats = cache.stats();
        assert_eq!(stats.hits, 1);
        assert_eq!(stats.total_entries, 1);
    }

    // 10. BroccoliQueue Background Execution Integration
    {
        let eng = engine.lock().unwrap();
        let queue_arc = eng.queue();
        let mut queue = queue_arc.lock().unwrap();

        let job_id = queue
            .enqueue(
                "syndication",
                serde_json::json!({"action": "ping_sitemap"}),
                Some(10),
                None,
                Some("idemp-mcp-test"),
            )
            .unwrap();

        let claimed = queue.claim("agent-worker-1", 1).unwrap();
        assert_eq!(claimed.len(), 1);
        assert_eq!(claimed[0].id, job_id);
        let token = claimed[0].claim_token.clone().unwrap();

        queue
            .complete(
                &job_id,
                &token,
                Some(serde_json::json!({"status": "pinged"})),
            )
            .unwrap();

        let stats = queue.stats(Some("syndication"));
        assert_eq!(stats.completed, 1);
        assert_eq!(stats.total_processed, 1);
    }

    // 11. MCP Tool: explain_cache_entry
    {
        let eng = engine.lock().unwrap();
        let cache_arc = eng.cache();
        let cache = cache_arc.lock().unwrap();
        let expl = cache.explain("joyride:hot:test:1").unwrap();
        assert_eq!(expl.key, "joyride:hot:test:1");
        assert_eq!(expl.scope, "mcp-scope");
        assert_eq!(expl.owner_task_id.as_deref(), Some("task-42"));
        assert!(expl.reusable);
        assert!(!expl.is_stale);
    }

    // 12. MCP Tool: retry_task
    {
        let eng = engine.lock().unwrap();
        let queue_arc = eng.queue();
        let mut queue = queue_arc.lock().unwrap();

        let job_id = queue
            .enqueue("failure-queue", serde_json::json!({}), None, None, None)
            .unwrap();
        let claimed = queue.claim("w-failing", 1).unwrap();
        let tok = claimed[0].claim_token.clone().unwrap();
        queue.fail(&job_id, &tok, "Err 1").unwrap();
        queue.cancel(&job_id).unwrap();

        let retried = queue.retry(&job_id).unwrap();
        assert_eq!(
            retried.state,
            heav3ns_press::domain::queue::JobState::Waiting
        );
        assert_eq!(retried.attempts, 0);
    }

    // 13. Invalidate Cache Prefix & Tag
    {
        let eng = engine.lock().unwrap();
        let cache_arc = eng.cache();
        let mut cache = cache_arc.lock().unwrap();
        cache
            .put_with_tags(
                "joyride:hot:render:page1",
                heav3ns_press::domain::joyride::JoyRideKind::HotExecution,
                "p1".to_string(),
                None,
                None,
                None,
                vec!["html".to_string()],
            )
            .unwrap();
        let evicted = cache.invalidate_prefix("joyride:hot:render:");
        assert_eq!(evicted, 1);
        assert!(!cache.has("joyride:hot:render:page1"));
    }

    // 14. Job Progress Reporting
    {
        let eng = engine.lock().unwrap();
        let queue_arc = eng.queue();
        let mut queue = queue_arc.lock().unwrap();
        let job_id = queue
            .enqueue("sync", serde_json::json!({}), Some(100), None, None)
            .unwrap();
        let claimed = queue.claim("worker-sync", 1).unwrap();
        assert_eq!(claimed[0].id, job_id);
        let tok = claimed[0].claim_token.as_ref().unwrap();
        queue
            .update_progress(&job_id, tok, 45, Some("Processing batch 2"))
            .unwrap();
        let j = queue.get_job(&job_id).unwrap();
        assert_eq!(j.progress, Some(45));
        assert_eq!(j.progress_message.as_deref(), Some("Processing batch 2"));
    }

    // 15. Drain and Bulk Retry
    {
        let eng = engine.lock().unwrap();
        let queue_arc = eng.queue();
        let mut queue = queue_arc.lock().unwrap();
        let _id = queue
            .enqueue("drain-test", serde_json::json!({}), None, None, None)
            .unwrap();
        let drained = queue.drain("drain-test").unwrap();
        assert_eq!(drained, 1);
        let retried = queue.retry_all_failed(Some("drain-test")).unwrap();
        assert_eq!(retried, 0);

        // 16. Claim From Queue and Clear Failed
        let id_spec = queue
            .enqueue("specific-q", serde_json::json!({}), None, None, None)
            .unwrap();
        let c = queue.claim_from_queue("specific-q", "w-spec", 1).unwrap();
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].id, id_spec);
        let tok = c[0].claim_token.as_ref().unwrap();
        queue.complete(&id_spec, tok, None).unwrap();

        let cleared = queue.clear_failed(Some("specific-q")).unwrap();
        assert_eq!(cleared, 0);
        assert_eq!(queue.stats(Some("specific-q")).dlq_count, 0);
    }
}
