// [LAYER: CORE]
use crate::domain::interfaces::IWorkspaceSnapshotCas;
use crate::infrastructure::workspace_cas::WorkspaceSnapshotCas;
use crate::infrastructure::workspace_cas_storage::{acquire_cas_lock, acquire_cas_shared_lock};
use crate::infrastructure::workspace_cas_tx::fault_injection::{arm_fault, arm_hook};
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

fn fresh_c009_ws(tag: &str) -> (PathBuf, PathBuf, PathBuf) {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let id = SEQ.fetch_add(1, Ordering::Relaxed);
    let base = std::env::temp_dir().join(format!("heav3ns-c009-{tag}-{}-{id}", std::process::id()));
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

fn count_ws_temps(dir: &Path) -> usize {
    fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .filter(|e| {
                    e.file_name()
                        .to_string_lossy()
                        .contains(".heav3ns-cas-tmp-")
                })
                .count()
        })
        .unwrap_or(0)
}

#[test]
fn test_c009_namespace_confinement_adversarial_attacks() {
    let (base, ws, cas_root) = fresh_c009_ws("confinement");
    let outside = base.join("outside_secret");
    fs::create_dir_all(&outside).unwrap();
    let outside_secret = outside.join("secret.txt");
    fs::write(&outside_secret, b"OUTSIDE-UNTOUCHABLE-SECRET").unwrap();

    // 1. Path traversal / NUL / absolute / backslash / empty path rejection
    for bad in [
        "",
        "/",
        "/etc/passwd",
        "../escape",
        "a/../b",
        "a/./b",
        "a//b",
        "a\\b",
        "a\0b",
        ".",
    ] {
        assert!(
            ConfinedWorkspaceDir::parse_rel_components(bad)
                .unwrap_err()
                .contains("CAS_CONFINEMENT_INVALID_PATH"),
            "must reject invalid relative path '{bad}'"
        );
    }

    fs::create_dir_all(ws.join("sub")).unwrap();
    fs::create_dir_all(ws.join("deep/mid")).unwrap();
    fs::write(ws.join("sub/target.txt"), b"gen1-sub").unwrap();
    fs::write(ws.join("deep/mid/leaf.txt"), b"gen1-deep").unwrap();
    fs::write(ws.join("leaf.txt"), b"gen1-leaf").unwrap();
    let mut cas = WorkspaceSnapshotCas::open(&ws);
    let s1 = cas.capture_snapshot("gen1", 0).unwrap();

    fs::write(ws.join("sub/target.txt"), b"gen2-sub").unwrap();
    fs::write(ws.join("deep/mid/leaf.txt"), b"gen2-deep").unwrap();
    fs::write(ws.join("leaf.txt"), b"gen2-leaf").unwrap();

    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;

        // 2. Attack A: Replace validated parent dir `sub/` with symlink to `outside` right before conflict check
        let ws_a = ws.clone();
        let out_a = outside.clone();
        let _h1 = arm_hook("tx_before_conflict_check", 1, move || {
            fs::remove_dir_all(ws_a.join("sub")).unwrap();
            symlink(&out_a, ws_a.join("sub")).unwrap();
        });
        let err_a = cas
            .restore_full_snapshot(&s1)
            .expect_err("must reject parent symlink swap");
        drop(_h1);
        assert!(err_a.contains("CAS_CONFINEMENT_SYMLINK"), "got: {err_a}");
        assert_eq!(
            fs::read(&outside_secret).unwrap(),
            b"OUTSIDE-UNTOUCHABLE-SECRET"
        );
        assert!(
            !outside.join("target.txt").exists(),
            "must never write outside workspace"
        );
        assert_eq!(count_ws_temps(&ws), 0);
        // Restore real directory `sub`
        fs::remove_file(ws.join("sub")).unwrap();
        fs::create_dir_all(ws.join("sub")).unwrap();
        fs::write(ws.join("sub/target.txt"), b"gen2-sub").unwrap();

        // 3. Attack B: Replace intermediate component `deep/mid` with symlink to `outside` RIGHT BEFORE renameat!
        let ws_b = ws.clone();
        let out_b = outside.clone();
        let _h2 = arm_hook("restore_rename", 1, move || {
            let _ = fs::remove_dir_all(ws_b.join("deep/mid"));
            let _ = symlink(&out_b, ws_b.join("deep/mid"));
        });
        let err_b = cas
            .restore_full_snapshot(&s1)
            .expect_err("must reject intermediate symlink swap at rename");
        drop(_h2);
        assert!(err_b.contains("CAS_CONFINEMENT_SYMLINK"), "got: {err_b}");
        assert_eq!(
            fs::read(&outside_secret).unwrap(),
            b"OUTSIDE-UNTOUCHABLE-SECRET"
        );
        assert!(
            !outside.join("leaf.txt").exists(),
            "must never publish into symlinked outside dir"
        );
        // Clean up attacker symlink and verify recovery/state
        fs::remove_file(ws.join("deep/mid")).unwrap();
        fs::create_dir_all(ws.join("deep/mid")).unwrap();
        fs::write(ws.join("deep/mid/leaf.txt"), b"gen2-deep").unwrap();
        cas.reconcile().unwrap();

        // 4. Attack C: Replace destination leaf with symlink to `outside/secret.txt` right before conflict check
        let ws_c = ws.clone();
        let sec_c = outside_secret.clone();
        let _h3 = arm_hook("tx_before_conflict_check", 1, move || {
            fs::remove_file(ws_c.join("leaf.txt")).unwrap();
            symlink(&sec_c, ws_c.join("leaf.txt")).unwrap();
        });
        let err_c = cas
            .restore_full_snapshot(&s1)
            .expect_err("must reject leaf symlink substitution");
        drop(_h3);
        assert!(
            err_c.contains("CAS_WORKSPACE_CONFLICT") || err_c.contains("CAS_CONFINEMENT_SYMLINK"),
            "got: {err_c}"
        );
        assert_eq!(
            fs::read(&outside_secret).unwrap(),
            b"OUTSIDE-UNTOUCHABLE-SECRET"
        );
        fs::remove_file(ws.join("leaf.txt")).unwrap();
        fs::write(ws.join("leaf.txt"), b"gen2-leaf").unwrap();

        // 5. Attack D: Workspace root directory swap right before conflict check -> CAS_WORKSPACE_IDENTITY_CHANGED
        let ws_d = ws.clone();
        let ws_swapped = base.join("ws_swapped_away");
        let ws_swapped_clone = ws_swapped.clone();
        let _h4 = arm_hook("tx_before_conflict_check", 1, move || {
            fs::rename(&ws_d, &ws_swapped_clone).unwrap();
            fs::create_dir_all(&ws_d).unwrap();
        });
        let err_d = cas
            .restore_full_snapshot(&s1)
            .expect_err("must reject workspace root swap");
        drop(_h4);
        assert!(
            err_d.contains("CAS_WORKSPACE_IDENTITY_CHANGED"),
            "got: {err_d}"
        );
        fs::remove_dir_all(&ws).unwrap();
        fs::rename(&ws_swapped, &ws).unwrap();

        // 6. Attack E: Descriptor-confined capture walker MUST skip symlinked directory & leaf (zero outside capture!)
        fs::remove_dir_all(ws.join("sub")).unwrap();
        symlink(&outside, ws.join("sub")).unwrap();
        let s_confined = cas.capture_snapshot("confined-walk-attack", 50).unwrap();
        let snap_manifest = cas.snapshots().iter().find(|s| s.id == s_confined).unwrap();
        assert!(
            !snap_manifest.files.keys().any(|k| k.contains("secret.txt")),
            "walker must NEVER capture through symlinked dir"
        );
        fs::remove_file(ws.join("sub")).unwrap();
        fs::create_dir_all(ws.join("sub")).unwrap();
        fs::write(ws.join("sub/target.txt"), b"gen2-sub").unwrap();
    }

    // Clean restore succeeds after all attacks are cleared
    cas.restore_full_snapshot(&s1).unwrap();
    assert_eq!(fs::read(ws.join("sub/target.txt")).unwrap(), b"gen1-sub");
    assert_eq!(
        fs::read(ws.join("deep/mid/leaf.txt")).unwrap(),
        b"gen1-deep"
    );
    assert_eq!(fs::read(ws.join("leaf.txt")).unwrap(), b"gen1-leaf");
    assert_eq!(count_ws_temps(&ws), 0);

    // 7. Regression: repeated `walk_regular_files_confined` on the SAME handle must NOT suffer dup-offset EOF,
    //    and 300 sibling subdirs (> macOS default RLIMIT_NOFILE=256) must NOT suffer EMFILE omission!
    let wide_ws = base.join("wide_ws");
    fs::create_dir_all(&wide_ws).unwrap();
    for i in 0..300usize {
        let d = wide_ws.join(format!("d_{i:03}"));
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("f.txt"), b"ok").unwrap();
    }
    let wide_confined = ConfinedWorkspaceDir::open(&wide_ws).unwrap();
    let w1 = wide_confined
        .walk_regular_files_confined(14, 10_000, 1024 * 1024, &|_| false, &|_| false)
        .unwrap();
    let w2 = wide_confined
        .walk_regular_files_confined(14, 10_000, 1024 * 1024, &|_| false, &|_| false)
        .unwrap();
    assert_eq!(
        w1.len(),
        300,
        "all 300 sibling subdirs must be walked without EMFILE"
    );
    assert_eq!(
        w1, w2,
        "repeated walk on same ConfinedWorkspaceDir must return identical results"
    );

    let _ = fs::remove_dir_all(&base);
    let _ = fs::remove_dir_all(&cas_root);
}

#[test]
fn test_c009_destination_conflict_detection_abort_without_mutation() {
    let (base, ws, cas_root) = fresh_c009_ws("conflict");
    fs::write(ws.join("a.txt"), b"snap-a").unwrap();
    fs::write(ws.join("b.txt"), b"snap-b").unwrap();
    let mut cas = WorkspaceSnapshotCas::open(&ws);
    let s0 = cas.capture_snapshot("s0", 0).unwrap();

    // Case 1: External modification of existing file between inventory & publication
    fs::write(ws.join("a.txt"), b"live-a").unwrap();
    fs::write(ws.join("b.txt"), b"live-b").unwrap();
    let ws1 = ws.clone();
    let _h1 = arm_hook("tx_before_conflict_check", 1, move || {
        fs::write(ws1.join("a.txt"), b"EXTERNAL-CONCURRENT-EDIT").unwrap();
    });
    let err1 = cas
        .restore_full_snapshot(&s0)
        .expect_err("must detect concurrent modification");
    drop(_h1);
    assert!(err1.contains("CAS_WORKSPACE_CONFLICT"), "got: {err1}");
    assert_eq!(
        fs::read(ws.join("a.txt")).unwrap(),
        b"EXTERNAL-CONCURRENT-EDIT",
        "must abort without overwriting external edit"
    );
    assert_eq!(
        fs::read(ws.join("b.txt")).unwrap(),
        b"live-b",
        "must abort without mutating sibling file"
    );
    assert_eq!(count_ws_temps(&ws), 0);
    assert!(!cas_root.join(RESTORE_TX_JOURNAL_NAME).exists());

    // Case 2: External creation of an absent destination between inventory & publication
    fs::remove_file(ws.join("a.txt")).unwrap();
    let ws2 = ws.clone();
    let _h2 = arm_hook("tx_before_conflict_check", 1, move || {
        fs::write(ws2.join("a.txt"), b"EXTERNALLY-CREATED").unwrap();
    });
    let err2 = cas
        .restore_full_snapshot(&s0)
        .expect_err("must detect external file creation");
    drop(_h2);
    assert!(err2.contains("CAS_WORKSPACE_CONFLICT"), "got: {err2}");
    assert_eq!(fs::read(ws.join("a.txt")).unwrap(), b"EXTERNALLY-CREATED");
    assert_eq!(fs::read(ws.join("b.txt")).unwrap(), b"live-b");
    assert_eq!(count_ws_temps(&ws), 0);

    // Case 3: External deletion of existing file between inventory & publication
    let ws3 = ws.clone();
    let _h3 = arm_hook("tx_before_conflict_check", 1, move || {
        fs::remove_file(ws3.join("b.txt")).unwrap();
    });
    let err3 = cas
        .restore_full_snapshot(&s0)
        .expect_err("must detect external deletion");
    drop(_h3);
    assert!(err3.contains("CAS_WORKSPACE_CONFLICT"), "got: {err3}");
    assert!(!ws.join("b.txt").exists());
    assert_eq!(count_ws_temps(&ws), 0);

    // Case 4: Non-force undo_turn_changes rejects concurrent external edit without clobbering
    fs::write(ws.join("a.txt"), b"post-turn-a").unwrap();
    fs::write(ws.join("b.txt"), b"post-turn-b").unwrap();
    let s1 = cas.capture_snapshot("s1", 1).unwrap();
    let ws4 = ws.clone();
    let _h4 = arm_hook("tx_before_conflict_check", 1, move || {
        fs::write(ws4.join("a.txt"), b"CONCURRENT-UNDO-EDIT").unwrap();
    });
    let err4 = cas
        .undo_turn_changes(&s0, &s1, false)
        .expect_err("non-force undo must reject concurrent edit");
    drop(_h4);
    assert!(
        err4.contains("CAS_WORKSPACE_CONFLICT") || err4.contains("WouldBlock"),
        "got: {err4}"
    );
    assert_eq!(fs::read(ws.join("a.txt")).unwrap(), b"CONCURRENT-UNDO-EDIT");
    assert_eq!(count_ws_temps(&ws), 0);

    let _ = fs::remove_dir_all(&base);
    let _ = fs::remove_dir_all(&cas_root);
}

#[test]
fn test_c009_journal_fsm_corruption_and_idempotent_recovery() {
    let (base, ws, cas_root) = fresh_c009_ws("fsm-corrupt");
    fs::write(ws.join("f1.txt"), b"old-f1").unwrap();
    fs::write(ws.join("f2.txt"), b"old-f2").unwrap();
    let mut cas = WorkspaceSnapshotCas::open(&ws);
    let s0 = cas.capture_snapshot("s0", 0).unwrap();
    let root_id = ConfinedWorkspaceDir::open(&ws).unwrap().root_id();

    // 1. Corrupted / truncated journal MUST fail closed across EVERY entrypoint without deleting journal!
    let jpath = cas_root.join(RESTORE_TX_JOURNAL_NAME);
    fs::write(&jpath, b"{ \"version\": 2, \"state\": \"Publi").unwrap();
    assert!(cas.reconcile().unwrap_err().contains("CAS_JOURNAL_CORRUPT"));
    assert!(cas
        .restore_full_snapshot(&s0)
        .unwrap_err()
        .contains("CAS_JOURNAL_CORRUPT"));
    assert!(cas
        .capture_snapshot("blocked", 1)
        .unwrap_err()
        .contains("CAS_JOURNAL_CORRUPT"));
    assert!(cas
        .read_transaction(|_| Ok(()))
        .unwrap_err()
        .contains("CAS_JOURNAL_CORRUPT"));
    assert!(
        jpath.exists(),
        "corrupted journal must NEVER be silently deleted"
    );

    // 2. Unsupported journal version fails closed
    fs::write(&jpath, r#"{"version":99,"tx_id":"x","workspace_root":"/tmp","root_id":{"dev":1,"ino":1},"state":"Staged","entries":[]}"#).unwrap();
    assert!(cas.reconcile().unwrap_err().contains("CAS_JOURNAL_CORRUPT"));
    fs::remove_file(&jpath).unwrap();

    // 3. Mid-rollback interruption (crash AFTER 1st backup is restored, BEFORE 2nd backup!) + idempotent resume
    let old1 = b"old-f1";
    let old2 = b"old-f2";
    let new1 = b"new-f1-partial";
    let new2 = b"new-f2-partial";
    let bak1 = ".bak1.heav3ns-cas-tmp-1-1-1";
    let bak2 = ".bak2.heav3ns-cas-tmp-1-1-2";
    fs::write(ws.join(bak1), old1).unwrap();
    fs::write(ws.join(bak2), old2).unwrap();
    fs::write(ws.join("f1.txt"), new1).unwrap();
    fs::write(ws.join("f2.txt"), new2).unwrap();
    let pub_journal = RestoreTxJournal {
        version: RESTORE_TX_JOURNAL_VERSION,
        tx_id: "rtx-mid-rollback".to_string(),
        workspace_root: ws.clone(),
        root_id,
        state: RestoreTxState::Publishing,
        entries: vec![
            DestinationInventoryEntry {
                rel_path: "f1.txt".to_string(),
                expected_old_sha256: Some(sha256_hex(old1)),
                expected_old_size: Some(old1.len() as u64),
                expected_old_was_dir: false,
                target_sha256: Some(sha256_hex(new1)),
                target_size: Some(new1.len() as u64),
                staged_tmp_rel: Some(".stg1.heav3ns-cas-tmp-1-1-10".to_string()),
                backup_tmp_rel: Some(bak1.to_string()),
            },
            DestinationInventoryEntry {
                rel_path: "f2.txt".to_string(),
                expected_old_sha256: Some(sha256_hex(old2)),
                expected_old_size: Some(old2.len() as u64),
                expected_old_was_dir: false,
                target_sha256: Some(sha256_hex(new2)),
                target_size: Some(new2.len() as u64),
                staged_tmp_rel: Some(".stg2.heav3ns-cas-tmp-1-1-11".to_string()),
                backup_tmp_rel: Some(bak2.to_string()),
            },
        ],
        created_dirs: Vec::new(),
    };
    persist_restore_tx_journal(&cas_root, &pub_journal).unwrap();
    // Fault on hit=2 of `tx_recovery_rollback_step`: f2.txt (iterated first in rev) is ALREADY restored, f1.txt NOT YET!
    let _f = arm_fault("tx_recovery_rollback_step", 2);
    assert!(cas
        .reconcile()
        .unwrap_err()
        .contains("tx_recovery_rollback_step"));
    drop(_f);
    assert!(
        jpath.exists(),
        "journal must remain in RollingBack state after mid-rollback crash"
    );
    assert_eq!(
        fs::read(ws.join("f2.txt")).unwrap(),
        old2,
        "f2 must already be restored before hit=2"
    );
    assert!(
        !ws.join(bak2).exists(),
        "bak2 must already be consumed before hit=2"
    );
    assert_eq!(
        fs::read(ws.join("f1.txt")).unwrap(),
        new1,
        "f1 must still await recovery"
    );
    // Second recovery resumes cleanly, verifies Absent bak2 -> f2 == old2, and restores bak1 -> f1!
    cas.reconcile().unwrap();
    assert_eq!(fs::read(ws.join("f1.txt")).unwrap(), old1);
    assert_eq!(fs::read(ws.join("f2.txt")).unwrap(), old2);
    assert_eq!(count_ws_temps(&ws), 0);
    assert!(!jpath.exists());
    assert_eq!(recover_restore_tx_journal(&cas_root, None).unwrap(), 0);

    // 4. Corrupted backup during recovery fails closed WITHOUT destroying existing f1.txt!
    let bad_bak = ".badbak.heav3ns-cas-tmp-1-1-3";
    fs::write(ws.join(bad_bak), b"TAMPERED-BACKUP-BYTES").unwrap();
    fs::write(ws.join("f1.txt"), new1).unwrap();
    let bad_j = RestoreTxJournal {
        version: RESTORE_TX_JOURNAL_VERSION,
        tx_id: "rtx-bad-bak".to_string(),
        workspace_root: ws.clone(),
        root_id,
        state: RestoreTxState::Publishing,
        entries: vec![DestinationInventoryEntry {
            rel_path: "f1.txt".to_string(),
            expected_old_sha256: Some(sha256_hex(old1)),
            expected_old_size: Some(old1.len() as u64),
            expected_old_was_dir: false,
            target_sha256: Some(sha256_hex(new1)),
            target_size: Some(new1.len() as u64),
            staged_tmp_rel: Some(".stg3.heav3ns-cas-tmp-1-1-12".to_string()),
            backup_tmp_rel: Some(bad_bak.to_string()),
        }],
        created_dirs: Vec::new(),
    };
    persist_restore_tx_journal(&cas_root, &bad_j).unwrap();
    assert!(cas
        .reconcile()
        .unwrap_err()
        .contains("CAS_RECOVERY_BACKUP_CORRUPT"));
    assert_eq!(
        fs::read(ws.join("f1.txt")).unwrap(),
        new1,
        "must NOT destructively unlink f1 when backup is corrupt"
    );
    fs::remove_file(ws.join(bad_bak)).unwrap();

    // 5. Missing backup during recovery fails closed with CAS_RECOVERY_BACKUP_MISSING
    fs::write(ws.join("f1.txt"), new1).unwrap();
    assert!(cas
        .reconcile()
        .unwrap_err()
        .contains("CAS_RECOVERY_BACKUP_MISSING"));
    fs::remove_file(&jpath).unwrap();

    // 6. Committed journal cleans up backups cleanly even after a legitimate post-commit user edit
    //    (Committed is the linearization point; backups are strictly garbage and must NEVER brick the workspace!)
    let c_bak = ".cbak.heav3ns-cas-tmp-1-1-4";
    fs::write(ws.join(c_bak), old1).unwrap();
    let mut c_j = bad_j;
    c_j.state = RestoreTxState::Committed;
    c_j.entries[0].backup_tmp_rel = Some(c_bak.to_string());
    persist_restore_tx_journal(&cas_root, &c_j).unwrap();
    fs::write(ws.join("f1.txt"), b"POST-COMMIT-USER-EDIT").unwrap();
    cas.reconcile().unwrap();
    assert_eq!(
        fs::read(ws.join("f1.txt")).unwrap(),
        b"POST-COMMIT-USER-EDIT"
    );
    assert!(!ws.join(c_bak).exists());
    assert!(!jpath.exists());

    let _ = fs::remove_dir_all(&base);
    let _ = fs::remove_dir_all(&cas_root);
}

#[test]
fn subprocess_c009_worker_entry() {
    let Ok(mode) = std::env::var("HEAV3NS_C009_MODE") else {
        return;
    };
    let ws = PathBuf::from(std::env::var("HEAV3NS_C009_WS").unwrap());
    match mode.as_str() {
        "restore" => {
            let snap_id = std::env::var("HEAV3NS_C009_SNAP_ID").unwrap();
            let mut cas = WorkspaceSnapshotCas::open(&ws);
            let _ = cas.restore_full_snapshot(&snap_id);
        }
        "undo" => {
            let s1 = std::env::var("HEAV3NS_C009_S1").unwrap();
            let s2 = std::env::var("HEAV3NS_C009_S2").unwrap();
            let mut cas = WorkspaceSnapshotCas::open(&ws);
            let _ = cas.undo_turn_changes(&s1, &s2, true);
        }
        "reader_uncooperative" | "reader_cooperating" => {
            let stop_file = PathBuf::from(std::env::var("HEAV3NS_C009_STOP_FILE").unwrap());
            let cas = WorkspaceSnapshotCas::open(&ws);
            let mut total = 0u64;
            let mut gen1 = 0u64;
            let mut gen2 = 0u64;
            let mut mixed = 0u64;
            let mut errs = 0u64;
            println!("READER_READY");
            let _ = std::io::Write::flush(&mut std::io::stdout());
            while !stop_file.exists() {
                let pair = if mode == "reader_uncooperative" {
                    let a = fs::read(ws.join("a_gen.txt")).ok();
                    let z = fs::read(ws.join("z_gen.txt")).ok();
                    match (a, z) {
                        (Some(a), Some(z)) => Ok((a, z)),
                        _ => Err(()),
                    }
                } else {
                    cas.read_transaction(|c| {
                        let a = c
                            .read_regular_file_bounded("a_gen.txt", 1024)?
                            .unwrap_or_default();
                        let z = c
                            .read_regular_file_bounded("z_gen.txt", 1024)?
                            .unwrap_or_default();
                        Ok((a, z))
                    })
                    .map_err(|_| ())
                };
                match pair {
                    Ok((a, z)) => {
                        total += 1;
                        if a == b"GEN1" && z == b"GEN1" {
                            gen1 += 1;
                        } else if a == b"GEN2" && z == b"GEN2" {
                            gen2 += 1;
                        } else {
                            mixed += 1;
                        }
                    }
                    Err(_) => errs += 1,
                }
            }
            println!("STATS:{total}:{gen1}:{gen2}:{mixed}:{errs}");
        }
        "hold_lock_ex" | "hold_lock_sh" => {
            let cas = WorkspaceSnapshotCas::open(&ws);
            let _guard_ex;
            let _guard_sh;
            if mode == "hold_lock_ex" {
                _guard_ex = acquire_cas_lock(cas.cas_root()).unwrap();
            } else {
                _guard_sh = acquire_cas_shared_lock(cas.cas_root()).unwrap();
            }
            println!("LOCK_HELD");
            let _ = std::io::Write::flush(&mut std::io::stdout());
            std::thread::sleep(std::time::Duration::from_secs(60));
        }
        "schedule_worker" => {
            let role = std::env::var("HEAV3NS_C009_ROLE").unwrap();
            let s1 = std::env::var("HEAV3NS_C009_S1").unwrap();
            let s2 = std::env::var("HEAV3NS_C009_S2").unwrap();
            let mut cas = WorkspaceSnapshotCas::open(&ws);
            let mut succeeded = 0usize;
            for i in 0..4u64 {
                let res = match role.as_str() {
                    "capture" => cas
                        .capture_snapshot(&format!("cap-{i}"), i + 10)
                        .map(|_| ()),
                    "restore" => cas
                        .restore_full_snapshot(if i % 2 == 0 { &s1 } else { &s2 })
                        .map(|_| ()),
                    "undo" => cas.undo_turn_changes(&s1, &s2, true).map(|_| ()),
                    _ => Ok(()),
                };
                match res {
                    Ok(()) => succeeded += 1,
                    Err(e) => assert!(
                        e.contains("CAS_WORKSPACE_CONFLICT") || e.contains("CAS_SOURCE_MUTATED"),
                        "unexpected schedule error in role '{role}': {e}"
                    ),
                }
            }
            assert!(
                succeeded >= 1,
                "role '{role}' must complete at least 1 operation successfully"
            );
        }
        _ => panic!("unknown C009 mode: {mode}"),
    }
}

#[test]
fn test_c009_real_subprocess_sigkill_every_fsm_state() {
    let (base, ws, cas_root) = fresh_c009_ws("sigkill-fsm");
    let exe = std::env::current_exe().unwrap();

    // Create target snapshot S_TARGET (Gen 2: alpha=NEW, beta=NEW, gamma=NEW; no extra.txt)
    fs::write(ws.join("alpha.txt"), b"GEN2-ALPHA").unwrap();
    fs::write(ws.join("beta.txt"), b"GEN2-BETA").unwrap();
    fs::write(ws.join("gamma.txt"), b"GEN2-GAMMA").unwrap();
    let mut cas = WorkspaceSnapshotCas::open(&ws);
    let s_target = cas.capture_snapshot("gen2-target", 0).unwrap();

    // Test real OS SIGKILL at EVERY FSM transition INCLUDING mid-Phase 4B backup (`tx_backup_move` hit=2)!
    // (pause_point, hit, expect_new_gen_after_recovery, expect_partial_before_recovery)
    let states: [(&str, usize, bool, bool); 6] = [
        ("tx_state_staged", 1, false, false),
        ("tx_backup_move", 2, false, false), // KILLED MID-PHASE 4B AFTER extra.txt ALREADY MOVED TO .bak.*!
        ("tx_state_backed_up", 1, false, false),
        ("tx_state_publishing", 1, false, false),
        ("restore_rename", 2, false, true), // KILLED MID-CUTOVER AFTER alpha.txt ALREADY OVERWRITTEN!
        ("tx_state_committed", 1, true, false),
    ];

    for (point, hit, expect_new, expect_partial) in states {
        // Reset workspace to clean Gen 1 (Old Generation)
        let _ = fs::remove_file(ws.join("gamma.txt"));
        fs::write(ws.join("alpha.txt"), b"GEN1-ALPHA").unwrap();
        fs::write(ws.join("beta.txt"), b"GEN1-BETA").unwrap();
        fs::write(ws.join("extra.txt"), b"GEN1-EXTRA").unwrap();

        // Keep an ALREADY-OPEN cooperating reader handle BEFORE the crash!
        let open_reader = WorkspaceSnapshotCas::open(&ws);

        let mut child = Command::new(&exe)
            .args([
                "--exact",
                "core::cas_workspace_tx_tests::subprocess_c009_worker_entry",
                "--nocapture",
            ])
            .env("HEAV3NS_C009_MODE", "restore")
            .env("HEAV3NS_C009_WS", &ws)
            .env("HEAV3NS_C009_SNAP_ID", &s_target)
            .env("HEAV3NS_CAS_PAUSE_AT", point)
            .env("HEAV3NS_CAS_PAUSE_HIT", hit.to_string())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();

        let mut reader = BufReader::new(child.stdout.take().unwrap());
        let mut line = String::new();
        loop {
            line.clear();
            assert!(
                reader.read_line(&mut line).unwrap() > 0,
                "child exited before pause at {point} hit={hit}"
            );
            if line.trim() == format!("CAS_PAUSED:{point}") {
                break;
            }
        }
        child.kill().unwrap();
        assert!(!child.wait().unwrap().success());

        if expect_partial {
            // Prove we genuinely killed mid-cutover: alpha.txt WAS overwritten while beta.txt is still GEN1!
            assert_eq!(
                fs::read(ws.join("alpha.txt")).unwrap(),
                b"GEN2-ALPHA",
                "alpha.txt should be overwritten before hit=2"
            );
            assert_eq!(
                fs::read(ws.join("beta.txt")).unwrap(),
                b"GEN1-BETA",
                "beta.txt should still be GEN1 before hit=2"
            );
        }

        // Immediately query via already-open cooperating reader -> MUST auto-recover before reading (NEVER sees torn state!)
        let (a_obs, b_obs) = open_reader
            .read_transaction(|c| {
                let a = c
                    .read_regular_file_bounded("alpha.txt", 1024)?
                    .unwrap_or_default();
                let b = c
                    .read_regular_file_bounded("beta.txt", 1024)?
                    .unwrap_or_default();
                Ok((a, b))
            })
            .unwrap();

        assert_eq!(
            count_ws_temps(&ws),
            0,
            "leaked temps after recovery from {point}"
        );
        assert!(
            !cas_root.join(RESTORE_TX_JOURNAL_NAME).exists(),
            "journal left behind after recovery from {point}"
        );

        if expect_new {
            assert_eq!(
                a_obs, b"GEN2-ALPHA",
                "Committed crash must roll forward alpha"
            );
            assert_eq!(
                b_obs, b"GEN2-BETA",
                "Committed crash must roll forward beta"
            );
            assert_eq!(fs::read(ws.join("gamma.txt")).unwrap(), b"GEN2-GAMMA");
            assert!(!ws.join("extra.txt").exists());
        } else {
            assert_eq!(
                a_obs, b"GEN1-ALPHA",
                "Pre-commit crash at {point} hit={hit} must roll back alpha"
            );
            assert_eq!(
                b_obs, b"GEN1-BETA",
                "Pre-commit crash at {point} hit={hit} must roll back beta"
            );
            assert_eq!(
                fs::read(ws.join("extra.txt")).unwrap(),
                b"GEN1-EXTRA",
                "extra.txt must be restored on rollback"
            );
            assert!(
                !ws.join("gamma.txt").exists(),
                "gamma.txt must not survive pre-commit rollback"
            );
        }
    }

    // Also prove real OS SIGKILL mid-cutover during `undo_turn_changes` rolls back cleanly!
    let _ = fs::remove_file(ws.join("gamma.txt"));
    fs::write(ws.join("alpha.txt"), b"PRE-UNDO-A").unwrap();
    fs::write(ws.join("beta.txt"), b"PRE-UNDO-B").unwrap();
    let s_pre_u = cas.capture_snapshot("pre-u", 20).unwrap();
    fs::write(ws.join("alpha.txt"), b"POST-UNDO-A").unwrap();
    fs::write(ws.join("beta.txt"), b"POST-UNDO-B").unwrap();
    let s_post_u = cas.capture_snapshot("post-u", 21).unwrap();
    let mut u_child = Command::new(&exe)
        .args([
            "--exact",
            "core::cas_workspace_tx_tests::subprocess_c009_worker_entry",
            "--nocapture",
        ])
        .env("HEAV3NS_C009_MODE", "undo")
        .env("HEAV3NS_C009_WS", &ws)
        .env("HEAV3NS_C009_S1", &s_pre_u)
        .env("HEAV3NS_C009_S2", &s_post_u)
        .env("HEAV3NS_CAS_PAUSE_AT", "restore_rename")
        .env("HEAV3NS_CAS_PAUSE_HIT", "2")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut ur = BufReader::new(u_child.stdout.take().unwrap());
    let mut uline = String::new();
    loop {
        uline.clear();
        assert!(ur.read_line(&mut uline).unwrap() > 0);
        if uline.trim() == "CAS_PAUSED:restore_rename" {
            break;
        }
    }
    u_child.kill().unwrap();
    assert!(!u_child.wait().unwrap().success());
    let mut u_rec = WorkspaceSnapshotCas::open(&ws);
    u_rec.reconcile().unwrap();
    assert_eq!(
        fs::read(ws.join("alpha.txt")).unwrap(),
        b"POST-UNDO-A",
        "undo SIGKILL mid-cutover must roll back alpha"
    );
    assert_eq!(
        fs::read(ws.join("beta.txt")).unwrap(),
        b"POST-UNDO-B",
        "undo SIGKILL mid-cutover must roll back beta"
    );
    assert_eq!(count_ws_temps(&ws), 0);

    let _ = fs::remove_dir_all(&base);
    let _ = fs::remove_dir_all(&cas_root);
}

fn run_visibility_experiment(
    exe: &Path,
    ws: &Path,
    s1: &str,
    s2: &str,
    mode: &str,
) -> (u64, u64, u64, u64, u64) {
    let stop_file = ws.parent().unwrap().join(format!("stop-{mode}"));
    let _ = fs::remove_file(&stop_file);
    let mut child = Command::new(exe)
        .args([
            "--exact",
            "core::cas_workspace_tx_tests::subprocess_c009_worker_entry",
            "--nocapture",
        ])
        .env("HEAV3NS_C009_MODE", mode)
        .env("HEAV3NS_C009_WS", ws)
        .env("HEAV3NS_C009_STOP_FILE", &stop_file)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let mut line = String::new();
    loop {
        line.clear();
        assert!(
            reader.read_line(&mut line).unwrap() > 0,
            "reader exited early"
        );
        if line.trim() == "READER_READY" {
            break;
        }
    }
    let mut writer = WorkspaceSnapshotCas::open(ws);
    for round in 0..8usize {
        let target = if round % 2 == 0 { s2 } else { s1 };
        writer.restore_full_snapshot(target).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    fs::write(&stop_file, b"stop").unwrap();
    let mut stats = (0, 0, 0, 0, 0);
    loop {
        line.clear();
        if reader.read_line(&mut line).unwrap() == 0 {
            break;
        }
        if let Some(rest) = line.trim().strip_prefix("STATS:") {
            let p: Vec<u64> = rest.split(':').map(|x| x.parse().unwrap()).collect();
            stats = (p[0], p[1], p[2], p[3], p[4]);
        }
    }
    assert!(child.wait().unwrap().success());
    let _ = fs::remove_file(&stop_file);
    stats
}

#[test]
fn test_c009_visibility_uncooperative_vs_cooperating_readers() {
    let (base, ws, cas_root) = fresh_c009_ws("visibility");
    let exe = std::env::current_exe().unwrap();

    // Populate a_gen.txt + 36 middle files (64 KiB each) + z_gen.txt so multi-file publish spans real wall time
    fs::write(ws.join("a_gen.txt"), b"GEN1").unwrap();
    for i in 0..36usize {
        fs::write(ws.join(format!("m_{i:02}.bin")), vec![b'1'; 64 * 1024]).unwrap();
    }
    fs::write(ws.join("z_gen.txt"), b"GEN1").unwrap();
    let mut cas = WorkspaceSnapshotCas::open(&ws);
    let s1 = cas.capture_snapshot("gen1", 0).unwrap();

    fs::write(ws.join("a_gen.txt"), b"GEN2").unwrap();
    for i in 0..36usize {
        fs::write(ws.join(format!("m_{i:02}.bin")), vec![b'2'; 64 * 1024]).unwrap();
    }
    fs::write(ws.join("z_gen.txt"), b"GEN2").unwrap();
    let s2 = cas.capture_snapshot("gen2", 1).unwrap();
    cas.restore_full_snapshot(&s1).unwrap();

    // Experiment A: Uncooperative external reader (NO lock) -> honest measurement of torn observations
    let (u_total, u_g1, u_g2, u_mixed, u_errs) =
        run_visibility_experiment(&exe, &ws, &s1, &s2, "reader_uncooperative");
    println!("C009_VIS_UNCOOPERATIVE total={u_total} gen1={u_g1} gen2={u_g2} mixed={u_mixed} errs={u_errs}");
    assert!(u_total > 0, "uncooperative reader must complete reads");

    // Experiment B: Cooperating reader (`read_transaction` under flock(LOCK_SH)) -> ZERO mixed observations!
    let (c_total, c_g1, c_g2, c_mixed, c_errs) =
        run_visibility_experiment(&exe, &ws, &s1, &s2, "reader_cooperating");
    println!("C009_VIS_COOPERATING total={c_total} gen1={c_g1} gen2={c_g2} mixed={c_mixed} errs={c_errs}");
    assert!(
        c_total > 0 && c_g1 > 0 && c_g2 > 0,
        "cooperating reader must observe both generations"
    );
    assert_eq!(
        c_mixed, 0,
        "cooperating reader MUST NEVER observe mixed generations!"
    );
    assert_eq!(
        c_errs, 0,
        "cooperating reader MUST NOT fail during clean concurrent restores"
    );

    let _ = fs::remove_dir_all(&base);
    let _ = fs::remove_dir_all(&cas_root);
}

#[test]
fn test_c009_multiprocess_lock_schedules_and_crash_release() {
    let (base, ws, cas_root) = fresh_c009_ws("multiproc-locks");
    let exe = std::env::current_exe().unwrap();

    fs::write(ws.join("doc.txt"), b"state-1").unwrap();
    let mut cas = WorkspaceSnapshotCas::open(&ws);
    let s1 = cas.capture_snapshot("s1", 0).unwrap();
    fs::write(ws.join("doc.txt"), b"state-2").unwrap();
    let s2 = cas.capture_snapshot("s2", 1).unwrap();

    // 1. Real OS SIGKILL while holding LOCK_EX and LOCK_SH -> OS kernel releases flock immediately!
    for mode in ["hold_lock_ex", "hold_lock_sh"] {
        let mut holder = Command::new(&exe)
            .args([
                "--exact",
                "core::cas_workspace_tx_tests::subprocess_c009_worker_entry",
                "--nocapture",
            ])
            .env("HEAV3NS_C009_MODE", mode)
            .env("HEAV3NS_C009_WS", &ws)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut r = BufReader::new(holder.stdout.take().unwrap());
        let mut line = String::new();
        loop {
            line.clear();
            assert!(r.read_line(&mut line).unwrap() > 0);
            if line.trim() == "LOCK_HELD" {
                break;
            }
        }
        holder.kill().unwrap();
        assert!(!holder.wait().unwrap().success());
        // Must immediately acquire exclusive lock without deadlock
        let lock = acquire_cas_lock(&cas_root).unwrap();
        drop(lock);
    }

    // 2. Concurrent multi-process schedule: capture + restore + undo simultaneously across 3 real OS processes
    let mut workers = Vec::new();
    for role in ["capture", "restore", "undo"] {
        workers.push(
            Command::new(&exe)
                .args([
                    "--exact",
                    "core::cas_workspace_tx_tests::subprocess_c009_worker_entry",
                    "--nocapture",
                ])
                .env("HEAV3NS_C009_MODE", "schedule_worker")
                .env("HEAV3NS_C009_ROLE", role)
                .env("HEAV3NS_C009_WS", &ws)
                .env("HEAV3NS_C009_S1", &s1)
                .env("HEAV3NS_C009_S2", &s2)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .unwrap(),
        );
    }
    for mut w in workers {
        assert!(
            w.wait().unwrap().success(),
            "concurrent schedule worker crashed"
        );
    }

    // Post-schedule verification: clean state, zero temp leaks, valid snapshots, clean restore
    let mut final_cas = WorkspaceSnapshotCas::open(&ws);
    final_cas.reconcile().unwrap();
    assert_eq!(count_ws_temps(&ws), 0);
    assert!(!cas_root.join(RESTORE_TX_JOURNAL_NAME).exists());
    final_cas.restore_full_snapshot(&s1).unwrap();
    assert_eq!(fs::read(ws.join("doc.txt")).unwrap(), b"state-1");

    let _ = fs::remove_dir_all(&base);
    let _ = fs::remove_dir_all(&cas_root);
}
