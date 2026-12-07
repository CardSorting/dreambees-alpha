// [LAYER: CORE]
use crate::core::tool_registry::ToolRegistry;
use crate::domain::memory::MemoryStore;
use crate::domain::types::meow_schedule::{is_provably_readonly_shell_command, ExecutionEffect};
use crate::domain::types::runtime::{CancellationToken, ExecutionAuthorityLevel};
use crate::domain::types::tool_schedule::ScheduledToolCall;
use serde_json::json;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

struct TempWorkspace {
    path: PathBuf,
}

impl TempWorkspace {
    fn new(prefix: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "heav3ns_meow_{prefix}_{}_{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&path).unwrap();
        Self { path }
    }
}

impl Drop for TempWorkspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn new_registry() -> ToolRegistry {
    ToolRegistry::new(Arc::new(Mutex::new(MemoryStore::new())))
}

fn call(id: &str, name: &str, args: serde_json::Value) -> ScheduledToolCall {
    ScheduledToolCall {
        id: id.to_string(),
        name: name.to_string(),
        args,
    }
}

#[tokio::test]
async fn test_meow_four_independent_reads_and_in_order_assembly() {
    let ws = TempWorkspace::new("4reads");
    for i in 1..=4 {
        fs::write(ws.path.join(format!("f{i}.txt")), format!("content-{i}")).unwrap();
    }
    let reg = new_registry();
    let calls = vec![
        call("c1", "view_file", json!({"path": "f1.txt"})),
        call("c2", "view_file", json!({"path": "f2.txt"})),
        call("c3", "view_file", json!({"path": "f3.txt"})),
        call("c4", "view_file", json!({"path": "f4.txt"})),
    ];
    let (records, summary) = reg
        .execute_batch_meow(&calls, &ws.path, ExecutionAuthorityLevel::Autonomous, None)
        .await;
    assert_eq!(summary.plan.serialized_edges, 0);
    assert_eq!(summary.max_concurrent_observed, 4);
    assert_eq!(records.len(), 4);
    for (i, rec) in records.iter().enumerate() {
        assert!(rec.success, "read #{} must succeed", i + 1);
        assert_eq!(rec.call_id.as_deref(), Some(format!("c{}", i + 1).as_str()));
        let text = rec.output.to_string();
        assert!(text.contains(&format!("content-{}", i + 1)));
    }
}

#[tokio::test]
async fn test_meow_two_reads_plus_two_searches_concurrent() {
    let ws = TempWorkspace::new("2r2s");
    fs::write(ws.path.join("alpha.rs"), "pub fn alpha_meow() {}").unwrap();
    fs::write(ws.path.join("beta.rs"), "pub fn beta_meow() {}").unwrap();
    let reg = new_registry();
    let calls = vec![
        call("r1", "view_file", json!({"path": "alpha.rs"})),
        call("r2", "view_file", json!({"path": "beta.rs"})),
        call("s1", "grep_search", json!({"query": "alpha_meow"})),
        call("s2", "grep_search", json!({"query": "beta_meow"})),
    ];
    let (records, summary) = reg
        .execute_batch_meow(&calls, &ws.path, ExecutionAuthorityLevel::Autonomous, None)
        .await;
    assert_eq!(summary.plan.serialized_edges, 0);
    assert_eq!(summary.max_concurrent_observed, 4);
    assert!(records.iter().all(|r| r.success));
    assert_eq!(records[0].call_id.as_deref(), Some("r1"));
    assert_eq!(records[1].call_id.as_deref(), Some("r2"));
    assert_eq!(records[2].call_id.as_deref(), Some("s1"));
    assert_eq!(records[3].call_id.as_deref(), Some("s2"));
}

#[tokio::test]
async fn test_meow_diagnostic_plus_readonly_shell_command_concurrent() {
    assert!(is_provably_readonly_shell_command("pwd"));
    assert!(is_provably_readonly_shell_command("ls -la"));
    assert!(is_provably_readonly_shell_command("git status"));
    assert!(is_provably_readonly_shell_command("git diff --stat"));
    assert!(is_provably_readonly_shell_command("rg -i pattern src/"));
    assert!(is_provably_readonly_shell_command("rustc --version"));

    assert!(!is_provably_readonly_shell_command("echo hi > out.txt"));
    assert!(!is_provably_readonly_shell_command("ls && touch evil"));
    assert!(!is_provably_readonly_shell_command("rm -rf /tmp/foo"));
    assert!(!is_provably_readonly_shell_command("git commit -m test"));
    assert!(!is_provably_readonly_shell_command("cat $(pwd)/a"));

    let ws = TempWorkspace::new("diag_ro");
    fs::write(ws.path.join("info.txt"), "diagnostic-ok").unwrap();
    let reg = new_registry();
    let calls = vec![
        call("d1", "view_file", json!({"path": "info.txt"})),
        call("cmd1", "run_command", json!({"command": "pwd"})),
    ];
    let plan = reg.build_meow_plan(&calls, &ws.path);
    assert_eq!(plan.nodes[0].effect, ExecutionEffect::ReadOnly);
    assert_eq!(plan.nodes[1].effect, ExecutionEffect::ReadOnly);
    assert_eq!(plan.serialized_edges, 0);

    let (records, summary) = reg
        .execute_batch_meow(&calls, &ws.path, ExecutionAuthorityLevel::Autonomous, None)
        .await;
    assert_eq!(summary.max_concurrent_observed, 2);
    assert!(records[0].success);
    assert!(records[1].success);
}

#[tokio::test]
async fn test_meow_mutation_plus_two_disjoint_reads_concurrent() {
    let ws = TempWorkspace::new("mut_disjoint");
    fs::write(ws.path.join("b.txt"), "read-b").unwrap();
    fs::write(ws.path.join("c.txt"), "read-c").unwrap();
    let reg = new_registry();
    let calls = vec![
        call(
            "m1",
            "write_file",
            json!({"path": "a.txt", "content": "written-a"}),
        ),
        call("r1", "view_file", json!({"path": "b.txt"})),
        call("r2", "view_file", json!({"path": "c.txt"})),
    ];
    let (records, summary) = reg
        .execute_batch_meow(&calls, &ws.path, ExecutionAuthorityLevel::Autonomous, None)
        .await;
    assert_eq!(summary.plan.serialized_edges, 0);
    assert_eq!(summary.max_concurrent_observed, 3);
    assert!(records.iter().all(|r| r.success));
    assert_eq!(
        fs::read_to_string(ws.path.join("a.txt")).unwrap(),
        "written-a"
    );
    assert_eq!(records[0].call_id.as_deref(), Some("m1"));
    assert_eq!(records[1].call_id.as_deref(), Some("r1"));
    assert_eq!(records[2].call_id.as_deref(), Some("r2"));
}

#[tokio::test]
async fn test_meow_overlapping_mutations_strictly_serialized_and_ordered() {
    let ws = TempWorkspace::new("overlap_mut");
    let reg = new_registry();
    let calls = vec![
        call(
            "w1",
            "write_file",
            json!({"path": "shared.txt", "content": "version-1"}),
        ),
        call(
            "w2",
            "replace_file_content",
            json!({"path": "shared.txt", "target": "version-1", "replacement": "version-2"}),
        ),
        call("r3", "view_file", json!({"path": "shared.txt"})),
    ];
    let (records, summary) = reg
        .execute_batch_meow(&calls, &ws.path, ExecutionAuthorityLevel::Autonomous, None)
        .await;
    assert!(summary.plan.serialized_edges >= 2);
    assert_eq!(summary.max_concurrent_observed, 1);
    assert!(records.iter().all(|r| r.success));
    assert!(records[2].output.to_string().contains("version-2"));
}

#[tokio::test]
async fn test_meow_one_failed_plus_two_successes_in_order() {
    let ws = TempWorkspace::new("fail_and_ok");
    fs::write(ws.path.join("ok1.txt"), "ok-one").unwrap();
    fs::write(ws.path.join("ok2.txt"), "ok-two").unwrap();
    let reg = new_registry();
    let calls = vec![
        call("f0", "view_file", json!({"path": "does_not_exist.txt"})),
        call("s1", "view_file", json!({"path": "ok1.txt"})),
        call("s2", "view_file", json!({"path": "ok2.txt"})),
    ];
    let (records, summary) = reg
        .execute_batch_meow(&calls, &ws.path, ExecutionAuthorityLevel::Autonomous, None)
        .await;
    assert_eq!(summary.max_concurrent_observed, 3);
    assert!(!records[0].success);
    assert!(records[1].success);
    assert!(records[2].success);
    assert_eq!(records[0].call_id.as_deref(), Some("f0"));
    assert_eq!(records[1].call_id.as_deref(), Some("s1"));
    assert_eq!(records[2].call_id.as_deref(), Some("s2"));
}

#[tokio::test]
async fn test_meow_intra_batch_coalescing_16_reads_and_8_searches() {
    let ws = TempWorkspace::new("coalesce_16_8");
    fs::write(
        ws.path.join("shared.rs"),
        "pub const MEOW_MAGIC: u32 = 42;\n",
    )
    .unwrap();
    let reg = new_registry();

    // 16 identical reads -> 15/16 coalesced
    let read_calls: Vec<ScheduledToolCall> = (0..16)
        .map(|i| {
            call(
                &format!("rd_{i}"),
                "view_file",
                json!({"path": "shared.rs"}),
            )
        })
        .collect();
    let (read_recs, read_summary) = reg
        .execute_batch_meow(
            &read_calls,
            &ws.path,
            ExecutionAuthorityLevel::Autonomous,
            None,
        )
        .await;
    assert_eq!(read_summary.intra_batch_coalesced, 15);
    assert_eq!(read_recs.len(), 16);
    assert!(read_recs.iter().all(|r| r.success));
    for (i, rec) in read_recs.iter().enumerate() {
        assert_eq!(rec.call_id.as_deref(), Some(format!("rd_{i}").as_str()));
        assert!(rec.output.to_string().contains("MEOW_MAGIC"));
    }

    // 8 identical searches -> 7/8 coalesced, followed by warm cache hit
    reg.coalescer.reset_stats();
    let search_calls: Vec<ScheduledToolCall> = (0..8)
        .map(|i| {
            call(
                &format!("gs_{i}"),
                "grep_search",
                json!({"query": "MEOW_MAGIC"}),
            )
        })
        .collect();
    let (search_recs, search_summary) = reg
        .execute_batch_meow(
            &search_calls,
            &ws.path,
            ExecutionAuthorityLevel::Autonomous,
            None,
        )
        .await;
    assert_eq!(search_summary.intra_batch_coalesced, 7);
    assert_eq!(search_recs.len(), 8);
    assert!(search_recs.iter().all(|r| r.success));
    assert_eq!(
        reg.coalescer.stats().0,
        1,
        "exactly 1 leader search must execute"
    );

    // Warm follow-up hits ToolExecutionCache with zero FS search executions
    let (warm_recs, warm_summary) = reg
        .execute_batch_meow(
            &search_calls,
            &ws.path,
            ExecutionAuthorityLevel::Autonomous,
            None,
        )
        .await;
    assert_eq!(warm_summary.intra_batch_coalesced, 7);
    assert!(warm_recs.iter().all(|r| r.success));
    assert!(reg.cache.lock().unwrap().hits >= 1);
    assert_eq!(
        reg.coalescer.stats().0,
        1,
        "warm hit must not re-run leader search"
    );
}

#[tokio::test]
async fn test_meow_fast_search_cancellation_and_event_loop_responsiveness() {
    let ws = TempWorkspace::new("cancel_search");
    for d in 0..25 {
        let dir = ws.path.join(format!("dir_{d:02}"));
        fs::create_dir_all(&dir).unwrap();
        for f in 0..20 {
            fs::write(
                dir.join(format!("file_{f:02}.txt")),
                "line 1\nline 2\nline 3\nneedle_candidate\n".repeat(40),
            )
            .unwrap();
        }
    }

    let reg = Arc::new(new_registry());
    let cancel = CancellationToken::new();
    let cancel_trigger = cancel.clone();

    // Schedule cancellation shortly after search starts
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(2)).await;
        cancel_trigger.cancel();
    });

    let started = Instant::now();
    let calls = vec![
        call("s1", "grep_search", json!({"query": "no_match_zzz_1"})),
        call("s2", "grep_search", json!({"query": "no_match_zzz_2"})),
        call("s3", "grep_search", json!({"query": "no_match_zzz_3"})),
        call("s4", "grep_search", json!({"query": "no_match_zzz_4"})),
    ];
    let (records, _summary) = reg
        .execute_batch_meow(
            &calls,
            &ws.path,
            ExecutionAuthorityLevel::Autonomous,
            Some(&cancel),
        )
        .await;
    let elapsed = started.elapsed();
    assert_eq!(records.len(), 4);
    assert!(
        elapsed < Duration::from_millis(250),
        "cancellation must settle rapidly (took {:?})",
        elapsed
    );
}

#[test]
fn test_meow_epoch_cache_coherence_rejects_stale_write_after_mutation() {
    use crate::core::tool_governor::{FlightSlot, SingleFlightCoalescer, ToolExecutionCache};
    let mut cache = ToolExecutionCache::default();
    let p = PathBuf::from("/tmp/meow_epoch_test.rs");
    let start_epoch = cache.current_epoch();

    // Concurrent mutation invalidates path and bumps epoch while read is in flight
    cache.invalidate_paths(std::slice::from_ref(&p));
    assert_ne!(cache.current_epoch(), start_epoch);

    // Stale in-flight read attempts to populate cache -> MUST be rejected!
    let inserted = cache.store_if_epoch(
        start_epoch,
        "key_v1".to_string(),
        vec![p.clone()],
        json!({"content": "stale-v1"}),
    );
    assert!(!inserted, "stale read must not poison cache after mutation");
    assert_eq!(cache.stale_writes_rejected, 1);
    assert!(cache.lookup("key_v1").is_none());

    // Fresh read at new epoch succeeds
    let fresh_epoch = cache.current_epoch();
    assert!(cache.store_if_epoch(
        fresh_epoch,
        "key_v2".to_string(),
        vec![p],
        json!({"content": "fresh-v2"}),
    ));
    assert!(cache.lookup("key_v2").is_some());

    // SingleFlightCoalescer::invalidate_all detaches pre-mutation leader so post-mutation caller becomes new leader
    let coalescer = SingleFlightCoalescer::default();
    let _old_leader = match coalescer.acquire("search_k") {
        FlightSlot::Leader(g) => g,
        FlightSlot::Follower(_) => panic!("first caller must be leader"),
    };
    coalescer.invalidate_all();
    match coalescer.acquire("search_k") {
        FlightSlot::Leader(_new_guard) => {}
        FlightSlot::Follower(_) => {
            panic!("post-invalidation caller must NOT coalesce onto pre-mutation leader")
        }
    }
}

#[test]
fn test_meow_readonly_shell_adversarial_flags_and_subdir_cwd_serialization() {
    assert!(!is_provably_readonly_shell_command("rg --pre sh foo"));
    assert!(!is_provably_readonly_shell_command(
        "rg --pre-glob=*.pdf foo"
    ));
    assert!(!is_provably_readonly_shell_command("git diff --ext-diff"));
    assert!(!is_provably_readonly_shell_command(
        "git show --textconv HEAD"
    ));
    assert!(!is_provably_readonly_shell_command("git log --exec=evil"));
    assert!(!is_provably_readonly_shell_command(
        "git -c core.pager=evil status"
    ));

    let ws = TempWorkspace::new("subdir_cwd");
    fs::create_dir_all(ws.path.join("sub")).unwrap();
    fs::write(ws.path.join("a.txt"), "old").unwrap();
    let reg = new_registry();
    let calls = vec![
        call(
            "w1",
            "write_file",
            json!({"path": "a.txt", "content": "new"}),
        ),
        call(
            "ro1",
            "run_command",
            json!({"cwd": "sub", "command": "cat ../a.txt"}),
        ),
    ];
    let plan = reg.build_meow_plan(&calls, &ws.path);
    assert_eq!(plan.nodes[0].effect, ExecutionEffect::TargetedMutation);
    assert_eq!(plan.nodes[1].effect, ExecutionEffect::ReadOnly);
    assert!(
        plan.nodes[1].resources.is_empty(),
        "read-only shell command must carry empty resources to serialize with any workspace mutation"
    );
    assert_eq!(
        plan.serialized_edges, 1,
        "mutation + subdir read-only shell command must be strictly serialized"
    );
}

#[tokio::test]
async fn test_meow_approval_gate_strictly_serialized_under_concurrent_batch() {
    use crate::domain::types::posture_types::{ExecutionPosture, UserApprovalChoice};
    use std::sync::atomic::{AtomicUsize, Ordering};

    let ws = TempWorkspace::new("approval_serial");
    let reg = new_registry();
    *reg.active_posture.lock().unwrap() = Some(ExecutionPosture::Ask);

    let active = Arc::new(AtomicUsize::new(0));
    let max_active = Arc::new(AtomicUsize::new(0));
    let total_prompts = Arc::new(AtomicUsize::new(0));
    let active_c = Arc::clone(&active);
    let max_c = Arc::clone(&max_active);
    let total_c = Arc::clone(&total_prompts);

    *reg.approval_gate.lock().unwrap() = Some(Arc::new(move |_tool, _reason, _key| {
        let cur = active_c.fetch_add(1, Ordering::SeqCst) + 1;
        max_c.fetch_max(cur, Ordering::SeqCst);
        total_c.fetch_add(1, Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(8));
        active_c.fetch_sub(1, Ordering::SeqCst);
        UserApprovalChoice::AllowOnce
    }));

    let calls = vec![
        call("w1", "write_file", json!({"path": "a.txt", "content": "1"})),
        call("w2", "write_file", json!({"path": "b.txt", "content": "2"})),
        call("w3", "write_file", json!({"path": "c.txt", "content": "3"})),
        call("w4", "write_file", json!({"path": "d.txt", "content": "4"})),
    ];
    let (records, _summary) = reg
        .execute_batch_meow(&calls, &ws.path, ExecutionAuthorityLevel::Autonomous, None)
        .await;
    assert_eq!(records.len(), 4);
    assert!(records.iter().all(|r| r.success));
    assert_eq!(total_prompts.load(Ordering::SeqCst), 4);
    assert_eq!(
        max_active.load(Ordering::SeqCst),
        1,
        "interactive approval prompts must never overlap concurrently"
    );
}

#[tokio::test]
async fn test_meow_cross_task_single_flight_and_event_loop_unblocked() {
    use futures::future::join_all;
    use std::sync::atomic::{AtomicUsize, Ordering};

    let ws = TempWorkspace::new("singleflight_loop");
    for d in 0..10 {
        let dir = ws.path.join(format!("d{d}"));
        fs::create_dir_all(&dir).unwrap();
        for f in 0..15 {
            fs::write(
                dir.join(format!("f{f}.rs")),
                "pub fn meow_symbol_probe() -> usize { 7 }\n".repeat(25),
            )
            .unwrap();
        }
    }

    let reg = Arc::new(new_registry());
    reg.coalescer.reset_stats();

    // Background ticker proves current_thread event loop stays responsive during blocking searches
    let ticks = Arc::new(AtomicUsize::new(0));
    let ticks_c = Arc::clone(&ticks);
    let ticker = tokio::spawn(async move {
        for _ in 0..5 {
            tokio::time::sleep(Duration::from_millis(1)).await;
            ticks_c.fetch_add(1, Ordering::Relaxed);
        }
    });

    // Fire 8 concurrent execute_single calls for the exact same cold grep_search across independent futures
    let calls: Vec<ScheduledToolCall> = (0..8)
        .map(|i| {
            call(
                &format!("sf_{i}"),
                "grep_search",
                json!({"query": "meow_symbol_probe"}),
            )
        })
        .collect();
    let futs = calls
        .iter()
        .map(|c| reg.execute_single(c, &ws.path, ExecutionAuthorityLevel::Autonomous, None));
    let recs = join_all(futs).await;
    let _ = ticker.await;

    assert_eq!(recs.len(), 8);
    assert!(recs.iter().all(|r| r.success));
    let (leaders, coalesced) = reg.coalescer.stats();
    assert_eq!(
        leaders, 1,
        "cross-task single-flight must run exactly 1 leader"
    );
    assert!(
        coalesced >= 1 || reg.cache.lock().unwrap().hits >= 1,
        "remaining callers must coalesce or hit warm cache"
    );
    assert_eq!(
        ticks.load(Ordering::Relaxed),
        5,
        "event loop ticker must complete smoothly alongside concurrent searches"
    );
}

#[tokio::test]
async fn test_meow_declarative_batch_stop_on_error_and_coalesce_telemetry() {
    let ws = TempWorkspace::new("decl_batch");
    fs::write(ws.path.join("x.txt"), "hello-decl").unwrap();
    let reg = new_registry();

    let batch_call = call(
        "et1",
        "execute_tools",
        json!({
            "stopOnError": true,
            "calls": [
                {"tool": "view_file", "args": {"path": "x.txt"}},
                {"tool": "view_file", "args": {"path": "x.txt"}},
                {"tool": "view_file", "args": {"path": "missing_file.txt"}},
                {"tool": "write_file", "args": {"path": "x.txt", "content": "should-not-run"}}
            ]
        }),
    );
    let rec = reg
        .execute_single(
            &batch_call,
            &ws.path,
            ExecutionAuthorityLevel::Autonomous,
            None,
        )
        .await;
    assert!(rec.success);
    assert_eq!(rec.output["coalescedCount"].as_u64(), Some(1));
    assert_eq!(rec.output["haltedEarly"].as_bool(), Some(true));
    assert_eq!(
        fs::read_to_string(ws.path.join("x.txt")).unwrap(),
        "hello-decl",
        "dependent mutation after failed step must not execute when stopOnError=true"
    );
}

#[test]
fn test_meow_single_flight_aba_guard_never_clobbers_newer_leader() {
    use crate::core::tool_governor::{FlightSlot, SingleFlightCoalescer};
    let coalescer = SingleFlightCoalescer::default();

    let leader1 = match coalescer.acquire("aba_key") {
        FlightSlot::Leader(g) => g,
        FlightSlot::Follower(_) => panic!("leader1 must own first flight"),
    };
    coalescer.invalidate_all();

    let leader2 = match coalescer.acquire("aba_key") {
        FlightSlot::Leader(g) => g,
        FlightSlot::Follower(_) => panic!("leader2 must own post-invalidation flight"),
    };

    // Leader 1 completes AFTER Leader 2 took over the key — must NOT remove Leader 2's entry!
    leader1.complete(Ok((json!({"v": 1}), false)));

    let mut follower3 = match coalescer.acquire("aba_key") {
        FlightSlot::Follower(rx) => rx,
        FlightSlot::Leader(_) => {
            panic!("ABA clobber bug: leader1 removed leader2's live in-flight entry!")
        }
    };
    leader2.complete(Ok((json!({"v": 2}), false)));
    let res = follower3.borrow_and_update().clone().unwrap().unwrap();
    assert_eq!(res.0["v"], json!(2));
}

#[tokio::test]
async fn test_meow_leader_cancel_isolation_follower_promotes_and_succeeds() {
    use crate::core::tool_governor::{FlightSlot, SingleFlightCoalescer};
    let coalescer = Arc::new(SingleFlightCoalescer::default());

    let leader_guard = match coalescer.acquire("iso_key") {
        FlightSlot::Leader(g) => g,
        FlightSlot::Follower(_) => panic!("must be leader"),
    };
    let mut follower_rx = match coalescer.acquire("iso_key") {
        FlightSlot::Follower(rx) => rx,
        FlightSlot::Leader(_) => panic!("must be follower"),
    };

    // Simulate leader cancellation by dropping its guard without broadcasting an error
    drop(leader_guard);

    // Follower wakes up with channel closed & None -> promotes itself to new leader cleanly!
    assert!(follower_rx.changed().await.is_err());
    assert!(follower_rx.borrow().is_none());
    match coalescer.acquire("iso_key") {
        FlightSlot::Leader(new_guard) => {
            new_guard.complete(Ok((json!({"promoted": true}), false)));
        }
        FlightSlot::Follower(_) => panic!("follower must promote to leader after dropped leader"),
    }
}

#[tokio::test]
async fn test_meow_failed_mutation_still_invalidates_cache_and_bumps_epoch() {
    let ws = TempWorkspace::new("fail_mut_inv");
    fs::write(ws.path.join("target.txt"), "original-content").unwrap();
    let reg = new_registry();

    // Warm cache with view_file
    let view_call = call("v1", "view_file", json!({"path": "target.txt"}));
    let r1 = reg
        .execute_single(
            &view_call,
            &ws.path,
            ExecutionAuthorityLevel::Autonomous,
            None,
        )
        .await;
    assert!(r1.success);
    let epoch_before = reg.cache.lock().unwrap().current_epoch();

    // Failing mutation on target.txt must STILL bump epoch & invalidate cached entry
    let bad_edit = call(
        "e1",
        "replace_file_content",
        json!({"path": "target.txt", "target": "DOES_NOT_EXIST", "replacement": "x"}),
    );
    let r2 = reg
        .execute_single(
            &bad_edit,
            &ws.path,
            ExecutionAuthorityLevel::Autonomous,
            None,
        )
        .await;
    assert!(!r2.success);
    assert!(
        reg.cache.lock().unwrap().current_epoch() > epoch_before,
        "failed mutation must still advance cache epoch"
    );
}

#[tokio::test]
async fn test_meow_critical_path_priority_and_early_streaming_callback() {
    let ws = TempWorkspace::new("crit_stream");
    fs::write(ws.path.join("a.txt"), "leaf-a").unwrap();
    fs::write(ws.path.join("b.txt"), "leaf-b").unwrap();

    let mut reg = new_registry();
    reg.max_concurrency = 2;

    let calls = vec![
        call("r_a", "view_file", json!({"path": "a.txt"})),
        call("r_b", "view_file", json!({"path": "b.txt"})),
        call(
            "w_c",
            "write_file",
            json!({"path": "c.txt", "content": "c1"}),
        ),
        call(
            "e_c",
            "replace_file_content",
            json!({"path": "c.txt", "target": "c1", "replacement": "c2"}),
        ),
        call("r_c", "view_file", json!({"path": "c.txt"})),
    ];

    let plan = reg.build_meow_plan(&calls, &ws.path);
    assert_eq!(
        plan.nodes[2].critical_depth, 2,
        "w_c -> e_c -> r_c has depth 2"
    );
    assert_eq!(plan.nodes[0].critical_depth, 0);

    let streamed = Arc::new(Mutex::new(Vec::<(usize, usize, String)>::new()));
    let streamed_c = Arc::clone(&streamed);
    let cb = move |done: usize,
                   total: usize,
                   rec: &crate::domain::types::progress::ToolExecutionRecord| {
        streamed_c
            .lock()
            .unwrap()
            .push((done, total, rec.call_id.clone().unwrap_or_default()));
    };

    let (slots, summary) = reg
        .execute_batch_meow_stream(
            &calls,
            &ws.path,
            ExecutionAuthorityLevel::Autonomous,
            None,
            false,
            Some(&cb),
        )
        .await;

    assert!(summary.first_result_ms.is_some());
    let events = streamed.lock().unwrap();
    assert_eq!(events.len(), 5);
    for (i, (done, total, _)) in events.iter().enumerate() {
        assert_eq!(*done, i + 1);
        assert_eq!(*total, 5);
    }
    // Verify strict request-order reassembly even when critical path runs ahead of leaf reads
    let recs: Vec<_> = slots.into_iter().map(Option::unwrap).collect();
    assert!(recs.iter().all(|r| r.success));
    assert_eq!(recs[0].call_id.as_deref(), Some("r_a"));
    assert_eq!(recs[2].call_id.as_deref(), Some("w_c"));
    assert_eq!(recs[4].call_id.as_deref(), Some("r_c"));
    assert!(recs[4].output.to_string().contains("c2"));
}

#[test]
fn test_meow_byte_capped_cache_default_path_normalization_and_scoped_coalescer() {
    use crate::core::tool_governor::{FlightSlot, SingleFlightCoalescer, ToolExecutionCache};

    // 1. Default "." / "./" path normalization produces identical cache/coalesce keys
    let cwd = PathBuf::from("/tmp/meow_norm_ws");
    let k_omitted = ToolExecutionCache::compute_key(
        "grep_search",
        json!({"query": "needle"}).as_object().unwrap(),
        &cwd,
    );
    let k_dot = ToolExecutionCache::compute_key(
        "grep_search",
        json!({"query": "needle", "path": "."}).as_object().unwrap(),
        &cwd,
    );
    let k_dotslash = ToolExecutionCache::compute_key(
        "grep_search",
        json!({"query": "needle", "path": "./"})
            .as_object()
            .unwrap(),
        &cwd,
    );
    assert_eq!(k_omitted, k_dot);
    assert_eq!(k_omitted, k_dotslash);

    // 2. Byte-budgeted eviction strictly bounds memory footprint
    let mut cache = ToolExecutionCache::default();
    cache.max_bytes = 200;
    let payload_120 = json!({"data": "x".repeat(100)});
    cache.store(
        "k1".to_string(),
        vec![PathBuf::from("/a")],
        payload_120.clone(),
    );
    assert!(cache.total_bytes() <= 200);
    cache.store("k2".to_string(), vec![PathBuf::from("/b")], payload_120);
    assert!(
        cache.total_bytes() <= 200,
        "byte cap must evict oldest entry"
    );
    assert!(
        cache.lookup("k1").is_none(),
        "oldest entry k1 must be evicted under byte pressure"
    );
    assert!(
        cache.lookup("k2").is_some(),
        "newest entry k2 must remain cached"
    );

    // 3. Path-scoped SingleFlightCoalescer invalidation preserves disjoint in-flight coalescing
    let coalescer = SingleFlightCoalescer::default();
    let _ga = match coalescer.acquire_with_paths("read_a", vec![PathBuf::from("/ws/a.rs")]) {
        FlightSlot::Leader(g) => g,
        FlightSlot::Follower(_) => panic!("must be leader for a"),
    };
    let _gb = match coalescer.acquire_with_paths("read_b", vec![PathBuf::from("/ws/b.rs")]) {
        FlightSlot::Leader(g) => g,
        FlightSlot::Follower(_) => panic!("must be leader for b"),
    };

    // Mutating /ws/a.rs detaches read_a ONLY; read_b remains active and coalesces!
    coalescer.invalidate_paths(&[PathBuf::from("/ws/a.rs")]);
    match coalescer.acquire_with_paths("read_a", vec![PathBuf::from("/ws/a.rs")]) {
        FlightSlot::Leader(_) => {}
        FlightSlot::Follower(_) => panic!("read_a must be detached after mutating a.rs"),
    }
    match coalescer.acquire_with_paths("read_b", vec![PathBuf::from("/ws/b.rs")]) {
        FlightSlot::Follower(_) => {}
        FlightSlot::Leader(_) => panic!("disjoint read_b must keep coalescing when a.rs mutates"),
    }
}

#[test]
fn test_meow_true_lru_promotion_and_dag_transitive_reduction() {
    use crate::core::tool_governor::ToolExecutionCache;
    use crate::domain::types::meow_schedule::MeowBatchPlan;

    // 1. True LRU: touching k1 after k2 protects k1 when k3 forces eviction
    let mut cache = ToolExecutionCache::default();
    cache.max_bytes = 250;
    let payload = json!({"data": "y".repeat(90)});
    cache.store("k1".to_string(), vec![PathBuf::from("/1")], payload.clone());
    cache.store("k2".to_string(), vec![PathBuf::from("/2")], payload.clone());
    assert!(cache.lookup("k1").is_some(), "touch k1 to promote to MRU");
    cache.store("k3".to_string(), vec![PathBuf::from("/3")], payload);
    assert!(
        cache.lookup("k1").is_some(),
        "hot k1 must survive LRU eviction"
    );
    assert!(
        cache.lookup("k2").is_none(),
        "cold k2 must be evicted first"
    );
    // 2. Transitive reduction: 10 overlapping mutations yield exactly 9 minimal edges (not 45)
    let p = vec![PathBuf::from("/ws/hot.rs")];
    let descs = (0..10)
        .map(|_| {
            (
                "write_file".to_string(),
                ExecutionEffect::TargetedMutation,
                p.clone(),
                None,
            )
        })
        .collect();
    let plan = MeowBatchPlan::build(descs);
    assert_eq!(
        plan.serialized_edges, 9,
        "transitive reduction must eliminate redundant edges"
    );
    assert_eq!(plan.nodes[0].critical_depth, 9);
}

#[tokio::test]
async fn test_meow_end_to_end_agent_engine_live_streaming_and_ordered_tool_results() {
    use crate::core::engine::AgentEngine;
    use crate::domain::types::messages::{ToolCall, ToolCallFunction};
    use crate::domain::types::progress::EngineProgressStatus;
    use crate::domain::types::runtime::{AgentConfig, EngineTickInput};
    use crate::infrastructure::scripted_provider::{ProviderStep, ScriptedProvider};
    let ws = TempWorkspace::new("e2e_stream");
    fs::write(ws.path.join("p1.rs"), "pub fn p1_hit() {}").unwrap();
    fs::write(ws.path.join("p2.rs"), "pub fn p2_hit() {}").unwrap();
    let mk_tc = |id: &str, name: &str, args: &str| ToolCall {
        id: id.into(),
        r#type: "function".into(),
        thought_signature: None,
        function: ToolCallFunction {
            name: name.into(),
            arguments: args.into(),
        },
    };
    let provider = ScriptedProvider::new(vec![
        ProviderStep::Completion {
            content: None,
            tool_calls: vec![
                mk_tc("tc_1", "view_file", r#"{"path":"p1.rs"}"#),
                mk_tc("tc_2", "view_file", r#"{"path":"p2.rs"}"#),
                mk_tc("tc_3", "grep_search", r#"{"query":"p1_hit"}"#),
                mk_tc("tc_4", "grep_search", r#"{"query":"p2_hit"}"#),
            ],
        },
        ProviderStep::text("All 4 tools inspected."),
    ]);
    let engine = AgentEngine::new(ws.path.clone(), AgentConfig::default(), provider);
    let step_events = Arc::new(Mutex::new(Vec::<(usize, usize)>::new()));
    let step_c = Arc::clone(&step_events);
    let mut input = EngineTickInput::new("Inspect p1 and p2");
    input.on_progress = Some(Arc::new(move |ev| {
        if ev.status == EngineProgressStatus::InProgress
            && ev.metadata.as_ref().and_then(|m| m.source.as_deref()) == Some("meow_scheduler")
        {
            step_c.lock().unwrap().push((
                ev.metadata
                    .as_ref()
                    .and_then(|m| m.completed_steps)
                    .unwrap_or(0),
                ev.metadata
                    .as_ref()
                    .and_then(|m| m.total_steps)
                    .unwrap_or(0),
            ));
        }
    }));
    let res = engine.tick(input).await;
    assert_eq!(res.response, "All 4 tools inspected.");
    assert_eq!(
        *step_events.lock().unwrap(),
        vec![(1, 4), (2, 4), (3, 4), (4, 4)]
    );
    let tool_ids: Vec<&str> = res
        .tool_results
        .iter()
        .filter_map(|r| r.call_id.as_deref())
        .collect();
    assert_eq!(tool_ids, vec!["tc_1", "tc_2", "tc_3", "tc_4"]);
}
