// [LAYER: INFRASTRUCTURE]
// Integration Test: Autonomous Operations, Self-Healing, and Long-Duration Endurance Loop

use std::sync::{Arc, Mutex};
use tempfile::tempdir;

use heav3ns_press::core::AutonomousEngine;
use heav3ns_press::domain::content::ContentStatus;
use heav3ns_press::domain::health::HealthState;
use heav3ns_press::domain::policy::{PublishingPolicy, ResourceLimits, RetentionPolicy};
use heav3ns_press::infrastructure::{
    BackupManager, CasStore, FileContentStore, StateReconciler, SysInspector,
};
use heav3ns_press::plumbing::time::now_utc;

fn setup_test_engine(dir: &std::path::Path) -> AutonomousEngine {
    let store = Arc::new(Mutex::new(FileContentStore::new(dir.join("data")).unwrap()));
    let cas = Arc::new(Mutex::new(CasStore::new(dir.join("cas")).unwrap()));
    let backup = Arc::new(Mutex::new(BackupManager::new(dir.join("backups")).unwrap()));
    let reconciler = Arc::new(Mutex::new(
        StateReconciler::new(dir.join("quarantine")).unwrap(),
    ));
    let validator = Arc::new(SysInspector::new(dir));

    AutonomousEngine::new(
        store,
        cas,
        backup,
        validator,
        reconciler,
        PublishingPolicy::default(),
        RetentionPolicy::default(),
        ResourceLimits::default(),
    )
}

#[test]
fn test_autonomous_scheduled_publishing_lifecycle() {
    let dir = tempdir().unwrap();
    let mut engine = setup_test_engine(dir.path());
    engine.bootstrap().unwrap();

    let content_svc = engine.content_service();

    // 1. Create a draft
    let draft = content_svc
        .create_draft("future-post", "Future Post", "Coming soon...", "Author")
        .unwrap();

    // 2. Schedule for 1 hour in the future
    let future_time = now_utc() + chrono::Duration::hours(1);
    content_svc
        .schedule_publication(&draft.slug, future_time)
        .unwrap();

    // 3. Tick: item must NOT be published yet
    engine.tick().unwrap();
    let item_pre = content_svc.get_by_slug("future-post").unwrap().unwrap();
    assert!(!item_pre.is_publicly_visible());

    // 4. Update scheduled time to the past (simulating time arrival)
    let past_time = now_utc() - chrono::Duration::seconds(5);
    content_svc
        .schedule_publication(&draft.slug, past_time)
        .unwrap();

    // 5. Tick: autonomous supervisor must detect and publish immediately!
    engine.tick().unwrap();
    let item_post = content_svc.get_by_slug("future-post").unwrap().unwrap();
    assert!(item_post.is_publicly_visible());
    match item_post.status {
        ContentStatus::Published(_) => {}
        _ => panic!("Expected status to be Published"),
    }
}

#[test]
fn test_self_healing_from_corrupted_state() {
    let dir = tempdir().unwrap();
    let mut engine = setup_test_engine(dir.path());
    engine.bootstrap().unwrap();

    let content_svc = engine.content_service();

    // 1. Create item and update it to create revision 1 and revision 2
    let item = content_svc
        .create_draft("bitrot-post", "Original Title", "Original Body", "Author")
        .unwrap();
    content_svc.publish_now(&item.slug).unwrap();

    let updated = content_svc
        .update_content(&item.slug, "Updated Title", "Updated Body", "Author")
        .unwrap();
    assert_eq!(updated.version, 2);

    // 2. Intentionally inject bitrot into data storage directly on disk
    let items_file = dir.path().join("data").join("items.json");
    let content = std::fs::read_to_string(&items_file).unwrap();
    let corrupted = content.replace("Updated Body", "CORRUPTED DISK DATA!");
    std::fs::write(&items_file, corrupted).unwrap();

    // Reload state from disk to simulate store detecting the corruption
    let mut engine_after_reboot = setup_test_engine(dir.path());

    // 3. Run autonomous tick (triggering self-healing)
    engine_after_reboot.tick().unwrap();

    // 4. Verify that self-healing rolled back to the last intact revision!
    let healed = engine_after_reboot
        .content_service()
        .get_by_slug("bitrot-post")
        .unwrap()
        .expect("Healed item must exist");
    assert!(healed.verify_integrity());
    assert_eq!(healed.title, "Updated Title");
    assert_eq!(healed.body, "Updated Body");
}

#[test]
fn test_quarantine_isolation_without_data_loss() {
    let dir = tempdir().unwrap();
    let mut engine = setup_test_engine(dir.path());
    engine.bootstrap().unwrap();

    let content_svc = engine.content_service();

    // Create item
    let _item = content_svc
        .create_draft("orphan-corrupt", "Orphan Title", "Orphan Body", "Author")
        .unwrap();

    // Corrupt items.json on disk directly
    let items_file = dir.path().join("data").join("items.json");
    let content = std::fs::read_to_string(&items_file).unwrap();
    let corrupted = content.replace("Orphan Body", "FATAL UNRECOVERABLE CORRUPTION!");
    std::fs::write(&items_file, corrupted).unwrap();

    // Delete revisions and truncate WAL so no rollback is possible
    let revs_file = dir.path().join("data").join("revisions.json");
    std::fs::write(&revs_file, "[]").unwrap();
    let wal_file = dir.path().join("data").join("wal.log");
    std::fs::write(&wal_file, "").unwrap();

    let mut engine_reboot = setup_test_engine(dir.path());

    // Run tick: cannot restore from revision, so must isolate to quarantine!
    engine_reboot.tick().unwrap();

    let diag = engine_reboot.diagnostics().unwrap();
    assert_eq!(diag.state, HealthState::Degraded);
    assert!(diag.quarantined_items > 0);

    // Verify raw forensic file was created
    let quarantine_dir = dir.path().join("quarantine");
    let files: Vec<_> = std::fs::read_dir(&quarantine_dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .collect();
    assert!(files
        .iter()
        .any(|f| f.path().extension().and_then(|s| s.to_str()) == Some("raw")));

    // Verify item is removed from active store (quarantined out of circulation)
    assert!(engine_reboot
        .content_service()
        .get_by_slug("orphan-corrupt")
        .unwrap()
        .is_none());

    // Subsequent tick must NOT re-quarantine or create duplicate records
    let raw_count_before = files
        .iter()
        .filter(|f| f.path().extension().and_then(|s| s.to_str()) == Some("raw"))
        .count();
    engine_reboot.tick().unwrap();
    let raw_count_after = std::fs::read_dir(&quarantine_dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|f| f.path().extension().and_then(|s| s.to_str()) == Some("raw"))
        .count();
    assert_eq!(raw_count_before, raw_count_after);
}

#[test]
fn test_long_duration_unattended_endurance_simulation() {
    let dir = tempdir().unwrap();
    let mut engine = setup_test_engine(dir.path());
    engine.bootstrap().unwrap();

    let content_svc = engine.content_service();

    // Simulate 50 operational ticks of unattended execution
    for tick in 1..=50 {
        // Every 5 ticks, publish a new post
        if tick % 5 == 0 {
            let slug = format!("article-{tick}");
            let title = format!("Autonomous Article {tick}");
            let body = format!("Content written at tick {tick}");
            let item = content_svc
                .create_draft(&slug, &title, &body, "EnduranceAgent")
                .unwrap();
            content_svc.publish_now(&item.slug).unwrap();
        }

        // Every 10 ticks, schedule a post
        if tick % 10 == 0 {
            let slug = format!("scheduled-{tick}");
            let title = format!("Scheduled at tick {tick}");
            let body = format!("Scheduled body {tick}");
            let item = content_svc
                .create_draft(&slug, &title, &body, "EnduranceAgent")
                .unwrap();
            let publish_time =
                now_utc() + chrono::Duration::seconds(if tick % 20 == 0 { -1 } else { 100 });
            content_svc
                .schedule_publication(&item.slug, publish_time)
                .unwrap();
        }

        // Run the autonomous tick
        engine.tick().unwrap();
    }

    let diag = engine.diagnostics().unwrap();
    assert_eq!(diag.autonomous_ticks_total, 51); // 1 from bootstrap + 50 ticks
    assert!(diag.total_items >= 10);
    assert!(diag.published_items >= 10);
    assert_eq!(diag.state, HealthState::Green);
}

#[test]
fn test_concurrent_multi_threaded_read_write_stress() {
    let dir = tempdir().unwrap();
    let engine = Arc::new(Mutex::new(setup_test_engine(dir.path())));
    {
        let mut eng = engine.lock().unwrap();
        eng.bootstrap().unwrap();
    }

    let mut handles = Vec::new();

    // 4 Concurrent Writer Threads
    for t_id in 0..4 {
        let eng_ref = engine.clone();
        handles.push(std::thread::spawn(move || {
            for i in 0..15 {
                let slug = format!("t{t_id}-item-{i}");
                let title = format!("Thread {t_id} Post {i}");
                let body = format!("Body generated by worker {t_id} iteration {i}");

                let eng = eng_ref.lock().unwrap();
                let svc = eng.content_service();
                let item = svc
                    .create_draft(&slug, &title, &body, "WriterThread")
                    .unwrap();
                drop(eng);

                // Update to generate version 2 revision
                let eng = eng_ref.lock().unwrap();
                let svc = eng.content_service();
                let updated = svc
                    .update_content(
                        &item.slug,
                        &format!("{title} (v2)"),
                        &format!("{body} (updated payload)"),
                        "WriterThread",
                    )
                    .unwrap();
                assert_eq!(updated.version, 2);

                if i % 2 == 0 {
                    let _ = svc.publish_now(&item.slug).unwrap();
                }
            }
        }));
    }

    // 3 Concurrent Reader Threads
    for _ in 0..3 {
        let eng_ref = engine.clone();
        handles.push(std::thread::spawn(move || {
            for _ in 0..25 {
                let eng = eng_ref.lock().unwrap();
                let svc = eng.content_service();
                let _ = svc.list_public(20, 0).unwrap();
                let _ = svc.search("worker", 10).unwrap();
                drop(eng);
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
        }));
    }

    // 1 Concurrent Backup Thread
    {
        let eng_ref = engine.clone();
        handles.push(std::thread::spawn(move || {
            for _ in 0..3 {
                std::thread::sleep(std::time::Duration::from_millis(15));
                let eng = eng_ref.lock().unwrap();
                let _ = eng.preservation().create_verified_backup().unwrap();
            }
        }));
    }

    // 1 Concurrent Autonomous Supervisor Loop Thread
    {
        let eng_ref = engine.clone();
        handles.push(std::thread::spawn(move || {
            for _ in 0..8 {
                std::thread::sleep(std::time::Duration::from_millis(10));
                let mut eng = eng_ref.lock().unwrap();
                eng.tick().unwrap();
            }
        }));
    }

    for h in handles {
        h.join().expect("Worker thread panicked!");
    }

    // Final reconciliation cycle
    let mut eng = engine.lock().unwrap();
    eng.tick().unwrap();

    let diag = eng.diagnostics().unwrap();
    assert_eq!(diag.state, HealthState::Green);
    assert!(diag.total_items >= 60); // 4 * 15 + 1 welcome = 61
}

#[test]
fn test_snapshot_corrupted_json_autonomous_recovery() {
    let dir = tempdir().unwrap();
    let mut engine = setup_test_engine(dir.path());
    engine.bootstrap().unwrap();

    let content_svc = engine.content_service();
    for i in 1..=5 {
        let slug = format!("post-{i}");
        let title = format!("Post {i}");
        let body = format!("Body {i}");
        let item = content_svc
            .create_draft(&slug, &title, &body, "Author")
            .unwrap();
        content_svc.publish_now(&item.slug).unwrap();
    }
    drop(content_svc);
    drop(engine);

    // Corrupt items.json with truncated syntax error (simulating sudden torn write or bitrot)
    let items_file = dir.path().join("data").join("items.json");
    std::fs::write(&items_file, "[{\"id\":\"cnt_corrupted_trunc").unwrap();

    // Reopen store: must autonomously recover from revisions!
    let mut engine_reboot = setup_test_engine(dir.path());
    engine_reboot.tick().unwrap();

    // Verify raw forensic file was preserved
    let data_dir = dir.path().join("data");
    let files: Vec<_> = std::fs::read_dir(&data_dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .collect();
    assert!(files.iter().any(|f| f
        .file_name()
        .to_string_lossy()
        .starts_with("items.corrupted")));

    // Verify all 5 posts + welcome post were reconstructed and pass integrity checks
    let svc = engine_reboot.content_service();
    for i in 1..=5 {
        let item = svc
            .get_by_slug(&format!("post-{i}"))
            .unwrap()
            .expect("Item must be recovered");
        assert!(item.verify_integrity());
        assert_eq!(item.title, format!("Post {i}"));
    }
    assert_eq!(
        engine_reboot.diagnostics().unwrap().state,
        HealthState::Green
    );
}

#[test]
fn test_corrupted_wal_mid_stream_resilience() {
    let dir = tempdir().unwrap();
    let mut engine = setup_test_engine(dir.path());
    engine.bootstrap().unwrap();

    let content_svc = engine.content_service();
    let post1 = content_svc
        .create_draft("wal-post-1", "Post 1", "Body 1", "Author")
        .unwrap();
    drop(content_svc);
    drop(engine);

    // Append corrupt line followed by valid line in wal.log
    let wal_path = dir.path().join("data").join("wal.log");
    let mut wal_file = std::fs::OpenOptions::new()
        .append(true)
        .open(&wal_path)
        .unwrap();
    use std::io::Write;
    writeln!(wal_file, "{{\"malformed\": \"corrupt_json_missing_brace").unwrap();
    wal_file.write_all(b"\xFF\xFE\x00\x01\n").unwrap(); // non-utf8 line

    let valid_post2 = heav3ns_press::domain::content::ContentItem::new(
        "wal-post-2",
        "Post 2",
        "Body 2",
        "Author",
    )
    .unwrap();
    let valid_wal_entry = serde_json::json!({
        "SaveItem": valid_post2
    });
    writeln!(wal_file, "{valid_wal_entry}").unwrap();
    drop(wal_file);

    // Boot new engine: must survive corrupted lines, preserve them in forensic log, and apply valid entry!
    let mut engine_reboot = setup_test_engine(dir.path());
    engine_reboot.tick().unwrap();

    let svc = engine_reboot.content_service();
    let p1 = svc
        .get_by_slug("wal-post-1")
        .unwrap()
        .expect("Post 1 must exist");
    assert_eq!(p1.id, post1.id);
    let p2 = svc
        .get_by_slug("wal-post-2")
        .unwrap()
        .expect("Post 2 must be recovered from WAL");
    assert_eq!(p2.title, "Post 2");

    // Verify wal.corrupted log file exists
    let data_dir = dir.path().join("data");
    let files: Vec<_> = std::fs::read_dir(&data_dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .collect();
    assert!(files
        .iter()
        .any(|f| f.file_name().to_string_lossy().starts_with("wal.corrupted")));
}

#[test]
fn test_path_traversal_and_malicious_input_resistance() {
    let dir = tempdir().unwrap();
    let mut engine = setup_test_engine(dir.path());
    engine.bootstrap().unwrap();

    let content_svc = engine.content_service();

    // 1. Path traversal in slug is safely slugified or rejected
    let traversal_draft = content_svc.create_draft(
        "../../../etc/passwd",
        "Path Traversal Title",
        "Body",
        "Author",
    );
    if let Ok(item) = traversal_draft {
        assert!(!item.slug.contains('/'));
        assert!(!item.slug.contains(".."));
    }

    // 2. Reserved slugs are strictly rejected
    assert!(content_svc
        .create_draft("healthz", "Health Probe", "Body", "Author")
        .is_err());
    assert!(content_svc
        .create_draft("api", "API", "Body", "Author")
        .is_err());
    assert!(content_svc
        .create_draft("sitemap", "Sitemap", "Body", "Author")
        .is_err());

    // 3. Backup ID path traversal
    let bkp_engine = engine.backup_engine();
    let mut b = bkp_engine.lock().unwrap();
    assert!(!b.verify_backup("../../etc/shadow").unwrap());
    assert!(b.restore_backup("../../etc/shadow").is_err());

    // 4. Corrupted ledger recovery in StateReconciler
    let ledger_path = dir.path().join("quarantine").join("ledger.json");
    std::fs::write(&ledger_path, "MALFORMED GARBAGE LEDGER JSON").unwrap();
    // Run tick which queries quarantine state for diagnostics
    engine.tick().unwrap();
    let diag = engine.diagnostics().unwrap();
    assert_eq!(diag.quarantined_items, 0);

    // Verify ledger.corrupted.*.json was created
    let q_dir = dir.path().join("quarantine");
    let q_files: Vec<_> = std::fs::read_dir(&q_dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .collect();
    assert!(q_files.iter().any(|f| f
        .file_name()
        .to_string_lossy()
        .starts_with("ledger.corrupted")));
}

#[test]
fn test_imported_items_self_healing_resilience() {
    let dir1 = tempdir().unwrap();
    let mut engine1 = setup_test_engine(dir1.path());
    engine1.bootstrap().unwrap();

    let content_svc1 = engine1.content_service();
    let item = content_svc1
        .create_draft(
            "import-heal",
            "Imported Title",
            "Intact imported body",
            "Author",
        )
        .unwrap();
    content_svc1.publish_now(&item.slug).unwrap();

    let export_dir = dir1.path().join("exports");
    engine1
        .preservation()
        .export_to_portable_directory(&export_dir)
        .unwrap();

    // Import into fresh engine
    let dir2 = tempdir().unwrap();
    let mut engine2 = setup_test_engine(dir2.path());
    engine2.bootstrap().unwrap();
    let imported_count = engine2
        .preservation()
        .import_from_portable_directory(&export_dir)
        .unwrap();
    assert_eq!(imported_count, 2); // welcome + import-heal

    // Corrupt imported item in items.json
    let items_file = dir2.path().join("data").join("items.json");
    let text = std::fs::read_to_string(&items_file).unwrap();
    let corrupted = text.replace("Intact imported body", "CORRUPTED DISK DATA!");
    std::fs::write(&items_file, corrupted).unwrap();

    // Reopen engine and tick: must self-heal using the initial revision saved during import!
    let mut engine2_reboot = setup_test_engine(dir2.path());
    engine2_reboot.tick().unwrap();

    let healed = engine2_reboot
        .content_service()
        .get_by_slug("import-heal")
        .unwrap()
        .expect("Item must exist");
    assert!(healed.verify_integrity());
    assert_eq!(healed.body, "Intact imported body");
}
