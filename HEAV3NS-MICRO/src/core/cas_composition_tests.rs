// [LAYER: CORE]
use crate::core::engine::AgentEngine;
use crate::domain::interfaces::IWorkspaceSnapshotCas;
use crate::domain::types::runtime::AgentConfig;
use crate::domain::types::tick_result::{FileChangeReceipt, TurnReceipt};
use crate::domain::ProviderTokenUsage;
use crate::infrastructure::scripted_provider::ScriptedProvider;
use crate::infrastructure::workspace_cas::WorkspaceSnapshotCas;
use crate::infrastructure::workspace_cas_storage::{
    acquire_cas_lock, committed_cas_bytes_locked, load_manifests_with_paths, MAX_STORED_SNAPSHOTS,
};
use crate::infrastructure::workspace_cas_tx::{cas_telemetry, fault_injection::arm_fault};
use crate::infrastructure::workspace_fs_confined::ConfinedWorkspaceDir;
use crate::infrastructure::workspace_restore_tx::{
    has_pending_restore_tx_journal, persist_restore_tx_journal, DestinationInventoryEntry,
    RestoreTxJournal, RestoreTxState, RESTORE_TX_JOURNAL_NAME, RESTORE_TX_JOURNAL_VERSION,
};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn fresh_c011_ws(tag: &str) -> (PathBuf, PathBuf, PathBuf) {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let id = SEQ.fetch_add(1, Ordering::Relaxed);
    let base = std::env::temp_dir().join(format!("heav3ns-c011-{tag}-{}-{id}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let ws = base.join("ws");
    fs::create_dir_all(&ws).unwrap();
    let probe = WorkspaceSnapshotCas::open(&ws);
    let cas_root = probe.cas_root().to_path_buf();
    let _ = fs::remove_dir_all(&cas_root);
    (base, ws, cas_root)
}

fn sha256_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn uncompressible_bytes(len: usize, seed: u64) -> Vec<u8> {
    let mut s = seed ^ 0x9e37_79b9_7f4a_7c15;
    (0..len)
        .map(|_| {
            s = s
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (s >> 33) as u8
        })
        .collect()
}

fn wait_for_file(path: &Path, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if path.exists() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    false
}

fn assert_all_manifests_blobs_intact(cas_root: &Path) {
    let manifests = load_manifests_with_paths(cas_root);
    for (_, m) in &manifests {
        for (rel, entry) in &m.files {
            let bp = cas_root.join("blobs").join(&entry.sha256);
            assert!(
                bp.is_file(),
                "Dangling blob '{}' referenced by manifest '{}' ({rel})",
                entry.sha256,
                m.id
            );
        }
    }
}

#[test]
fn test_c011_d1_stale_cache_and_diff_fail_closed() {
    let (base, ws, cas_root) = fresh_c011_ws("d1-stale-diff");
    fs::write(ws.join("a.txt"), vec![b'A'; 12_000]).unwrap();
    let mut handle_a = WorkspaceSnapshotCas::open(&ws);
    let s0 = handle_a.capture_snapshot("s0", 0).unwrap();

    fs::write(ws.join("a.txt"), vec![b'B'; 12_000]).unwrap();
    let s1 = handle_a.capture_snapshot("s1", 1).unwrap();

    // Handle B opens with tight budget so capturing S2 MUST evict S1 and GC S1's blob!
    fs::write(
        ws.join("a.txt"),
        (0..12_000u32)
            .map(|i| ((i * 73 + 19) % 251) as u8)
            .collect::<Vec<u8>>(),
    )
    .unwrap();
    let tight_budget = {
        let lock = acquire_cas_lock(&cas_root).unwrap();
        let cur = committed_cas_bytes_locked(&cas_root, &lock);
        cur + 13_500 // fits S0 + S2, forces eviction of S1
    };
    let mut handle_b = WorkspaceSnapshotCas::open(&ws).with_max_cas_bytes(tight_budget);
    // Capture S2 via distinct uncompressible payloads until S1 is evicted
    let mut evicted_s1 = false;
    for turn in 2..=6 {
        let noise: Vec<u8> = (0..12_000usize)
            .map(|i| ((i.wrapping_mul(131) ^ (turn * 997)) & 0xff) as u8)
            .collect();
        fs::write(ws.join("a.txt"), &noise).unwrap();
        if handle_b
            .capture_snapshot(&format!("s{turn}"), turn as u64)
            .is_ok()
        {
            let live = load_manifests_with_paths(&cas_root);
            if !live.iter().any(|(_, m)| m.id == s1) {
                evicted_s1 = true;
                break;
            }
        }
    }
    assert!(evicted_s1, "Handle B must evict S1 under tight budget");

    // INT-01: Handle A still holds S1 in its stale RAM cache, yet MUST consult disk and reject S1!
    let err_diff = handle_a
        .diff_between(&s1, None)
        .expect_err("stale Handle A must reject evicted S1 in diff_between");
    assert!(
        err_diff.contains("not found"),
        "expected not found, got: {err_diff}"
    );
    let err_restore = handle_a
        .restore_full_snapshot(&s1)
        .expect_err("stale Handle A must reject evicted S1 in restore");
    assert!(
        err_restore.contains("not found"),
        "expected not found, got: {err_restore}"
    );

    // INT-02: Corrupt a LIVE snapshot's blob on disk -> diff_between MUST fail closed (never empty string)!
    let s0_manifest = load_manifests_with_paths(&cas_root)
        .into_iter()
        .find(|(_, m)| m.id == s0)
        .unwrap()
        .1;
    let s0_blob = cas_root
        .join("blobs")
        .join(&s0_manifest.files["a.txt"].sha256);
    fs::write(&s0_blob, b"CORRUPTED-BLOB-PAYLOAD").unwrap();
    let corrupt_err = handle_a
        .diff_between(&s0, None)
        .expect_err("diff_between must fail closed on corrupt blob");
    assert!(
        !corrupt_err.is_empty(),
        "expected non-empty error on corrupt blob"
    );

    let _ = fs::remove_dir_all(&base);
    let _ = fs::remove_dir_all(&cas_root);
}

#[test]
fn test_c011_d2_target_snapshot_pinned_against_self_eviction() {
    // Case A: Budget eviction during restore_full_snapshot(S1) where S1 is at manifests[1]
    let (base, ws, cas_root) = fresh_c011_ws("d2-pin-budget");
    fs::write(ws.join("keep.txt"), b"baseline-keep-0").unwrap();
    fs::write(ws.join("chg.txt"), b"baseline-chg-0").unwrap();
    let mut cas = WorkspaceSnapshotCas::open(&ws);
    let _s0 = cas.capture_snapshot("s0", 0).unwrap();

    // S1 has unique keep_s1 + unique chg_s1
    let keep_s1: Vec<u8> = (0..10_000usize)
        .map(|i| ((i * 29 + 3) % 251) as u8)
        .collect();
    let chg_s1: Vec<u8> = (0..10_000usize)
        .map(|i| ((i * 41 + 7) % 251) as u8)
        .collect();
    fs::write(ws.join("keep.txt"), &keep_s1).unwrap();
    fs::write(ws.join("chg.txt"), &chg_s1).unwrap();
    let s1 = cas.capture_snapshot("s1", 1).unwrap();

    // S2 keeps keep.txt IDENTICAL to S1 (so keep.txt is NOT in to_restore!) and changes chg.txt
    let chg_s2: Vec<u8> = (0..10_000usize)
        .map(|i| ((i * 59 + 11) % 251) as u8)
        .collect();
    fs::write(ws.join("chg.txt"), &chg_s2).unwrap();
    let s2 = cas.capture_snapshot("s2", 2).unwrap();

    // Set tight budget that fits S0 + S1 + pre-restore(S2), forcing eviction if any non-pinned snap exists
    let cur_bytes = {
        let lock = acquire_cas_lock(&cas_root).unwrap();
        committed_cas_bytes_locked(&cas_root, &lock)
    };
    let mut tight = WorkspaceSnapshotCas::open(&ws).with_max_cas_bytes(cur_bytes + 800);
    // Abort restore mid-way via fault -> S1 MUST STILL EXIST on disk with ALL its blobs (keep.txt + chg.txt)!
    {
        let _f = arm_fault("restore_rename", 1);
        assert!(tight.restore_full_snapshot(&s1).is_err());
    }
    let live_after_abort = load_manifests_with_paths(&cas_root);
    assert!(
        live_after_abort.iter().any(|(_, m)| m.id == s1),
        "Target S1 must NEVER be evicted by its own failed restore!"
    );
    assert_all_manifests_blobs_intact(&cas_root);

    // Now restore S1 cleanly -> succeeds AND S1 remains intact!
    tight.restore_full_snapshot(&s1).unwrap();
    assert_eq!(fs::read(ws.join("keep.txt")).unwrap(), keep_s1);
    assert_eq!(fs::read(ws.join("chg.txt")).unwrap(), chg_s1);
    assert!(load_manifests_with_paths(&cas_root)
        .iter()
        .any(|(_, m)| m.id == s1));

    // Case C: undo_turn_changes(s1, s2_again, true) under tight budget pins BOTH s1 and s2_again!
    fs::write(ws.join("chg.txt"), &chg_s2).unwrap();
    let s2_again = cas.capture_snapshot("s2-again", 3).unwrap();
    let undo_cur = {
        let lock = acquire_cas_lock(&cas_root).unwrap();
        committed_cas_bytes_locked(&cas_root, &lock)
    };
    let mut tight_undo = WorkspaceSnapshotCas::open(&ws).with_max_cas_bytes(undo_cur + 800);
    let _ = s2;
    tight_undo.undo_turn_changes(&s1, &s2_again, true).unwrap();
    let after_undo = load_manifests_with_paths(&cas_root);
    assert!(
        after_undo.iter().any(|(_, m)| m.id == s1),
        "pre_turn snapshot must remain pinned during undo"
    );
    assert!(
        after_undo.iter().any(|(_, m)| m.id == s2_again),
        "post_turn snapshot must remain pinned during undo"
    );
    assert_all_manifests_blobs_intact(&cas_root);

    let _ = fs::remove_dir_all(&base);
    let _ = fs::remove_dir_all(&cas_root);

    // Case B: MAX_STORED_SNAPSHOTS (40) cap eviction when restoring manifests[1] (S1)!
    let (base2, ws2, cas_root2) = fresh_c011_ws("d2-pin-cap40");
    let mut cas2 = WorkspaceSnapshotCas::open(&ws2);
    let mut ids = Vec::new();
    for i in 0..MAX_STORED_SNAPSHOTS {
        fs::write(ws2.join("f.txt"), format!("generation-{i}")).unwrap();
        ids.push(
            cas2.capture_snapshot(&format!("snap-{i}"), i as u64)
                .unwrap(),
        );
    }
    assert_eq!(
        load_manifests_with_paths(&cas_root2).len(),
        MAX_STORED_SNAPSHOTS
    );
    let target_s1 = &ids[1]; // sits at manifests[1]!
    cas2.restore_full_snapshot(target_s1).unwrap();
    assert_eq!(
        fs::read_to_string(ws2.join("f.txt")).unwrap(),
        "generation-1"
    );
    let live2 = load_manifests_with_paths(&cas_root2);
    assert!(live2.iter().any(|(_, m)| m.id == *target_s1), "S1 at manifests[1] must NOT be evicted by MAX_STORED_SNAPSHOTS cap during its own restore!");
    assert_all_manifests_blobs_intact(&cas_root2);

    let _ = fs::remove_dir_all(&base2);
    let _ = fs::remove_dir_all(&cas_root2);
}

#[test]
fn test_c011_d3_manifest_authority_boundary() {
    let (base, ws, cas_root) = fresh_c011_ws("d3-manifest-auth");
    fs::write(ws.join("good.txt"), b"legit").unwrap();
    let mut cas = WorkspaceSnapshotCas::open(&ws);
    let s0 = cas.capture_snapshot("s0", 0).unwrap();

    let manifests_dir = cas_root.join("manifests");
    let bad_manifests = [
        (
            "9999999999991_bad1.json",
            r#"{"id":"bad1","label":"x","turn_number":1,"timestamp_ms":9999999999991,"files":{"good.txt":{"sha256":"../../etc/passwd","size":10}}}"#,
        ),
        (
            "9999999999992_bad2.json",
            r#"{"id":"bad2","label":"x","turn_number":2,"timestamp_ms":9999999999992,"files":{"good.txt":{"sha256":"/etc/passwd","size":10}}}"#,
        ),
        (
            "9999999999993_bad3.json",
            r#"{"id":"bad3","label":"x","turn_number":3,"timestamp_ms":9999999999993,"files":{"../../escape.txt":{"sha256":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","size":10}}}"#,
        ),
        (
            "9999999999994_bad4.json",
            r#"{"id":"../evil","label":"x","turn_number":4,"timestamp_ms":9999999999994,"files":{"good.txt":{"sha256":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","size":10}}}"#,
        ),
    ];
    for (fname, body) in bad_manifests {
        fs::write(manifests_dir.join(fname), body).unwrap();
    }

    let loaded = load_manifests_with_paths(&cas_root);
    assert_eq!(
        loaded.len(),
        1,
        "Only valid manifest s0 may load; all 4 crafted manifests must be rejected"
    );
    assert_eq!(loaded[0].1.id, s0);

    for bad_id in ["bad1", "bad2", "bad3", "../evil"] {
        assert!(
            cas.restore_full_snapshot(bad_id).is_err(),
            "restore must reject crafted manifest '{bad_id}'"
        );
        assert!(
            cas.diff_between(bad_id, None).is_err(),
            "diff_between must reject crafted manifest '{bad_id}'"
        );
    }

    let _ = fs::remove_dir_all(&base);
    let _ = fs::remove_dir_all(&cas_root);
}

#[test]
fn test_c011_d4_engine_restore_undo_vfs_journal_coherence() {
    let (base, ws, cas_root) = fresh_c011_ws("d4-engine-coherence");
    fs::write(ws.join("app.rs"), "fn v0() {}\n").unwrap();
    let provider = ScriptedProvider::new(vec![]);
    let engine = AgentEngine::new(&ws, AgentConfig::default(), provider);

    // Capture baseline S0, then record two CAS turn snapshots S1/S2 + TurnReceipt R2 in engine.turn_receipts!
    let s0 = engine
        .cas
        .lock()
        .unwrap()
        .capture_snapshot("s0", 0)
        .unwrap();
    fs::write(ws.join("app.rs"), "fn v1_turn1() {}\n").unwrap();
    let s1 = engine
        .cas
        .lock()
        .unwrap()
        .capture_snapshot("s1", 1)
        .unwrap();
    fs::write(ws.join("app.rs"), "fn v2_turn2() {}\n").unwrap();
    let s2 = engine
        .cas
        .lock()
        .unwrap()
        .capture_snapshot("s2", 2)
        .unwrap();
    engine.turn_receipts.lock().unwrap().push(TurnReceipt {
        schema: "heav3ns.receipt/v1".into(),
        turn_id: "turn-2".into(),
        frame_index: 2,
        timestamp_ms: 2,
        provider: "test".into(),
        model: "m".into(),
        posture: "auto".into(),
        outcome: "completed".into(),
        duration_ms: 1,
        usage: ProviderTokenUsage::default(),
        billing_display: "0".into(),
        billing_kind: "free".into(),
        prefix_hash: "h".into(),
        prefix_status: "ok".into(),
        snapshot_before: Some(s1),
        snapshot_after: Some(s2),
        file_changes: vec![FileChangeReceipt {
            path: "app.rs".into(),
            kind: "modified".into(),
            lines_added: 1,
            lines_removed: 1,
            after_hash: "00000000".into(),
        }],
        commands: vec![],
        approvals: vec![],
        tools_run: 1,
        not_recorded: vec![],
        claim_ceiling: vec![],
        ci_gate: None,
    });

    // Mutate app.rs via TransactionJournal + stage a VFS overlay
    engine.tools().begin_turn(2);
    engine
        .tools()
        .journal
        .lock()
        .unwrap()
        .record_mutation("write_file", &ws.join("app.rs"));
    fs::write(ws.join("app.rs"), "fn v1_dirty() {}\n").unwrap();
    engine
        .vfs()
        .lock()
        .unwrap()
        .stage_write("staged.rs", "fn staged() {}\n", None);

    // INT-06 (incl. F-02): `/restore <s0>` MUST clear TransactionJournal, SessionVfs, AND turn_receipts!
    let reply = engine
        .handle_slash_command(&format!("/restore {s0}"))
        .unwrap();
    assert!(
        reply.contains("restored"),
        "unexpected /restore reply: {reply}"
    );
    assert_eq!(
        fs::read_to_string(ws.join("app.rs")).unwrap(),
        "fn v0() {}\n"
    );
    assert!(
        engine.tools().journal.lock().unwrap().history().is_empty(),
        "/restore must clear stale TransactionJournal"
    );
    assert!(
        engine.vfs().lock().unwrap().export_staged().is_empty(),
        "/restore must clear stale SessionVfs"
    );
    assert!(
        engine.turn_receipts.lock().unwrap().is_empty(),
        "/restore must clear stale turn_receipts (F-02)"
    );

    // Subsequent `/undo` AND `/undo --force` MUST NOT replay pre-restore S1/S2 or journal edits over restored S0!
    assert_eq!(
        engine.undo_last_turn(false).unwrap()["restoredCount"]
            .as_u64()
            .unwrap_or(0),
        0
    );
    assert_eq!(
        engine.undo_last_turn(true).unwrap()["restoredCount"]
            .as_u64()
            .unwrap_or(0),
        0
    );
    assert_eq!(
        fs::read_to_string(ws.join("app.rs")).unwrap(),
        "fn v0() {}\n"
    );

    // INT-07a: Pending crashed Publishing journal exists -> `/commit` MUST acquire CasLock & recover journal FIRST!
    let old_bytes = b"fn v0() {}\n";
    let old_sha = sha256_hex(old_bytes);
    let tgt_bytes = b"fn torn_uncommitted() {}\n";
    let tgt_sha = sha256_hex(tgt_bytes);
    let bak_rel = ".bak.heav3ns-cas-tmp-c11-1-1";
    let stg_rel = ".stg.heav3ns-cas-tmp-c11-1-2";
    fs::write(ws.join(bak_rel), old_bytes).unwrap();
    fs::write(ws.join("app.rs"), tgt_bytes).unwrap(); // simulated torn publish!
    let root_id = ConfinedWorkspaceDir::open(&ws).unwrap().root_id();
    let j = RestoreTxJournal {
        version: RESTORE_TX_JOURNAL_VERSION,
        tx_id: "c11-torn-commit".into(),
        workspace_root: ws.clone(),
        root_id,
        state: RestoreTxState::Publishing,
        entries: vec![DestinationInventoryEntry {
            rel_path: "app.rs".into(),
            expected_old_sha256: Some(old_sha),
            expected_old_size: Some(old_bytes.len() as u64),
            expected_old_was_dir: false,
            target_sha256: Some(tgt_sha),
            target_size: Some(tgt_bytes.len() as u64),
            staged_tmp_rel: Some(stg_rel.into()),
            backup_tmp_rel: Some(bak_rel.into()),
        }],
        created_dirs: vec![],
    };
    persist_restore_tx_journal(&cas_root, &j).unwrap();
    engine
        .vfs()
        .lock()
        .unwrap()
        .stage_write("new_vfs.rs", "fn committed() {}\n", None);
    let commit_reply = engine.handle_slash_command("/commit").unwrap();
    assert!(
        commit_reply.contains("Committed 1 staged file"),
        "unexpected /commit reply: {commit_reply}"
    );
    assert!(
        !has_pending_restore_tx_journal(&cas_root).unwrap(),
        "/commit must recover pending journal first"
    );
    assert_eq!(
        fs::read_to_string(ws.join("app.rs")).unwrap(),
        "fn v0() {}\n",
        "torn app.rs must be rolled back before commit"
    );
    assert_eq!(
        fs::read_to_string(ws.join("new_vfs.rs")).unwrap(),
        "fn committed() {}\n"
    );

    // INT-07b: Corrupt RestoreTxJournal -> `/commit` AND fallback `undo_last_turn` MUST fail closed!
    fs::write(cas_root.join(RESTORE_TX_JOURNAL_NAME), "{CORRUPT_JSON").unwrap();
    engine
        .vfs()
        .lock()
        .unwrap()
        .stage_write("blocked.rs", "should-not-write", None);
    let bad_commit = engine.handle_slash_command("/commit").unwrap();
    assert!(
        bad_commit.contains("CAS_JOURNAL_CORRUPT"),
        "corrupt journal must block /commit: {bad_commit}"
    );
    assert!(
        !ws.join("blocked.rs").exists(),
        "blocked.rs must NEVER be written under corrupt journal"
    );

    engine
        .tools()
        .journal
        .lock()
        .unwrap()
        .record_mutation("write_file", &ws.join("app.rs"));
    let bad_undo = engine
        .undo_last_turn(false)
        .expect_err("fallback undo_last_turn must fail closed on corrupt journal");
    assert!(bad_undo.contains("CAS_JOURNAL_CORRUPT"), "got: {bad_undo}");

    let _ = fs::remove_dir_all(&base);
    let _ = fs::remove_dir_all(&cas_root);
}

#[test]
fn test_c011_d5_receipt_lock_fail_closed_and_reconcile_dir_sync() {
    let (base, ws, cas_root) = fresh_c011_ws("d5-receipt-sync");
    fs::write(ws.join("a.txt"), b"hello").unwrap();
    let mut cas = WorkspaceSnapshotCas::open(&ws);
    let _s0 = cas.capture_snapshot("s0", 0).unwrap();
    let r = TurnReceipt {
        schema: "heav3ns.receipt/v1".into(),
        turn_id: "turn-1".into(),
        frame_index: 1,
        timestamp_ms: 1,
        provider: "test".into(),
        model: "m".into(),
        posture: "ask".into(),
        outcome: "completed".into(),
        duration_ms: 1,
        usage: ProviderTokenUsage::default(),
        billing_display: "0".into(),
        billing_kind: "free".into(),
        prefix_hash: "h".into(),
        prefix_status: "ok".into(),
        snapshot_before: None,
        snapshot_after: None,
        file_changes: vec![],
        commands: vec![],
        approvals: vec![],
        tools_run: 0,
        not_recorded: vec![],
        claim_ceiling: vec![],
        ci_gate: None,
    };
    cas.append_turn_receipt(&r);
    assert_eq!(cas.load_recent_receipts(10).len(), 1);

    // Plant leftover temp manifest & temp receipt -> reconcile must clean BOTH and sync dirs!
    fs::write(
        cas_root.join("manifests").join(".tmp_999_stale.json"),
        b"partial",
    )
    .unwrap();
    fs::write(cas_root.join(".receipts.jsonl.tmp.999.1.0"), b"partial").unwrap();
    let before = cas_telemetry::snapshot();
    let stats = cas.reconcile().unwrap();
    let delta = cas_telemetry::delta(before, cas_telemetry::snapshot());
    assert_eq!(stats.tmp_manifests_removed, 1);
    assert_eq!(stats.tmp_receipts_removed, 1);
    assert!(
        delta.dir_syncs >= 2,
        "reconcile must sync both manifests/ and cas_root when cleaning their temps; got {}",
        delta.dir_syncs
    );

    // Symlink attack at .cas.lock -> load_recent_receipts MUST fail closed (return empty, NOT read unlocked)!
    #[cfg(unix)]
    {
        let lock_path = cas_root.join(".cas.lock");
        let _ = fs::remove_file(&lock_path);
        std::os::unix::fs::symlink(ws.join("a.txt"), &lock_path).unwrap();
        assert!(
            cas.load_recent_receipts(10).is_empty(),
            "load_recent_receipts must fail closed when .cas.lock is a symlink!"
        );
        let _ = fs::remove_file(&lock_path);
    }

    let _ = fs::remove_dir_all(&base);
    let _ = fs::remove_dir_all(&cas_root);
}

#[test]
fn test_c011_recovery_interruption_between_stages() {
    let (base, ws, cas_root) = fresh_c011_ws("inter-stage-recovery");
    fs::write(ws.join("f1.txt"), b"old-1").unwrap();
    fs::write(ws.join("f2.txt"), b"old-2").unwrap();
    let mut cas = WorkspaceSnapshotCas::open(&ws);
    // Create 40 snapshots + manually clone 2 extra manifests to trigger R7 cap eviction + orphan blob GC
    for i in 0..MAX_STORED_SNAPSHOTS {
        fs::write(ws.join("f1.txt"), format!("v-{i}")).unwrap();
        cas.capture_snapshot(&format!("s{i}"), i as u64).unwrap();
    }
    let m_dir = cas_root.join("manifests");
    let first_m = fs::read_dir(&m_dir)
        .unwrap()
        .flatten()
        .next()
        .unwrap()
        .path();
    let raw_m = fs::read_to_string(&first_m).unwrap();
    fs::write(
        m_dir.join("9999999999998_extra1.json"),
        raw_m.replace("snap_0_", "extra1_"),
    )
    .unwrap();
    fs::write(
        m_dir.join("9999999999999_extra2.json"),
        raw_m.replace("snap_0_", "extra2_"),
    )
    .unwrap();
    // Plant uncommitted temps + orphan blob
    fs::write(cas_root.join("blobs").join(".dead.tmp.1"), b"tmp").unwrap();
    fs::write(
        cas_root
            .join("blobs")
            .join("0000000000000000000000000000000000000000000000000000000000000000"),
        b"orphan",
    )
    .unwrap();
    fs::write(m_dir.join(".tmp_partial.json"), b"partial").unwrap();
    fs::write(cas_root.join(".receipts.jsonl.tmp.1.1.1"), b"partial").unwrap();

    // Plant crashed Publishing restore journal over f1.txt + f2.txt
    let old1 = fs::read(ws.join("f1.txt")).unwrap();
    let old2 = fs::read(ws.join("f2.txt")).unwrap();
    let bak1 = ".bak.heav3ns-cas-tmp-s-1-1";
    let bak2 = ".bak.heav3ns-cas-tmp-s-1-2";
    fs::write(ws.join(bak1), &old1).unwrap();
    fs::write(ws.join(bak2), &old2).unwrap();
    fs::write(ws.join("f1.txt"), b"torn-new-1").unwrap();
    let root_id = ConfinedWorkspaceDir::open(&ws).unwrap().root_id();
    let j = RestoreTxJournal {
        version: RESTORE_TX_JOURNAL_VERSION,
        tx_id: "rtx-stage-chain".into(),
        workspace_root: ws.clone(),
        root_id,
        state: RestoreTxState::Publishing,
        entries: vec![
            DestinationInventoryEntry {
                rel_path: "f1.txt".into(),
                expected_old_sha256: Some(sha256_hex(&old1)),
                expected_old_size: Some(old1.len() as u64),
                expected_old_was_dir: false,
                target_sha256: Some(sha256_hex(b"torn-new-1")),
                target_size: Some(10),
                staged_tmp_rel: Some(".stg.heav3ns-cas-tmp-s-1-3".into()),
                backup_tmp_rel: Some(bak1.into()),
            },
            DestinationInventoryEntry {
                rel_path: "f2.txt".into(),
                expected_old_sha256: Some(sha256_hex(&old2)),
                expected_old_size: Some(old2.len() as u64),
                expected_old_was_dir: false,
                target_sha256: Some(sha256_hex(b"torn-new-2")),
                target_size: Some(10),
                staged_tmp_rel: Some(".stg.heav3ns-cas-tmp-s-1-4".into()),
                backup_tmp_rel: Some(bak2.into()),
            },
        ],
        created_dirs: vec![],
    };
    persist_restore_tx_journal(&cas_root, &j).unwrap();

    // Stage interruption 1: crash mid-R4 (rollback step 2) -> journal stays, NO GC ran yet!
    {
        let _f = arm_fault("tx_recovery_rollback_step", 2);
        assert!(cas
            .reconcile()
            .unwrap_err()
            .contains("tx_recovery_rollback_step"));
    }
    assert!(has_pending_restore_tx_journal(&cas_root).unwrap());
    assert!(
        cas_root.join("blobs").join(".dead.tmp.1").exists(),
        "R6 temp cleanup MUST NOT run before R4-R5 complete"
    );

    // Stage interruption 2: crash between R4 and R5 (`tx_recovery_pre_sync`) -> journal stays, NO GC ran yet!
    {
        let _f = arm_fault("tx_recovery_pre_sync", 1);
        assert!(cas
            .reconcile()
            .unwrap_err()
            .contains("tx_recovery_pre_sync"));
    }
    assert!(has_pending_restore_tx_journal(&cas_root).unwrap());
    assert!(cas_root
        .join("blobs")
        .join("0000000000000000000000000000000000000000000000000000000000000000")
        .exists());

    // Final recovery run completes R4 -> R5 -> R6 -> R7 -> R8 -> R9!
    let stats1 = cas.reconcile().unwrap();
    assert!(!has_pending_restore_tx_journal(&cas_root).unwrap());
    assert_eq!(fs::read(ws.join("f1.txt")).unwrap(), old1);
    assert_eq!(fs::read(ws.join("f2.txt")).unwrap(), old2);
    assert_eq!(stats1.tmp_blobs_removed, 1);
    assert_eq!(stats1.tmp_manifests_removed, 1);
    assert_eq!(stats1.tmp_receipts_removed, 1);
    assert_eq!(stats1.evicted_manifests, 2);
    assert_eq!(stats1.orphan_blobs_removed, 3); // 2 blobs from the 2 evicted manifests + 1 planted orphan blob
    assert!(!cas_root
        .join("blobs")
        .join("0000000000000000000000000000000000000000000000000000000000000000")
        .exists());
    assert_eq!(
        load_manifests_with_paths(&cas_root).len(),
        MAX_STORED_SNAPSHOTS
    );
    assert_all_manifests_blobs_intact(&cas_root);

    // Fixed-point convergence proof: R(R(s)) == R(s) with ZERO mutations!
    let stats2 = cas.reconcile().unwrap();
    assert_eq!(stats2.tmp_blobs_removed, 0);
    assert_eq!(stats2.tmp_manifests_removed, 0);
    assert_eq!(stats2.tmp_receipts_removed, 0);
    assert_eq!(stats2.tmp_restore_files_removed, 0);
    assert_eq!(stats2.evicted_manifests, 0);
    assert_eq!(stats2.orphan_blobs_removed, 0);

    let _ = fs::remove_dir_all(&base);
    let _ = fs::remove_dir_all(&cas_root);
}

#[test]
fn test_c011_concurrent_engine_lock_stress() {
    let (base, ws, cas_root) = fresh_c011_ws("lock-dag-stress");
    fs::write(ws.join("main.rs"), "fn main() {}\n").unwrap();
    let provider = ScriptedProvider::new(vec![]);
    let engine = Arc::new(AgentEngine::new(&ws, AgentConfig::default(), provider));
    let s0 = engine
        .cas
        .lock()
        .unwrap()
        .capture_snapshot("s0", 0)
        .unwrap();
    let _ = engine.create_snapshot(); // index 0 snapshot so concurrent rewind_to_snapshot(0) exercises F-01!

    let mut handles = Vec::new();
    for tid in 0..8usize {
        let eng = Arc::clone(&engine);
        let s0_id = s0.clone();
        handles.push(std::thread::spawn(move || {
            for iter in 0..25usize {
                match (tid + iter) % 7 {
                    0 => {
                        let _ = eng.handle_slash_command("/stats");
                    }
                    1 => {
                        let _ = eng.handle_slash_command("/diff");
                    }
                    2 => {
                        let _ = eng.create_snapshot();
                    }
                    3 => {
                        let _ = eng.rewind_to_snapshot(0);
                    }
                    4 => {
                        eng.vfs().lock().unwrap().stage_write(
                            &format!("t{tid}.txt"),
                            &format!("v{iter}"),
                            None,
                        );
                        let _ = eng.handle_slash_command("/commit");
                    }
                    5 => {
                        let _ = eng.handle_slash_command(&format!("/restore {s0_id}"));
                    }
                    _ => {
                        let _ = eng.undo_last_turn(false);
                    }
                }
            }
        }));
    }
    for h in handles {
        h.join().expect("lock stress thread panicked");
    }
    assert!(!has_pending_restore_tx_journal(&cas_root).unwrap());
    assert_all_manifests_blobs_intact(&cas_root);

    let _ = fs::remove_dir_all(&base);
    let _ = fs::remove_dir_all(&cas_root);
}

// =============================================================================
// REAL MULTI-PROCESS ADVERSARIAL SCHEDULES WITH DETERMINISTIC BARRIERS (GATE K)
// =============================================================================

#[test]
#[ignore]
fn c011_mp_worker_entry() {
    let role = std::env::var("HEAV3NS_C11_ROLE").unwrap_or_default();
    let ws = PathBuf::from(std::env::var("HEAV3NS_C11_WS").unwrap());
    let ready = std::env::var("HEAV3NS_C11_READY").ok().map(PathBuf::from);
    let go = std::env::var("HEAV3NS_C11_GO").ok().map(PathBuf::from);
    let arg = std::env::var("HEAV3NS_C11_ARG").unwrap_or_default();

    let signal_and_wait = || {
        if let Some(ref r) = ready {
            let _ = fs::write(r, b"ready");
        }
        if let Some(ref g) = go {
            assert!(
                wait_for_file(g, Duration::from_secs(15)),
                "timed out waiting for GO barrier"
            );
        }
    };

    match role.as_str() {
        "evictor" => {
            let budget: u64 = arg.parse().unwrap();
            let mut cas = WorkspaceSnapshotCas::open(&ws).with_max_cas_bytes(budget);
            signal_and_wait();
            let mut ok_count = 0usize;
            for i in 1..=10u64 {
                let payload = uncompressible_bytes(10_000, i * 101 + 7);
                let _ = fs::write(ws.join("data.bin"), &payload);
                if cas.capture_snapshot(&format!("evict-{i}"), i).is_ok() {
                    ok_count += 1;
                }
            }
            assert!(
                ok_count >= 1,
                "evictor must complete at least 1 budgeted capture/eviction"
            );
        }
        "stale_handle" => {
            let mut parts = arg.splitn(2, ',');
            let s1 = parts.next().unwrap().to_string();
            let budget: u64 = parts.next().unwrap().parse().unwrap();
            let mut cas = WorkspaceSnapshotCas::open(&ws).with_max_cas_bytes(budget);
            signal_and_wait();
            let mut observed_eviction = false;
            for i in 1..=60u64 {
                if let Err(e) = cas.diff_between(&s1, None) {
                    assert!(
                        e.contains("not found"),
                        "evicted S1 diff must report not found, got: {e}"
                    );
                    let r_err = cas
                        .restore_full_snapshot(&s1)
                        .expect_err("evicted S1 restore must fail");
                    assert!(
                        r_err.contains("not found"),
                        "evicted S1 restore must report not found, got: {r_err}"
                    );
                    observed_eviction = true;
                    break;
                }
                if i % 3 == 0 {
                    let _ = cas.capture_snapshot(&format!("stale-{i}"), 100 + i);
                }
                std::thread::sleep(Duration::from_millis(15));
            }
            assert!(
                observed_eviction,
                "stale_handle must observe and reject evicted S1"
            );
        }
        "restore_loop" => {
            let parts: Vec<&str> = arg.split(',').collect();
            let (s0, s1) = (parts[0], parts[1]);
            let mut cas = WorkspaceSnapshotCas::open(&ws);
            signal_and_wait();
            for i in 0..8usize {
                let tgt = if i % 2 == 0 { s0 } else { s1 };
                cas.restore_full_snapshot(tgt).unwrap();
            }
        }
        "capture_loop" => {
            let mut cas = WorkspaceSnapshotCas::open(&ws);
            signal_and_wait();
            for i in 0..10u64 {
                let _ = cas.capture_snapshot(&format!("conc-{i}"), 50 + i);
            }
        }
        "crash_restore" => {
            let mut cas = WorkspaceSnapshotCas::open(&ws);
            signal_and_wait();
            let _ = cas.restore_full_snapshot(&arg);
        }
        "waiting_reader" => {
            let cas = WorkspaceSnapshotCas::open(&ws);
            signal_and_wait();
            let vals: Vec<String> = cas
                .read_transaction(|confined| {
                    let mut out = Vec::new();
                    for idx in 0..4 {
                        let bytes = confined
                            .read_regular_file_bounded(&format!("f{idx}.txt"), 4096)?
                            .unwrap_or_default();
                        out.push(String::from_utf8_lossy(&bytes).into_owned());
                    }
                    Ok(out)
                })
                .expect("waiting reader must recover cleanly after lock holder SIGKILL");
            assert!(
                vals.iter().all(|v| v == "GEN-OLD"),
                "reader observed mixed generation: {vals:?}"
            );
        }
        "reconciler" => {
            let mut cas = WorkspaceSnapshotCas::open(&ws);
            signal_and_wait();
            cas.reconcile().unwrap();
        }
        "admitter" => {
            let budget: u64 = arg.parse().unwrap();
            let mut cas = WorkspaceSnapshotCas::open(&ws).with_max_cas_bytes(budget);
            signal_and_wait();
            let _ = cas.capture_snapshot("post-recovery-admit", 99);
        }
        _ => panic!("unknown C11 role: {role}"),
    }
}

fn spawn_c11_worker(
    role: &str,
    ws: &Path,
    ready: &Path,
    go: &Path,
    arg: &str,
    pause_at: Option<(&str, usize)>,
) -> std::process::Child {
    let mut cmd = Command::new(std::env::current_exe().unwrap());
    cmd.args([
        "--exact",
        "core::cas_composition_tests::c011_mp_worker_entry",
        "--ignored",
        "--nocapture",
    ])
    .env("HEAV3NS_C11_ROLE", role)
    .env("HEAV3NS_C11_WS", ws)
    .env("HEAV3NS_C11_READY", ready)
    .env("HEAV3NS_C11_GO", go)
    .env("HEAV3NS_C11_ARG", arg)
    .stderr(Stdio::null());
    if let Some((pt, hit)) = pause_at {
        cmd.env("HEAV3NS_CAS_PAUSE_AT", pt)
            .env("HEAV3NS_CAS_PAUSE_HIT", hit.to_string())
            .stdout(Stdio::piped());
    } else {
        cmd.stdout(Stdio::null());
    }
    cmd.spawn()
        .expect("failed spawning C11 multiprocess worker")
}

fn wait_until_paused_and_sigkill(child: &mut std::process::Child, expected_point: &str) {
    use std::io::{BufRead, BufReader};
    let mut reader = BufReader::new(child.stdout.take().expect("paused child must pipe stdout"));
    let mut line = String::new();
    let needle = format!("CAS_PAUSED:{expected_point}");
    loop {
        line.clear();
        assert!(
            reader
                .read_line(&mut line)
                .expect("reading paused child stdout")
                > 0,
            "child exited before reaching {needle}"
        );
        if line.contains(&needle) {
            break;
        }
    }
    child.kill().expect("OS SIGKILL failed");
    assert!(
        !child.wait().expect("wait after SIGKILL").success(),
        "killed child must terminate abnormally"
    );
}

#[test]
fn test_c011_multiprocess_eviction_and_gc_under_capture() {
    let (base, ws, cas_root) = fresh_c011_ws("mp-evict-gc");
    fs::write(ws.join("data.bin"), uncompressible_bytes(10_000, 1)).unwrap();
    let mut cas = WorkspaceSnapshotCas::open(&ws);
    let _s0 = cas.capture_snapshot("s0", 0).unwrap();
    fs::write(ws.join("data.bin"), uncompressible_bytes(10_000, 2)).unwrap();
    let s1 = cas.capture_snapshot("s1", 1).unwrap();
    let budget = {
        let lock = acquire_cas_lock(&cas_root).unwrap();
        committed_cas_bytes_locked(&cas_root, &lock) + 6_000 // fits S0 + 1 rolling snap (~21 KiB); next capture MUST evict S1!
    };

    let r1 = base.join("r1");
    let r2 = base.join("r2");
    let go = base.join("go");
    let mut c1 = spawn_c11_worker("evictor", &ws, &r1, &go, &budget.to_string(), None);
    let mut c2 = spawn_c11_worker(
        "stale_handle",
        &ws,
        &r2,
        &go,
        &format!("{s1},{budget}"),
        None,
    );
    assert!(wait_for_file(&r1, Duration::from_secs(10)));
    assert!(wait_for_file(&r2, Duration::from_secs(10)));
    fs::write(&go, b"go").unwrap();
    assert!(c1.wait().unwrap().success());
    assert!(c2.wait().unwrap().success());

    assert_all_manifests_blobs_intact(&cas_root);
    let lock = acquire_cas_lock(&cas_root).unwrap();
    let final_bytes = committed_cas_bytes_locked(&cas_root, &lock);
    assert!(
        final_bytes > 0 && final_bytes <= budget,
        "final_bytes ({final_bytes}) must stay within budget ({budget})"
    );
    drop(lock);

    let _ = fs::remove_dir_all(&base);
    let _ = fs::remove_dir_all(&cas_root);
}

#[test]
fn test_c011_multiprocess_restore_vs_capture_and_post_commit_edit() {
    // Part 1 (INT-12): Multi-process concurrent restore_full_snapshot vs capture_snapshot
    let (base, ws, cas_root) = fresh_c011_ws("mp-restore-capture");
    for i in 0..6 {
        fs::write(ws.join(format!("f{i}.txt")), "GEN-0").unwrap();
    }
    let mut cas = WorkspaceSnapshotCas::open(&ws);
    let s0 = cas.capture_snapshot("g0", 0).unwrap();
    for i in 0..6 {
        fs::write(ws.join(format!("f{i}.txt")), "GEN-1").unwrap();
    }
    let s1 = cas.capture_snapshot("g1", 1).unwrap();

    let r1 = base.join("r1");
    let r2 = base.join("r2");
    let go = base.join("go");
    let mut c1 = spawn_c11_worker("restore_loop", &ws, &r1, &go, &format!("{s0},{s1}"), None);
    let mut c2 = spawn_c11_worker("capture_loop", &ws, &r2, &go, "", None);
    assert!(wait_for_file(&r1, Duration::from_secs(10)));
    assert!(wait_for_file(&r2, Duration::from_secs(10)));
    fs::write(&go, b"go").unwrap();
    assert!(c1.wait().unwrap().success());
    assert!(c2.wait().unwrap().success());

    let h0 = sha256_hex(b"GEN-0");
    let h1 = sha256_hex(b"GEN-1");
    for (_, m) in load_manifests_with_paths(&cas_root) {
        let hashes: Vec<&str> = (0..6)
            .map(|i| m.files[&format!("f{i}.txt")].sha256.as_str())
            .collect();
        let all_g0 = hashes.iter().all(|&h| h == h0);
        let all_g1 = hashes.iter().all(|&h| h == h1);
        assert!(
            all_g0 || all_g1,
            "Captured manifest '{}' observed MIXED generation: {hashes:?}",
            m.id
        );
    }
    assert_all_manifests_blobs_intact(&cas_root);

    // Part 2 (INT-15): Real OS SIGKILL after Committed journal persisted -> external user edit -> Child B recovery preserves edit!
    let r3 = base.join("r3");
    let go3 = base.join("go3");
    fs::write(&go3, b"go").unwrap();
    let mut c3 = spawn_c11_worker(
        "crash_restore",
        &ws,
        &r3,
        &go3,
        &s0,
        Some(("tx_state_committed", 1)),
    );
    wait_until_paused_and_sigkill(&mut c3, "tx_state_committed");
    assert!(
        has_pending_restore_tx_journal(&cas_root).unwrap(),
        "Committed journal must remain on disk"
    );
    // Legitimate external user edit AFTER Committed!
    fs::write(ws.join("f0.txt"), "LEGIT-POST-COMMIT-USER-EDIT").unwrap();

    let r4 = base.join("r4");
    let go4 = base.join("go4");
    fs::write(&go4, b"go").unwrap();
    let mut c4 = spawn_c11_worker("reconciler", &ws, &r4, &go4, "", None);
    assert!(c4.wait().unwrap().success());
    assert!(!has_pending_restore_tx_journal(&cas_root).unwrap());
    assert_eq!(
        fs::read_to_string(ws.join("f0.txt")).unwrap(),
        "LEGIT-POST-COMMIT-USER-EDIT"
    );
    assert_eq!(fs::read_to_string(ws.join("f1.txt")).unwrap(), "GEN-0");

    let _ = fs::remove_dir_all(&base);
    let _ = fs::remove_dir_all(&cas_root);
}

#[test]
fn test_c011_multiprocess_lock_holder_sigkill_and_reader_upgrade() {
    use std::io::{BufRead, BufReader};
    let (base, ws, cas_root) = fresh_c011_ws("mp-sigkill-reader");
    for i in 0..4 {
        fs::write(ws.join(format!("f{i}.txt")), "GEN-NEW").unwrap();
    }
    let mut cas = WorkspaceSnapshotCas::open(&ws);
    let s_new = cas.capture_snapshot("new", 0).unwrap();
    for i in 0..4 {
        fs::write(ws.join(format!("f{i}.txt")), "GEN-OLD").unwrap();
    }

    // 1. Pre-open Child B reader while workspace is clean; it signals `r2` then blocks on `go2`.
    let r2 = base.join("r2");
    let go2 = base.join("go2");
    let mut reader = spawn_c11_worker("waiting_reader", &ws, &r2, &go2, "", None);
    assert!(wait_for_file(&r2, Duration::from_secs(10)));

    // 2. Child A acquires flock(LOCK_EX) and pauses mid-Publishing (hit 2 of restore_rename -> f0 published, f1..f3 still GEN-OLD!)
    let r1 = base.join("r1");
    let go1 = base.join("go1");
    fs::write(&go1, b"go").unwrap();
    let mut crasher = spawn_c11_worker(
        "crash_restore",
        &ws,
        &r1,
        &go1,
        &s_new,
        Some(("restore_rename", 2)),
    );
    let stdout = crasher.stdout.take().unwrap();
    let mut br = BufReader::new(stdout);
    let mut line = String::new();
    loop {
        line.clear();
        assert!(
            br.read_line(&mut line).unwrap() > 0,
            "crasher exited before pause"
        );
        if line.contains("CAS_PAUSED:restore_rename") {
            break;
        }
    }

    // 3. Release Child B reader so it actively contends on flock(LOCK_SH) while Child A still holds flock(LOCK_EX)!
    fs::write(&go2, b"go").unwrap();
    std::thread::sleep(Duration::from_millis(80));

    // 4. Send REAL OS SIGKILL to lock-holder Child A! Kernel releases flock -> Child B wakes, upgrades LOCK_SH->LOCK_EX, recovers GEN-OLD!
    crasher.kill().unwrap();
    assert!(!crasher.wait().unwrap().success());
    assert!(
        reader.wait().unwrap().success(),
        "waiting reader upgrade recovery must succeed and see 100% GEN-OLD"
    );
    assert!(!has_pending_restore_tx_journal(&cas_root).unwrap());
    for i in 0..4 {
        assert_eq!(
            fs::read_to_string(ws.join(format!("f{i}.txt"))).unwrap(),
            "GEN-OLD"
        );
    }

    let _ = fs::remove_dir_all(&base);
    let _ = fs::remove_dir_all(&cas_root);
}

#[test]
fn test_c011_multiprocess_recovery_and_admission() {
    let (base, ws, cas_root) = fresh_c011_ws("mp-recover-admit");
    for i in 0..4 {
        fs::write(ws.join(format!("f{i}.txt")), "GEN-TGT").unwrap();
    }
    let mut cas = WorkspaceSnapshotCas::open(&ws);
    let s_tgt = cas.capture_snapshot("tgt", 0).unwrap();
    for i in 0..4 {
        fs::write(ws.join(format!("f{i}.txt")), "GEN-ORIG").unwrap();
    }
    let r0 = base.join("r0");
    let go0 = base.join("go0");
    fs::write(&go0, b"go").unwrap();
    let mut crasher = spawn_c11_worker(
        "crash_restore",
        &ws,
        &r0,
        &go0,
        &s_tgt,
        Some(("restore_rename", 2)),
    );
    wait_until_paused_and_sigkill(&mut crasher, "restore_rename");
    assert!(has_pending_restore_tx_journal(&cas_root).unwrap());

    // Plant orphan blob so reconciler has GC work while admitter competes for CasLock under budget
    fs::write(
        cas_root
            .join("blobs")
            .join("ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff"),
        vec![0u8; 4096],
    )
    .unwrap();
    let budget = 64 * 1024u64;

    let r1 = base.join("r1");
    let r2 = base.join("r2");
    let go = base.join("go");
    let mut c1 = spawn_c11_worker("reconciler", &ws, &r1, &go, "", None);
    let mut c2 = spawn_c11_worker("admitter", &ws, &r2, &go, &budget.to_string(), None);
    assert!(wait_for_file(&r1, Duration::from_secs(10)));
    assert!(wait_for_file(&r2, Duration::from_secs(10)));
    fs::write(&go, b"go").unwrap();
    assert!(c1.wait().unwrap().success());
    assert!(c2.wait().unwrap().success());

    assert!(!has_pending_restore_tx_journal(&cas_root).unwrap());
    for i in 0..4 {
        assert_eq!(
            fs::read_to_string(ws.join(format!("f{i}.txt"))).unwrap(),
            "GEN-ORIG"
        );
    }
    assert_all_manifests_blobs_intact(&cas_root);
    let lock = acquire_cas_lock(&cas_root).unwrap();
    assert!(committed_cas_bytes_locked(&cas_root, &lock) <= budget);
    drop(lock);

    let _ = fs::remove_dir_all(&base);
    let _ = fs::remove_dir_all(&cas_root);
}
