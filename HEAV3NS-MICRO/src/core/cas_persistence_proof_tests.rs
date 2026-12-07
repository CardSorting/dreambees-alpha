// [LAYER: CORE]
use crate::domain::interfaces::IWorkspaceSnapshotCas;
use crate::domain::types::tick_result::TurnReceipt;
use crate::domain::ProviderTokenUsage;
use crate::infrastructure::workspace_cas::WorkspaceSnapshotCas;
use crate::infrastructure::workspace_cas_storage::{acquire_cas_lock, committed_cas_bytes_locked};
use crate::infrastructure::workspace_cas_tx::{cas_telemetry, fault_injection::arm_fault};
use crate::infrastructure::workspace_fs_confined::ConfinedWorkspaceDir;
use crate::infrastructure::workspace_restore_tx::{
    persist_restore_tx_journal, recover_restore_tx_journal, DestinationInventoryEntry,
    RestoreTxJournal, RestoreTxState, RESTORE_TX_JOURNAL_NAME, RESTORE_TX_JOURNAL_VERSION,
};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

fn fresh_c010_ws(tag: &str) -> (PathBuf, PathBuf, PathBuf) {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let id = SEQ.fetch_add(1, Ordering::Relaxed);
    let base = std::env::temp_dir().join(format!("heav3ns-c010-{tag}-{}-{id}", std::process::id()));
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

fn count_matching(dir: &Path, needle: &str) -> usize {
    fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.file_name().to_string_lossy().contains(needle))
                .count()
        })
        .unwrap_or(0)
}

fn actual_cas_disk_bytes(cas_root: &Path) -> u64 {
    let mut total = 0u64;
    for sub in ["blobs", "manifests"] {
        if let Ok(rd) = fs::read_dir(cas_root.join(sub)) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if name.contains(".tmp.") || name.starts_with(".tmp_") {
                    continue;
                }
                if let Ok(m) = e.metadata() {
                    if m.is_file() {
                        total = total.saturating_add(m.len());
                    }
                }
            }
        }
    }
    total
}

#[test]
fn test_c010_contradictory_journals_cross_ws_escape_and_budget_receipts() {
    let (base, ws, cas_root) = fresh_c010_ws("contradictory-and-guards");
    fs::create_dir_all(ws.join("src")).unwrap();
    fs::create_dir_all(ws.join("unrelated_empty_dir")).unwrap();
    fs::write(ws.join("README.md"), b"IMPORTANT-USER-DATA").unwrap();
    fs::write(ws.join("src/main.rs"), b"fn main() {}").unwrap();
    let mut cas = WorkspaceSnapshotCas::open(&ws);
    let _s0 = cas.capture_snapshot("s0", 0).unwrap();
    let root_id = ConfinedWorkspaceDir::open(&ws).unwrap().root_id();
    let valid_h = sha256_hex(b"valid");
    let readme_h = sha256_hex(b"IMPORTANT-USER-DATA");
    let jpath = cas_root.join(RESTORE_TX_JOURNAL_NAME);

    let mk = |rel: &str,
              old_h: Option<String>,
              old_sz: Option<u64>,
              was_dir: bool,
              tgt_h: Option<String>,
              tgt_sz: Option<u64>,
              stg: Option<&str>,
              bak: Option<&str>| {
        DestinationInventoryEntry {
            rel_path: rel.to_string(),
            expected_old_sha256: old_h,
            expected_old_size: old_sz,
            expected_old_was_dir: was_dir,
            target_sha256: tgt_h,
            target_size: tgt_sz,
            staged_tmp_rel: stg.map(ToString::to_string),
            backup_tmp_rel: bak.map(ToString::to_string),
        }
    };

    // D3: ALL contradictory valid-JSON v2 journals must fail closed with CAS_JOURNAL_CORRUPT
    //     and NEVER touch README.md, src/main.rs, or unrelated_empty_dir!
    let bad_journals = vec![
        // 1. User file masquerading as staged_tmp_rel
        RestoreTxJournal {
            version: 2,
            tx_id: "b1".into(),
            workspace_root: ws.clone(),
            root_id,
            state: RestoreTxState::Staged,
            entries: vec![mk(
                "a.txt",
                None,
                None,
                false,
                Some(valid_h.clone()),
                Some(5),
                Some("README.md"),
                None,
            )],
            created_dirs: vec![],
        },
        // 2. User file masquerading as backup_tmp_rel
        RestoreTxJournal {
            version: 2,
            tx_id: "b2".into(),
            workspace_root: ws.clone(),
            root_id,
            state: RestoreTxState::Committed,
            entries: vec![mk(
                "a.txt",
                Some(valid_h.clone()),
                Some(5),
                false,
                Some(valid_h.clone()),
                Some(5),
                Some(".s.heav3ns-cas-tmp-1"),
                Some("src/main.rs"),
            )],
            created_dirs: vec![],
        },
        // 3. D3 Counterexample #1: expected_old_sha256=Some with backup_tmp_rel=None (would have unlinked README.md!)
        RestoreTxJournal {
            version: 2,
            tx_id: "b3".into(),
            workspace_root: ws.clone(),
            root_id,
            state: RestoreTxState::Publishing,
            entries: vec![mk(
                "README.md",
                Some(valid_h.clone()),
                Some(5),
                false,
                Some(readme_h),
                Some(19),
                Some(".s.heav3ns-cas-tmp-1"),
                None,
            )],
            created_dirs: vec![],
        },
        // 4. D3 Counterexample #2: unrelated created_dirs (would have rmdir'd unrelated_empty_dir!)
        RestoreTxJournal {
            version: 2,
            tx_id: "b4".into(),
            workspace_root: ws.clone(),
            root_id,
            state: RestoreTxState::Publishing,
            entries: vec![mk(
                "a.txt",
                None,
                None,
                false,
                Some(valid_h.clone()),
                Some(5),
                Some(".s.heav3ns-cas-tmp-1"),
                None,
            )],
            created_dirs: vec!["unrelated_empty_dir".into()],
        },
        // 5. Duplicate rel_path
        RestoreTxJournal {
            version: 2,
            tx_id: "b5".into(),
            workspace_root: ws.clone(),
            root_id,
            state: RestoreTxState::Staged,
            entries: vec![
                mk(
                    "a.txt",
                    None,
                    None,
                    false,
                    Some(valid_h.clone()),
                    Some(5),
                    Some(".s1.heav3ns-cas-tmp-1"),
                    None,
                ),
                mk(
                    "a.txt",
                    None,
                    None,
                    false,
                    Some(valid_h.clone()),
                    Some(5),
                    Some(".s2.heav3ns-cas-tmp-2"),
                    None,
                ),
            ],
            created_dirs: vec![],
        },
        // 6. target_sha256=Some with staged_tmp_rel=None
        RestoreTxJournal {
            version: 2,
            tx_id: "b6".into(),
            workspace_root: ws.clone(),
            root_id,
            state: RestoreTxState::Publishing,
            entries: vec![mk(
                "a.txt",
                None,
                None,
                false,
                Some(valid_h.clone()),
                Some(5),
                None,
                None,
            )],
            created_dirs: vec![],
        },
        // 7. Invalid hex SHA-256 & empty entries
        RestoreTxJournal {
            version: 2,
            tx_id: "b7".into(),
            workspace_root: ws.clone(),
            root_id,
            state: RestoreTxState::Staged,
            entries: vec![],
            created_dirs: vec![],
        },
    ];
    for (idx, bj) in bad_journals.iter().enumerate() {
        persist_restore_tx_journal(&cas_root, bj).unwrap();
        let err = cas
            .reconcile()
            .expect_err(&format!("bad journal #{idx} must fail closed"));
        assert!(
            err.contains("CAS_JOURNAL_CORRUPT"),
            "bad journal #{idx} got: {err}"
        );
        assert!(jpath.exists(), "corrupt journal must stay intact");
        assert_eq!(
            fs::read(ws.join("README.md")).unwrap(),
            b"IMPORTANT-USER-DATA"
        );
        assert_eq!(fs::read(ws.join("src/main.rs")).unwrap(), b"fn main() {}");
        assert!(
            ws.join("unrelated_empty_dir").is_dir(),
            "unrelated empty user dir must NEVER be removed"
        );
    }
    fs::remove_file(&jpath).unwrap();

    // D4 + R2: WorkspaceSnapshotCas::open(&ws_a) — BOTH when ws_a is a valid dir AND when ws_a is
    //          deleted/unopenable (confined=None) — MUST NEVER follow a crafted journal pointing to ws_b!
    let ws_b = base.join("ws_b_victim");
    fs::create_dir_all(&ws_b).unwrap();
    let victim_tmp = ".victim.heav3ns-cas-tmp-1-1-1";
    fs::write(ws_b.join(victim_tmp), b"DO-NOT-TOUCH-WS-B").unwrap();
    let root_b = ConfinedWorkspaceDir::open(&ws_b).unwrap().root_id();
    let cross_j = RestoreTxJournal {
        version: RESTORE_TX_JOURNAL_VERSION,
        tx_id: "cross-ws-escape".to_string(),
        workspace_root: ws_b.clone(),
        root_id: root_b,
        state: RestoreTxState::Staged,
        entries: vec![mk(
            "x.txt",
            None,
            None,
            false,
            Some(valid_h.clone()),
            Some(5),
            Some(victim_tmp),
            None,
        )],
        created_dirs: Vec::new(),
    };
    persist_restore_tx_journal(&cas_root, &cross_j).unwrap();
    let mut reopened_a = WorkspaceSnapshotCas::open(&ws);
    assert!(
        ws_b.join(victim_tmp).exists(),
        "open(&ws_a) MUST NEVER unlink files inside ws_b!"
    );
    assert!(reopened_a
        .reconcile()
        .unwrap_err()
        .contains("CAS_WORKSPACE_IDENTITY_CHANGED"));
    // R2: Even when `ws_missing` cannot be opened by ConfinedWorkspaceDir (confined=None), open() must fail closed!
    let ws_missing = base.join("ws_missing_dir");
    let probe_m = WorkspaceSnapshotCas::open(&ws_missing);
    let cas_missing = probe_m.cas_root().to_path_buf();
    persist_restore_tx_journal(&cas_missing, &cross_j).unwrap();
    let _reopened_m = WorkspaceSnapshotCas::open(&ws_missing);
    assert!(
        ws_b.join(victim_tmp).exists(),
        "R2: open(&missing_ws) with confined=None MUST NEVER touch ws_b!"
    );
    let _ = fs::remove_dir_all(&cas_missing);
    fs::remove_file(&jpath).unwrap();

    // D7: JSON-escaped control bytes in snapshot label MUST NOT trigger destructive eviction of S1!
    let ws_bgt = base.join("ws_bgt");
    fs::create_dir_all(&ws_bgt).unwrap();
    let probe_bgt = WorkspaceSnapshotCas::open(&ws_bgt);
    let cas_bgt = probe_bgt.cas_root().to_path_buf();
    let _ = fs::remove_dir_all(&cas_bgt);
    drop(probe_bgt);
    let mut c_bgt = WorkspaceSnapshotCas::open(&ws_bgt).with_max_cas_bytes(9_500);
    let prng = |len: usize, mut s: u64| -> Vec<u8> {
        let mut out = Vec::with_capacity(len);
        while out.len() < len {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            let b = s.to_le_bytes();
            let take = (len - out.len()).min(8);
            out.extend_from_slice(&b[..take]);
        }
        out
    };
    fs::write(ws_bgt.join("base.txt"), prng(200, 11)).unwrap();
    let _b0 = c_bgt.capture_snapshot("b0", 0).unwrap();
    fs::write(ws_bgt.join("eph.bin"), prng(4500, 22)).unwrap();
    let _b1 = c_bgt.capture_snapshot("b1", 1).unwrap();
    fs::remove_file(ws_bgt.join("eph.bin")).unwrap();
    fs::write(ws_bgt.join("big.bin"), prng(8200, 33)).unwrap();
    let ctrl_label = "\x01".repeat(250); // expands 6x to 1500 bytes in JSON!
    assert!(c_bgt
        .capture_snapshot(&ctrl_label, 2)
        .unwrap_err()
        .contains("CAS_BUDGET_EXCEEDED"));
    assert_eq!(
        c_bgt.snapshots().len(),
        2,
        "S1 must NOT be evicted due to JSON-escaped label underestimation"
    );
    let _ = fs::remove_dir_all(&cas_bgt);

    // D8: Torn trailing line (no newline) in receipts.jsonl must be healed on next append_turn_receipt!
    let rpath = cas_root.join("receipts.jsonl");
    fs::write(&rpath, b"{\"truncated_torn_line\":true").unwrap();
    let receipt = TurnReceipt {
        schema: "heav3ns.turn_receipt.v1".into(),
        turn_id: "healed-receipt".into(),
        frame_index: 7,
        timestamp_ms: 12345,
        provider: "test".into(),
        model: "test".into(),
        posture: "auto".into(),
        outcome: "completed".into(),
        duration_ms: 1,
        usage: ProviderTokenUsage::default(),
        billing_display: "0".into(),
        billing_kind: "free".into(),
        prefix_hash: "abcd".into(),
        prefix_status: "stable".into(),
        snapshot_before: Some("s0".into()),
        snapshot_after: Some("s1".into()),
        file_changes: Vec::new(),
        commands: Vec::new(),
        approvals: Vec::new(),
        tools_run: 0,
        not_recorded: Vec::new(),
        claim_ceiling: Vec::new(),
        ci_gate: None,
    };
    cas.append_turn_receipt(&receipt);
    let loaded = cas.load_recent_receipts(10);
    assert_eq!(
        loaded.len(),
        1,
        "post-torn receipt must NOT be fused onto torn line"
    );
    assert_eq!(loaded[0].turn_id, "healed-receipt");

    let _ = fs::remove_dir_all(&base);
    let _ = fs::remove_dir_all(&cas_root);
}

#[test]
fn test_c010_ambiguous_outcomes_post_commit_edit_and_nonempty_dir_rollback() {
    let (base, ws, cas_root) = fresh_c010_ws("ambiguous-and-d2");
    fs::write(ws.join("a.txt"), b"OLD-A").unwrap();
    fs::write(ws.join("b.txt"), b"OLD-B").unwrap();
    fs::write(ws.join("extra.txt"), b"OLD-EXTRA").unwrap();
    let mut cas = WorkspaceSnapshotCas::open(&ws);
    let _s_old = cas.capture_snapshot("old", 0).unwrap();
    let root_id = ConfinedWorkspaceDir::open(&ws).unwrap().root_id();

    // 1. Ambiguous Phase 4B (BackedUp) + leftover .restore.staging.tmp.* coexisting
    let bak_a = ".baka.heav3ns-cas-tmp-10-1-1";
    let bak_extra = ".bakx.heav3ns-cas-tmp-10-1-2";
    let bak_b = ".bakb.heav3ns-cas-tmp-10-1-3";
    let stg_a = ".stga.heav3ns-cas-tmp-10-1-4";
    let stg_b = ".stgb.heav3ns-cas-tmp-10-1-5";
    fs::hard_link(ws.join("a.txt"), ws.join(bak_a)).unwrap();
    fs::rename(ws.join("extra.txt"), ws.join(bak_extra)).unwrap();
    fs::write(ws.join(stg_a), b"NEW-A").unwrap();
    fs::write(ws.join(stg_b), b"NEW-B").unwrap();
    let orphan_jtmp = cas_root.join(".restore.staging.tmp.99999.1.0");
    fs::write(&orphan_jtmp, b"{truncated").unwrap();
    let amb_j = RestoreTxJournal {
        version: RESTORE_TX_JOURNAL_VERSION,
        tx_id: "rtx-amb-4b".into(),
        workspace_root: ws.clone(),
        root_id,
        state: RestoreTxState::BackedUp,
        entries: vec![
            DestinationInventoryEntry {
                rel_path: "a.txt".into(),
                expected_old_sha256: Some(sha256_hex(b"OLD-A")),
                expected_old_size: Some(5),
                expected_old_was_dir: false,
                target_sha256: Some(sha256_hex(b"NEW-A")),
                target_size: Some(5),
                staged_tmp_rel: Some(stg_a.into()),
                backup_tmp_rel: Some(bak_a.into()),
            },
            DestinationInventoryEntry {
                rel_path: "extra.txt".into(),
                expected_old_sha256: Some(sha256_hex(b"OLD-EXTRA")),
                expected_old_size: Some(9),
                expected_old_was_dir: false,
                target_sha256: None,
                target_size: None,
                staged_tmp_rel: None,
                backup_tmp_rel: Some(bak_extra.into()),
            },
            DestinationInventoryEntry {
                rel_path: "b.txt".into(),
                expected_old_sha256: Some(sha256_hex(b"OLD-B")),
                expected_old_size: Some(5),
                expected_old_was_dir: false,
                target_sha256: Some(sha256_hex(b"NEW-B")),
                target_size: Some(5),
                staged_tmp_rel: Some(stg_b.into()),
                backup_tmp_rel: Some(bak_b.into()),
            },
        ],
        created_dirs: Vec::new(),
    };
    persist_restore_tx_journal(&cas_root, &amb_j).unwrap();
    cas.reconcile().unwrap();
    assert!(!orphan_jtmp.exists());
    assert_eq!(fs::read(ws.join("a.txt")).unwrap(), b"OLD-A");
    assert_eq!(fs::read(ws.join("b.txt")).unwrap(), b"OLD-B");
    assert_eq!(fs::read(ws.join("extra.txt")).unwrap(), b"OLD-EXTRA");
    assert_eq!(count_matching(&ws, ".heav3ns-cas-tmp-"), 0);

    // 2. D2 + MP5: Post-commit cleanup fault returns Ok -> user legitimately edits a.txt ->
    //    subsequent capture_snapshot & read_transaction succeed WITHOUT bricking CAS!
    fs::write(ws.join("a.txt"), b"GEN2-A").unwrap();
    fs::write(ws.join("b.txt"), b"GEN2-B").unwrap();
    let s_gen2 = cas.capture_snapshot("gen2", 1).unwrap();
    fs::write(ws.join("a.txt"), b"OLD-A").unwrap();
    fs::write(ws.join("b.txt"), b"OLD-B").unwrap();
    let _fc = arm_fault("tx_post_commit_cleanup", 2);
    cas.restore_full_snapshot(&s_gen2)
        .expect("Committed restore must return Ok even if cleanup fails");
    drop(_fc);
    assert!(cas_root.join(RESTORE_TX_JOURNAL_NAME).exists());
    assert_eq!(count_matching(&ws, ".heav3ns-cas-tmp-"), 1);
    // Legitimate user edit right after Ok return!
    fs::write(ws.join("a.txt"), b"USER-LEGITIMATE-POST-COMMIT-EDIT").unwrap();
    let _s_after_edit = cas
        .capture_snapshot("post-commit-edit", 2)
        .expect("MUST NOT brick on legitimate post-commit edit!");
    assert_eq!(
        fs::read(ws.join("a.txt")).unwrap(),
        b"USER-LEGITIMATE-POST-COMMIT-EDIT"
    );
    assert_eq!(count_matching(&ws, ".heav3ns-cas-tmp-"), 0);
    assert!(!cas_root.join(RESTORE_TX_JOURNAL_NAME).exists());

    // 3. MP5: Non-empty/untracked-child `dir -> file` conflict rollback preserves dir + tracked + ignored child!
    fs::write(ws.join("slot"), b"REGULAR-FILE-TARGET").unwrap();
    let s_slot_file = cas.capture_snapshot("slot-file", 3).unwrap();
    fs::remove_file(ws.join("slot")).unwrap();
    fs::create_dir_all(ws.join("slot/.build")).unwrap();
    fs::write(ws.join("slot/tracked.txt"), b"TRACKED-CHILD").unwrap();
    fs::write(ws.join("slot/.build/ignored.bin"), b"UNTRACKED-IGNORED").unwrap();
    let err = cas
        .restore_full_snapshot(&s_slot_file)
        .expect_err("dir containing untracked child must fail dir->file rename");
    assert!(err.contains("CAS_CONFINEMENT_RENAME_FAILED"), "got: {err}");
    assert_eq!(
        fs::read(ws.join("slot/tracked.txt")).unwrap(),
        b"TRACKED-CHILD",
        "rollback must restore tracked child"
    );
    assert_eq!(
        fs::read(ws.join("slot/.build/ignored.bin")).unwrap(),
        b"UNTRACKED-IGNORED",
        "untracked ignored child must remain intact"
    );
    assert_eq!(count_matching(&ws, ".heav3ns-cas-tmp-"), 0);

    let _ = fs::remove_dir_all(&base);
    let _ = fs::remove_dir_all(&cas_root);
}

#[test]
fn test_c010_exhaustive_recovery_interruption_all_6_boundaries_and_d1_sync() {
    let (base, ws, cas_root) = fresh_c010_ws("all-recovery-boundaries");
    let mut cas = WorkspaceSnapshotCas::open(&ws);
    let root_id = ConfinedWorkspaceDir::open(&ws).unwrap().root_id();

    // Boundary 1: Staged mid-cleanup (`tx_recovery_staged_step` hit=2) -> resumes & converges
    let stg1 = ".st1.heav3ns-cas-tmp-30-1-1";
    let stg2 = ".st2.heav3ns-cas-tmp-30-1-2";
    fs::write(ws.join(stg1), b"s1").unwrap();
    fs::write(ws.join(stg2), b"s2").unwrap();
    let j_staged = RestoreTxJournal {
        version: 2,
        tx_id: "r-staged".into(),
        workspace_root: ws.clone(),
        root_id,
        state: RestoreTxState::Staged,
        entries: vec![
            DestinationInventoryEntry {
                rel_path: "x1.txt".into(),
                expected_old_sha256: None,
                expected_old_size: None,
                expected_old_was_dir: false,
                target_sha256: Some(sha256_hex(b"s1")),
                target_size: Some(2),
                staged_tmp_rel: Some(stg1.into()),
                backup_tmp_rel: None,
            },
            DestinationInventoryEntry {
                rel_path: "x2.txt".into(),
                expected_old_sha256: None,
                expected_old_size: None,
                expected_old_was_dir: false,
                target_sha256: Some(sha256_hex(b"s2")),
                target_size: Some(2),
                staged_tmp_rel: Some(stg2.into()),
                backup_tmp_rel: None,
            },
        ],
        created_dirs: vec![],
    };
    persist_restore_tx_journal(&cas_root, &j_staged).unwrap();
    let _f = arm_fault("tx_recovery_staged_step", 2);
    assert!(cas
        .reconcile()
        .unwrap_err()
        .contains("tx_recovery_staged_step"));
    drop(_f);
    assert!(!ws.join(stg1).exists() && ws.join(stg2).exists());
    cas.reconcile().unwrap();
    assert_eq!(count_matching(&ws, ".heav3ns-cas-tmp-"), 0);

    // Boundaries 2, 3, 4, 5: file `a` -> `a/b/c.txt` + `a/b/d.txt` + `sub/z.txt` interrupted at:
    //   - `tx_recovery_rollback` (after RollingBack persisted, before Step 1)
    //   - `tx_recovery_step1` hit=2 (after 1st added file unlinked, before 2nd)
    //   - `tx_recovery_step2` hit=2 (after `rmdir("a/b")`, before `rmdir("a")`)
    //   - `tx_recovery_pre_sync` (AFTER all files/backups restored, BEFORE `sync_rel_dir` — D1 proof!)
    fs::create_dir_all(ws.join("a/b")).unwrap();
    fs::create_dir_all(ws.join("sub")).unwrap();
    fs::write(ws.join("a/b/c.txt"), b"NEW-C").unwrap();
    fs::write(ws.join("a/b/d.txt"), b"NEW-D").unwrap();
    fs::write(ws.join("sub/z.txt"), b"NEW-Z").unwrap();
    let bak_a = ".baka.heav3ns-cas-tmp-30-2-1";
    let bak_z = ".bakz.heav3ns-cas-tmp-30-2-2";
    fs::write(ws.join(bak_a), b"OLD-FILE-A").unwrap();
    fs::write(ws.join(bak_z), b"OLD-SUB-Z").unwrap();
    let j_deep = RestoreTxJournal {
        version: 2,
        tx_id: "r-deep".into(),
        workspace_root: ws.clone(),
        root_id,
        state: RestoreTxState::Publishing,
        entries: vec![
            DestinationInventoryEntry {
                rel_path: "a".into(),
                expected_old_sha256: Some(sha256_hex(b"OLD-FILE-A")),
                expected_old_size: Some(10),
                expected_old_was_dir: false,
                target_sha256: None,
                target_size: None,
                staged_tmp_rel: None,
                backup_tmp_rel: Some(bak_a.into()),
            },
            DestinationInventoryEntry {
                rel_path: "a/b/c.txt".into(),
                expected_old_sha256: None,
                expected_old_size: None,
                expected_old_was_dir: false,
                target_sha256: Some(sha256_hex(b"NEW-C")),
                target_size: Some(5),
                staged_tmp_rel: Some(".sc.heav3ns-cas-tmp-30-2-3".into()),
                backup_tmp_rel: None,
            },
            DestinationInventoryEntry {
                rel_path: "a/b/d.txt".into(),
                expected_old_sha256: None,
                expected_old_size: None,
                expected_old_was_dir: false,
                target_sha256: Some(sha256_hex(b"NEW-D")),
                target_size: Some(5),
                staged_tmp_rel: Some(".sd.heav3ns-cas-tmp-30-2-4".into()),
                backup_tmp_rel: None,
            },
            DestinationInventoryEntry {
                rel_path: "sub/z.txt".into(),
                expected_old_sha256: Some(sha256_hex(b"OLD-SUB-Z")),
                expected_old_size: Some(9),
                expected_old_was_dir: false,
                target_sha256: Some(sha256_hex(b"NEW-Z")),
                target_size: Some(5),
                staged_tmp_rel: Some(".sz.heav3ns-cas-tmp-30-2-5".into()),
                backup_tmp_rel: Some(bak_z.into()),
            },
        ],
        created_dirs: vec!["a".into(), "a/b".into()],
    };
    persist_restore_tx_journal(&cas_root, &j_deep).unwrap();
    for (pt, hit) in [
        ("tx_recovery_rollback", 1),
        ("tx_recovery_step1", 2),
        ("tx_recovery_step2", 2),
        ("tx_recovery_pre_sync", 1),
    ] {
        let _g = arm_fault(pt, hit);
        assert!(
            cas.reconcile().unwrap_err().contains(pt),
            "expected fault {pt}"
        );
    }
    // Right now ALL files are ALREADY restored in page cache, but `tx_recovery_pre_sync` blocked dir fsync!
    // D1 proof: resumed recovery MUST STILL call sync_rel_dir on "" + "sub" (dir_syncs >= 2) BEFORE unlinking journal!
    let before = cas_telemetry::snapshot();
    cas.reconcile().unwrap();
    let delta = cas_telemetry::delta(before, cas_telemetry::snapshot());
    assert!(
        delta.dir_syncs >= 3,
        "D1: resumed recovery must unconditionally fsync root + sub + cas_root, got {}",
        delta.dir_syncs
    );
    assert_eq!(fs::read(ws.join("a")).unwrap(), b"OLD-FILE-A");
    assert_eq!(fs::read(ws.join("sub/z.txt")).unwrap(), b"OLD-SUB-Z");
    assert_eq!(count_matching(&ws, ".heav3ns-cas-tmp-"), 0);
    assert_eq!(recover_restore_tx_journal(&cas_root, None).unwrap(), 0);

    // Boundary 6: Mid-Committed recovery (`tx_recovery_committed_step` hit=2) -> resumes & converges
    let cb1 = ".cb1.heav3ns-cas-tmp-30-3-1";
    let cb2 = ".cb2.heav3ns-cas-tmp-30-3-2";
    fs::write(ws.join(cb1), b"o1").unwrap();
    fs::write(ws.join(cb2), b"o2").unwrap();
    let j_comm = RestoreTxJournal {
        version: 2,
        tx_id: "r-comm".into(),
        workspace_root: ws.clone(),
        root_id,
        state: RestoreTxState::Committed,
        entries: vec![
            DestinationInventoryEntry {
                rel_path: "a".into(),
                expected_old_sha256: Some(sha256_hex(b"o1")),
                expected_old_size: Some(2),
                expected_old_was_dir: false,
                target_sha256: Some(sha256_hex(b"n1")),
                target_size: Some(2),
                staged_tmp_rel: Some(".cs1.heav3ns-cas-tmp-30-3-3".into()),
                backup_tmp_rel: Some(cb1.into()),
            },
            DestinationInventoryEntry {
                rel_path: "sub/z.txt".into(),
                expected_old_sha256: Some(sha256_hex(b"o2")),
                expected_old_size: Some(2),
                expected_old_was_dir: false,
                target_sha256: Some(sha256_hex(b"n2")),
                target_size: Some(2),
                staged_tmp_rel: Some(".cs2.heav3ns-cas-tmp-30-3-4".into()),
                backup_tmp_rel: Some(cb2.into()),
            },
        ],
        created_dirs: vec![],
    };
    persist_restore_tx_journal(&cas_root, &j_comm).unwrap();
    let _fc = arm_fault("tx_recovery_committed_step", 2);
    assert!(cas
        .reconcile()
        .unwrap_err()
        .contains("tx_recovery_committed_step"));
    drop(_fc);
    assert!(!ws.join(cb1).exists() && ws.join(cb2).exists());
    cas.reconcile().unwrap();
    assert_eq!(count_matching(&ws, ".heav3ns-cas-tmp-"), 0);

    // R1 proof: 3-level deep pruned-and-recreated rollback `p/q/r/deep.txt` interrupted at `tx_recovery_pre_sync` ->
    //           resumed Attempt 2 MUST unconditionally fsync ALL intermediate ancestors ("", "p", "p/q", "p/q/r") + cas_root (>= 5 dir_syncs)!
    let bak_deep = ".bakdeep.heav3ns-cas-tmp-30-4-1";
    fs::write(ws.join(bak_deep), b"OLD-DEEP-3LVL").unwrap();
    let j_r1 = RestoreTxJournal {
        version: 2,
        tx_id: "r-deep-3lvl".into(),
        workspace_root: ws.clone(),
        root_id,
        state: RestoreTxState::Publishing,
        entries: vec![DestinationInventoryEntry {
            rel_path: "p/q/r/deep.txt".into(),
            expected_old_sha256: Some(sha256_hex(b"OLD-DEEP-3LVL")),
            expected_old_size: Some(13),
            expected_old_was_dir: false,
            target_sha256: None,
            target_size: None,
            staged_tmp_rel: None,
            backup_tmp_rel: Some(bak_deep.into()),
        }],
        created_dirs: vec![],
    };
    persist_restore_tx_journal(&cas_root, &j_r1).unwrap();
    let _fr1 = arm_fault("tx_recovery_pre_sync", 1);
    assert!(cas
        .reconcile()
        .unwrap_err()
        .contains("tx_recovery_pre_sync"));
    drop(_fr1);
    assert_eq!(
        fs::read(ws.join("p/q/r/deep.txt")).unwrap(),
        b"OLD-DEEP-3LVL"
    );
    let before_r1 = cas_telemetry::snapshot();
    cas.reconcile().unwrap();
    let delta_r1 = cas_telemetry::delta(before_r1, cas_telemetry::snapshot());
    assert!(
        delta_r1.dir_syncs >= 5,
        "R1: resumed recovery must sync '', 'p', 'p/q', 'p/q/r' + cas_root, got {}",
        delta_r1.dir_syncs
    );

    let _ = fs::remove_dir_all(&base);
    let _ = fs::remove_dir_all(&cas_root);
}

#[test]
fn subprocess_c010_worker_entry() {
    let Ok(mode) = std::env::var("HEAV3NS_C010_MODE") else {
        return;
    };
    let ws = PathBuf::from(std::env::var("HEAV3NS_C010_WS").unwrap());
    match mode.as_str() {
        "restore" => {
            let snap_id = std::env::var("HEAV3NS_C010_SNAP_ID").unwrap();
            let mut cas = WorkspaceSnapshotCas::open(&ws);
            let _ = cas.restore_full_snapshot(&snap_id);
        }
        "preopened_reader_race" => {
            // MP1 fix: open WorkspaceSnapshotCas BEFORE the writer crashes, wait on GO barrier,
            // then call `read_transaction()` while `.restore.staging.json` is genuinely on disk!
            let go_file = PathBuf::from(std::env::var("HEAV3NS_C010_GO_FILE").unwrap());
            let cas = WorkspaceSnapshotCas::open(&ws);
            println!("READER_PREOPENED");
            let _ = std::io::Write::flush(&mut std::io::stdout());
            while !go_file.exists() {
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            let (a, b) = cas
                .read_transaction(|c| {
                    Ok((
                        String::from_utf8_lossy(
                            &c.read_regular_file_bounded("alpha.txt", 1024)?
                                .unwrap_or_default(),
                        )
                        .into_owned(),
                        String::from_utf8_lossy(
                            &c.read_regular_file_bounded("beta.txt", 1024)?
                                .unwrap_or_default(),
                        )
                        .into_owned(),
                    ))
                })
                .unwrap();
            println!("READ_PAIR:{a}|{b}");
        }
        _ => panic!("unknown C010 mode: {mode}"),
    }
}

#[test]
fn test_c010_compound_sigkill_exact_budget_and_real_mp1_lock_upgrade() {
    let (base, ws, cas_root) = fresh_c010_ws("compound-sigkill");
    let exe = std::env::current_exe().unwrap();

    fs::write(ws.join("alpha.txt"), b"GEN2-ALPHA").unwrap();
    fs::write(ws.join("beta.txt"), b"GEN2-BETA").unwrap();
    let mut cas = WorkspaceSnapshotCas::open(&ws);
    let s_target = cas.capture_snapshot("gen2", 0).unwrap();

    // 1. Compound crash boundary: SIGKILL inside `capture_pre_snapshot` (`stage_write_comp`) while
    //    workspace already has Staged restore temps AND CAS has `blobs/ingest.tmp.*`!
    fs::write(ws.join("alpha.txt"), "GEN1-LARGE-ALPHA\n".repeat(6000)).unwrap();
    fs::write(ws.join("beta.txt"), b"GEN1-BETA").unwrap();
    let mut child1 = Command::new(&exe)
        .args([
            "--exact",
            "core::cas_persistence_proof_tests::subprocess_c010_worker_entry",
            "--nocapture",
        ])
        .env("HEAV3NS_C010_MODE", "restore")
        .env("HEAV3NS_C010_WS", &ws)
        .env("HEAV3NS_C010_SNAP_ID", &s_target)
        .env("HEAV3NS_CAS_PAUSE_AT", "stage_write_comp")
        .env("HEAV3NS_CAS_PAUSE_HIT", "2")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut r1 = BufReader::new(child1.stdout.take().unwrap());
    let mut line = String::new();
    loop {
        line.clear();
        assert!(r1.read_line(&mut line).unwrap() > 0);
        if line.trim() == "CAS_PAUSED:stage_write_comp" {
            break;
        }
    }
    child1.kill().unwrap();
    assert!(!child1.wait().unwrap().success());
    assert!(count_matching(&ws, ".heav3ns-cas-tmp-") >= 2);
    assert!(count_matching(&cas_root.join("blobs"), ".tmp.") >= 1);
    assert!(cas_root.join(RESTORE_TX_JOURNAL_NAME).exists());

    cas.reconcile().unwrap();
    assert_eq!(count_matching(&ws, ".heav3ns-cas-tmp-"), 0);
    assert_eq!(count_matching(&cas_root.join("blobs"), ".tmp."), 0);
    assert!(!cas_root.join(RESTORE_TX_JOURNAL_NAME).exists());
    // MP3 fix: assert exact byte-for-byte parity between `committed_cas_bytes_locked` and independent disk sum!
    let lock = acquire_cas_lock(&cas_root).unwrap();
    let accounted = committed_cas_bytes_locked(&cas_root, &lock);
    drop(lock);
    let exact_disk = actual_cas_disk_bytes(&cas_root);
    assert_eq!(
        accounted, exact_disk,
        "committed_cas_bytes_locked must equal exact disk bytes"
    );

    // 2. Real OS SIGKILL mid-post-commit cleanup (`tx_post_commit_cleanup` hit=2) -> rolls FORWARD cleanly!
    fs::write(ws.join("alpha.txt"), b"OLD-BEFORE-COMMIT").unwrap();
    fs::write(ws.join("beta.txt"), b"OLD-BETA-COMMIT").unwrap();
    let mut child2 = Command::new(&exe)
        .args([
            "--exact",
            "core::cas_persistence_proof_tests::subprocess_c010_worker_entry",
            "--nocapture",
        ])
        .env("HEAV3NS_C010_MODE", "restore")
        .env("HEAV3NS_C010_WS", &ws)
        .env("HEAV3NS_C010_SNAP_ID", &s_target)
        .env("HEAV3NS_CAS_PAUSE_AT", "tx_post_commit_cleanup")
        .env("HEAV3NS_CAS_PAUSE_HIT", "2")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut r2 = BufReader::new(child2.stdout.take().unwrap());
    loop {
        line.clear();
        assert!(r2.read_line(&mut line).unwrap() > 0);
        if line.trim() == "CAS_PAUSED:tx_post_commit_cleanup" {
            break;
        }
    }
    child2.kill().unwrap();
    assert!(!child2.wait().unwrap().success());
    assert_eq!(count_matching(&ws, ".heav3ns-cas-tmp-"), 1);
    assert!(cas_root.join(RESTORE_TX_JOURNAL_NAME).exists());
    cas.reconcile().unwrap();
    assert_eq!(count_matching(&ws, ".heav3ns-cas-tmp-"), 0);
    assert_eq!(fs::read(ws.join("alpha.txt")).unwrap(), b"GEN2-ALPHA");
    assert_eq!(fs::read(ws.join("beta.txt")).unwrap(), b"GEN2-BETA");

    // 3. MP1 fix: PRE-OPEN 4 OS reader processes BEFORE writer crashes so `.restore.staging.json` is
    //    genuinely present when all 4 simultaneously enter `acquire_clean_shared_lock` (`LOCK_SH -> drop -> LOCK_EX -> recover -> LOCK_SH`)!
    fs::write(ws.join("alpha.txt"), b"GEN1-RACE-A").unwrap();
    fs::write(ws.join("beta.txt"), b"GEN1-RACE-B").unwrap();
    let go_file = base.join("go_readers");
    let mut preopened_readers = Vec::new();
    for _ in 0..4 {
        let mut p = Command::new(&exe)
            .args([
                "--exact",
                "core::cas_persistence_proof_tests::subprocess_c010_worker_entry",
                "--nocapture",
            ])
            .env("HEAV3NS_C010_MODE", "preopened_reader_race")
            .env("HEAV3NS_C010_WS", &ws)
            .env("HEAV3NS_C010_GO_FILE", &go_file)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut pr = BufReader::new(p.stdout.take().unwrap());
        loop {
            line.clear();
            assert!(pr.read_line(&mut line).unwrap() > 0);
            if line.trim() == "READER_PREOPENED" {
                break;
            }
        }
        preopened_readers.push((p, pr));
    }

    // Now spawn writer and SIGKILL mid-cutover (`restore_rename` hit=2)!
    let mut child3 = Command::new(&exe)
        .args([
            "--exact",
            "core::cas_persistence_proof_tests::subprocess_c010_worker_entry",
            "--nocapture",
        ])
        .env("HEAV3NS_C010_MODE", "restore")
        .env("HEAV3NS_C010_WS", &ws)
        .env("HEAV3NS_C010_SNAP_ID", &s_target)
        .env("HEAV3NS_CAS_PAUSE_AT", "restore_rename")
        .env("HEAV3NS_CAS_PAUSE_HIT", "2")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut r3 = BufReader::new(child3.stdout.take().unwrap());
    loop {
        line.clear();
        assert!(r3.read_line(&mut line).unwrap() > 0);
        if line.trim() == "CAS_PAUSED:restore_rename" {
            break;
        }
    }
    child3.kill().unwrap();
    assert!(!child3.wait().unwrap().success());
    assert!(
        cas_root.join(RESTORE_TX_JOURNAL_NAME).exists(),
        "journal MUST exist when readers race"
    );
    assert_eq!(fs::read(ws.join("alpha.txt")).unwrap(), b"GEN2-ALPHA");
    assert_eq!(fs::read(ws.join("beta.txt")).unwrap(), b"GEN1-RACE-B");

    // Release all 4 pre-opened readers simultaneously!
    fs::write(&go_file, b"GO").unwrap();
    for (mut p, mut pr) in preopened_readers {
        let mut out = String::new();
        std::io::Read::read_to_string(&mut pr, &mut out).unwrap();
        assert!(
            p.wait().unwrap().success(),
            "preopened reader must not deadlock or fail"
        );
        assert!(
            out.contains("READ_PAIR:GEN1-RACE-A|GEN1-RACE-B"),
            "reader saw: {out}"
        );
    }
    assert_eq!(count_matching(&ws, ".heav3ns-cas-tmp-"), 0);
    assert!(!cas_root.join(RESTORE_TX_JOURNAL_NAME).exists());

    let _ = fs::remove_dir_all(&base);
    let _ = fs::remove_dir_all(&cas_root);
}
