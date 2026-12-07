<!-- [LAYER: UI] -->
# REPORT-009 — Workspace Transactionality Kernel (`HEAV3NS-MICRO`)

> **Commission 009**: Namespace Confinement · Snapshot Isolation · Atomic Visibility · Crash-Consistent Cutover
> **Target Repository**: `/Users/bozoegg/Desktop/HEAV3NS-MICRO` (branch `main`, base commit `c580759ba993823eef13fe86bd21dc3f390d81b2`)
> **Independent Adversarial Review Verdict**: **`PASS`** (Round 3 — after resolving 8 Round 1 findings and 2 Round 2 newly introduced walker bugs)

---

## 1. Frozen Commission 008 Baseline & Production Transaction Graph (Gate A)

### Frozen Baseline vs Post-Commission 009 Module SHA-256 Hashes
| Module | Pre-C009 (C008) SHA-256 | Post-C009 SHA-256 | Lines (`< 800`) |
| :--- | :--- | :--- | ---: |
| `src/infrastructure/workspace_cas.rs` | `744f1ada89d682143bf5a31c2533d7b2989ab55605a4eb7f12b2ae6364044196` | `7c2d2a9bbd33482ea2557ab7a0a706024b8b78dd9f022896f9e62e9d359ede36` | `726` |
| `src/infrastructure/workspace_cas_codec.rs` | `729cc4c275598e1e8afd977e7858045711cb6620684c151f4af969713b5eb05e` | `a7e2b9122a2d58bc3487c1abe4fae1472dcec8bef4657897011fb6577d7bdf94` | `760` |
| `src/infrastructure/workspace_cas_storage.rs` | `0448515979a1441ebcce87f1efc940fb03e3c8e42450f02ca80c7c4cdba3d1fb` | `73b8c9e2d4c65b8f77d12fe744adfb9c8e9611e1ffb7a80c58ac6526baa81e2b` | `652` |
| `src/infrastructure/workspace_cas_tx.rs` | `fa25f81e4401ece3e82445df3d66726f7f8ddb75bb51a3d18e038fc97d6dd139` | `382a641445c5ff8c33f1c2c49d68583d590b1bb1093d62ed9dcf18758e188da5` | `419` |
| `src/infrastructure/workspace_fs_confined.rs` *(new)* | *(none)* | `7912eef5f5ba1c52ae7a4be65bced3b1c05dcf36cf825ebc91c383f950b5284b` | `644` |
| `src/infrastructure/workspace_restore_tx.rs` *(new)* | *(none)* | `f9c94553ce43e0d6f25dcd4e7ba7f4dea84790396fdb0ba27ce1a6b99d4e56f0` | `723` |
| `src/core/cas_workspace_tx_tests.rs` *(new)* | *(none)* | `be8f2288b24764567519713689cc82ae2b44da0c33f150fc02b04191d31daaba` | `724` |

### Critical Commission 008 Gaps Exposed Before Redesign
1. **Torn mid-cutover crash state**: Commission 008's v1 `.restore.staging.json` backed up only `to_remove` files, never overwritten `to_restore` destinations. A `SIGKILL` after replacing file #1 of $N$ left a permanently torn half-restored workspace on restart.
2. **Path-based workspace trust**: `walk_paths`, `verify_workspace_target_safe`, `read_workspace_file_bounded`, and `prune_empty_parents_under` resolved workspace paths repeatedly via `PathBuf` (`fs::read_dir`, `fs::rename`, `fs::remove_dir`), leaving intermediate directory symlink-swap and root-swap TOCTOU windows.
3. **No cooperative reader lock**: `diff_between` and external cooperating readers acquired no shared lock (`LOCK_SH`), allowing readers to observe intermediate restore states or unrecovered crash states.

---

## 2. Explicit Separation of the Four Guarantees (Gate B)

Commission 009 explicitly separates four distinct properties and refuses to conflate recovery with visibility:

| Guarantee | Status | Exact Mechanism & Scope |
| :--- | :--- | :--- |
| **1. Per-file atomicity** | **PROVIDED** | Each restored file is streamed, SHA-256 verified, and `sync_all()`ed into a private root-level temp (`O_CREAT\|O_EXCL\|O_NOFOLLOW`), existing overwritten destinations are pinned via `linkat(..., 0)` (zero `ENOENT` gap), and published atomically via `renameat(2)`. |
| **2. Crash recoverability (all-or-nothing)** | **PROVIDED** | WAL-ordered 5-state `RestoreTxJournal` v2 (`Staged -> BackedUp -> Publishing -> Committed \| RollingBack`) backs up BOTH `to_remove` (`renameat`) and overwritten `to_restore` (`linkat`) BEFORE any mutation, rolling back pre-commit crashes to 100% Old Generation and rolling forward post-commit crashes to 100% New Generation. |
| **3. Transaction isolation (cooperating actors)** | **PROVIDED** | Writer-preferring `ReleasableProcessRwLock` + OS `flock(LOCK_EX)` for writers vs `flock(LOCK_SH)` (`CasSharedLock`) for cooperating readers (`WorkspaceSnapshotCas::read_transaction`, `diff_between`). `acquire_clean_shared_lock` upgrades to `LOCK_EX` to complete crash recovery before returning `LOCK_SH`, so cooperating readers NEVER observe mid-flight OR unrecovered post-crash torn states. |
| **4. Workspace-wide atomic visibility (uncooperative external POSIX readers)** | **NOT PROVIDED** | Impossible on an in-place POSIX directory without replacing the workspace root representation (e.g., parent-level `RENAME_SWAP` or symlink pointer), which breaks open CWDs, file watchers, mount points, and external tools. Proven empirically in Section 9 (`563` mixed reads out of `210,216` uncooperative polls vs `0` out of `199` cooperating polls). |

---

## 3. Formal Restore Transaction State Machine (`RestoreTxJournal` v2) (Gate C)

Implemented in `src/infrastructure/workspace_restore_tx.rs` (persisted atomically at `<cas_root>/.restore.staging.json` via temp + `sync_all()` + `rename()` + `sync_dir_strict(cas_root)`):

```
  [Inventory + Stage] ---> Staged (ZERO workspace destinations mutated)
                             |  (conflict_check passes; WAL persisted BEFORE 1st linkat/renameat!)
                             v
                           BackedUp (to_restore pinned via linkat; to_remove moved via renameat + prune; dirs synced)
                             |
                             v
                           Publishing (renameat each staged temp -> destination; sync all created_dirs + dirty_dirs)
                             |
                             +---> [linearization point] ---> Committed (NEVER transitions to RollingBack!)
                             |                                    |
                             |                                    v
                             |                               (unlink backups -> sync root -> remove journal)
                             |
   Any error/crash in BackedUp | Publishing | RollingBack
                             |
                             v
                           RollingBack (unlink uncommitted new files & temps -> rmdir created_dirs -> verify & restore backups)
                             |
                             v
                           (sync all dirty_dirs -> remove journal -> 100% Old Generation)
```

### Recovery Contract (`recover_restore_tx_journal`)
- **Corrupted/truncated JSON or unsupported version (`!= 2`)**: Fails closed (`CAS_JOURNAL_CORRUPT`) and **never deletes** the journal; `reconcile_cas_with_pins_locked` aborts before manifest eviction or blob GC.
- **Root identity mismatch**: Verifies `confined.verify_root_identity(Some(journal.root_id))` (`(dev, ino)` match); fails closed with `CAS_WORKSPACE_IDENTITY_CHANGED`.
- **`Staged`**: Unlinks staged temps only, syncs dirs, removes journal (100% Old Generation).
- **`BackedUp | Publishing | RollingBack`**: Persists `RollingBack`, removes newly-added uncommitted files (matching `target_sha256` only, propagating all errors), prunes `created_dirs` deepest-first, verifies every backup's SHA-256 against `expected_old_sha256` before restoring (never destructively unlinking backed-up targets prior to verification), handles POSIX same-inode hardlink rollback (`(dev, ino)` equality -> `unlink_file_confined(bak)` instead of no-op `rename`), syncs all dirty/recreated dirs, removes journal.
- **`Committed`**: Verifies EVERY target file matches `target_sha256` BEFORE unlinking any backup (`CAS_RECOVERY_VERIFICATION_FAILED` preserves backups on mismatch), then removes backups/temps, syncs dirs, removes journal (100% New Generation).
- **Idempotency**: Re-running recovery after mid-rollback interruption (`tx_recovery_rollback_step` `hit=2`) verifies already-restored entries (`Absent` backup -> destination matches `expected_old_sha256`), restores remaining backups, and subsequent calls return `Ok(0)`.

---

## 4. POSIX `*at` Descriptor Confinement Kernel (Gate D)

Implemented in `src/infrastructure/workspace_fs_confined.rs` (`ConfinedWorkspaceDir`):
- **Pinned Root FD**: `open(workspace_root, O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC)` pinned to `WorkspaceRootId { dev, ino }`, re-verified via `verify_root_identity`.
- **Hop-by-Hop Traversal**: Every path component validated by `parse_rel_components` (rejecting empty, absolute, `.`, `..`, `\`, `\0`) and traversed via `openat(parent_fd, comp, O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC)` with `meta.dev() == root_id.dev` mount-boundary enforcement. On macOS XNU where `O_DIRECTORY | O_NOFOLLOW` on a symlink returns `ENOTDIR`, a non-blocking `O_RDONLY | O_NOFOLLOW | O_NONBLOCK` probe disambiguates `ELOOP` -> `CAS_CONFINEMENT_SYMLINK`.
- **Descriptor-Relative Tree Walker (`walk_regular_files_confined`)**: Completely replaces path-based `fs::read_dir`. Opens an independent open file description via `openat(root_fd, ".", O_RDONLY | O_DIRECTORY | O_CLOEXEC)` (immune to `dup()` shared-offset EOF), reads entries via `fdopendir` + `readdir`, opens each child via `openat(dir_fd, name, O_RDONLY | O_NOFOLLOW | O_NONBLOCK | O_CLOEXEC)`, enforces `st_dev == root_id.dev`, and recurses depth-first one directory FD at a time (bounded strictly to `<= max_depth + 2 = 16` simultaneous FDs — immune to `EMFILE` on 300+ sibling subdirectories).
- **Every Workspace Operation Confined**: `capture_snapshot`, `restore_full_snapshot`, `undo_turn_changes`, `diff_between`, `reconcile`, and `read_transaction` operate on a single caller-pinned `&ConfinedWorkspaceDir` handle. Legacy path-based helpers (`verify_workspace_target_safe`, `read_workspace_file_bounded`, `prune_empty_parents_under`) were removed.
- **Unsupported Platforms**: Non-macOS / unsupported-Linux targets fail closed with `CAS_CONFINEMENT_UNSUPPORTED`.

---

## 5. Destination Inventory & Conflict Detection (Gate E)

- **Step 1 (Inventory)**: Inspects every `to_remove` and `to_restore` leaf strictly through `confined.inspect_leaf`, recording `(expected_old_sha256, expected_old_size, expected_old_was_dir)`. For `undo_turn_changes(..., force = false)`, enforces `required_old_hashes` from the `post` manifest right inside Step 1 inventory (closing the preflight-to-inventory TOCTOU window).
- **Step 4A (Pre-Publication Conflict Check)**: While still in `Staged` (zero destinations displaced), re-verifies `verify_root_identity` and every entry's on-disk type and SHA-256 against inventory. Any external modification, creation, deletion, symlink substitution, or directory replacement aborts cleanly with `CAS_WORKSPACE_CONFLICT` (`AbortWithoutMutation`: zero files displaced, all staged temps unlinked, journal removed).
- **Residual POSIX Window (Honest Limit)**: Uncooperative external writes arriving *after* Step 4A and *before* Step 5 `renameat` cannot be prevented without OS-level exclusive file leases; an in-place write to a hardlinked destination between Step 4B and Step 5 mutates the shared inode behind `bak`, which recovery detects via SHA-256 mismatch (`CAS_RECOVERY_BACKUP_CORRUPT`) rather than silently restoring corrupted bytes.

---

## 6. Snapshot Capture Consistency Contract (Gate F)

- **Cooperating actors**: Serialized via `CasLock` (`flock(LOCK_EX)` + `ReleasableProcessRwLock`).
- **Uncooperative external writers**: Per-file streaming capture enforces `FileIdentity` (`len, mtime_nanos, dev, ino, ctime`) before and after reading (`CAS_SOURCE_MUTATED` on mid-read mutation, including on the tight-budget dedup fast path), AND descriptor-confined opening prevents symlink escapes.
- **Honest Non-Guarantee**: Cross-file point-in-time snapshot isolation against uncooperative writers is **NOT provided** (sequential file capture can combine `file_a@t1` with `file_b@t2` if an external uncooperative writer modifies both concurrently). Documented explicitly in `src/infrastructure/workspace_cas.rs`.

---

## 7. End-to-End Concurrency & Locking Proof (Gate G)

- **Lock Hierarchy**: Single per-workspace lock `<cas_root>/.cas.lock` combining intra-process writer-preferring `ReleasableProcessRwLock` with inter-process `flock(2)` (`LOCK_EX` for writers, `LOCK_SH` for cooperating readers).
- **Crash-Safe Reader Upgrade (`acquire_clean_shared_lock`)**: Checks `has_pending_restore_tx_journal` (fail-closed `Result<bool, String>`) under `LOCK_SH`; if a crashed restore journal exists, drops `LOCK_SH`, acquires `LOCK_EX`, runs `recover_restore_tx_journal`, drops `LOCK_EX`, and re-acquires `LOCK_SH`.
- **Verified Multi-Process Schedules** (`test_c009_multiprocess_lock_schedules_and_crash_release`):
  - Real OS `SIGKILL` while child holds `LOCK_EX` and `LOCK_SH` -> kernel immediately releases `flock`, parent acquires `LOCK_EX` without deadlock.
  - 3 simultaneous OS processes running `capture`, `restore`, and `undo` against the same workspace & CAS -> zero panics, zero corruption, zero temp leaks, clean post-schedule `reconcile` and `restore`.

---

## 8. Durability Ordering & Platform Matrix (Gate H)

1. **Staging**: `create_file_excl` -> stream decode + SHA-256 -> `flush()` -> `f.sync_all()`.
2. **WAL transitions**: `temp` -> `write_all` -> `sync_all()` -> `rename(.restore.staging.json)` -> `sync_dir_strict(cas_root)?`.
3. **Backup (`BackedUp`)**: Persisted *before* first `linkat`/`renameat`; all modified/pruned dirs synced via `confined.sync_rel_dir(d)?`.
4. **Publication (`Publishing -> Committed`)**: `renameat` per target -> `insert_created_dir_and_parents` adds EVERY intermediate created dir and its parent to `pub_dirty_dirs` -> `confined.sync_rel_dir(d)?` on all dirty dirs -> persist `Committed` (`sync_all` + `rename` + `sync_dir_strict`) -> ONLY THEN unlink backups and remove journal.

| Platform / Boundary | Verification Status | Notes |
| :--- | :--- | :--- |
| **macOS APFS (arm64)** | **VERIFIED** | Rust `sync_all()` invokes `fcntl(F_FULLFSYNC)` (fallback `fsync`); `*at` syscalls, `flock`, `linkat`, `fdopendir`/`readdir` tested live under real OS `SIGKILL`. |
| **Linux (x86_64/x86/aarch64/arm/riscv64)** | **UNVERIFIED (compile-target constants audited)** | Arch-specific `O_DIRECTORY`/`O_NOFOLLOW`/`O_NONBLOCK`/`AT_REMOVEDIR`/`ENOTEMPTY`/`ELOOP` & `readdir64` (`gnu`) encoded; live Linux kernel execution & drive write-cache barriers unverified on this macOS host. |
| **Windows / Non-Unix** | **FAIL-CLOSED (`UNVERIFIED`)** | `ConfinedWorkspaceDir::open` returns `CAS_CONFINEMENT_UNSUPPORTED`. |
| **Sudden Hardware Power Loss / NFS / SMB / FUSE** | **UNVERIFIED** | `SIGKILL` tests OS process crash, not power-loss controller cache honesty or non-local filesystem semantics. |

---

## 9. Adversarial Visibility Experiments (Gate I)

Measured across 8 back-to-back multi-file restore toggles (`GEN1` <-> `GEN2`, 38 files including `a_gen.txt`, 36 × 64 KiB middle files, `z_gen.txt`) with real concurrent OS reader processes (`test_c009_visibility_uncooperative_vs_cooperating_readers`):

| Reader Mode | Total Reads | `GEN1` Reads | `GEN2` Reads | Mixed-Generation (Torn) Reads | Errors |
| :--- | ---: | ---: | ---: | ---: | ---: |
| **Uncooperative External Reader** (`fs::read`, no lock) | `210,216` | `103,810` | `105,843` | **`563` (`0.268%`)** | `0` |
| **Cooperating Reader** (`read_transaction`, `flock(LOCK_SH)`) | `199` | `98` | `101` | **`0` (`0.000%`)** | `0` |

- Zero errors on the uncooperative reader confirms **per-file atomicity** (`linkat` backups + `renameat`, zero `ENOENT` gap).
- `563` mixed reads honestly prove **no workspace-wide atomic visibility** for uncooperative POSIX readers.
- `0` mixed reads across both `GEN1` (`98`) and `GEN2` (`101`) prove **transaction isolation for cooperating readers**.

---

## 10. Adversarial Test & `SIGKILL` Matrix

All 7 tests in `src/core/cas_workspace_tx_tests.rs` pass alongside all 180 prior tests (`187/187` Rust lib tests):

| Attack / Crash Scenario | Mechanism | Verified Outcome |
| :--- | :--- | :--- |
| Path traversal / NUL / absolute / `..` / `\` | `parse_rel_components` | Rejected (`CAS_CONFINEMENT_INVALID_PATH`) |
| Parent dir swapped to outside symlink before conflict check | `arm_hook("tx_before_conflict_check")` | Rejected (`CAS_CONFINEMENT_SYMLINK`), outside secret untouched |
| Intermediate dir `deep/mid` swapped to outside symlink right before `renameat` | `arm_hook("restore_rename")` | Rejected (`CAS_CONFINEMENT_SYMLINK`), outside dir untouched |
| Leaf swapped to outside symlink before conflict check | `arm_hook("tx_before_conflict_check")` | Rejected (`CAS_WORKSPACE_CONFLICT`/`SYMLINK`), outside file untouched |
| Workspace root swapped (`rename` + `mkdir`) | `arm_hook("tx_before_conflict_check")` | Rejected (`CAS_WORKSPACE_IDENTITY_CHANGED`) |
| Symlinked directory during `capture_snapshot` | `walk_regular_files_confined` | Skipped safely, zero outside files captured |
| Repeated walk on same handle + 300 sibling subdirs (`>256` `RLIMIT_NOFILE`) | `walk_regular_files_confined` | `w1 == w2`, all 300 files enumerated with zero `EMFILE` |
| External modify / create / delete between inventory & publish; `!force` undo concurrent edit | `arm_hook("tx_before_conflict_check")` | `CAS_WORKSPACE_CONFLICT` / `WouldBlock`, zero mutation, zero leaked temps |
| Corrupted/truncated journal & bad version | `reconcile`, `restore`, `capture`, `read_transaction` | All fail closed (`CAS_JOURNAL_CORRUPT`), journal preserved |
| Mid-rollback interruption (`f2` restored, `f1` pending) + resume | `arm_fault("tx_recovery_rollback_step", 2)` | Resumes idempotently to 100% Old Generation |
| Corrupt backup / missing backup / tampered committed target | `recover_restore_tx_journal` | Fails closed without destroying live file or valid backups |
| **Real OS `SIGKILL` at `tx_state_staged`** | Subprocess `child.kill()` | Auto-recovers on `read_transaction` -> 100% Old Gen |
| **Real OS `SIGKILL` mid-Phase 4B (`tx_backup_move` `hit=2`)** | Subprocess `child.kill()` | Auto-recovers moved `extra.txt` + all files -> 100% Old Gen |
| **Real OS `SIGKILL` at `tx_state_backed_up` & `tx_state_publishing`** | Subprocess `child.kill()` | Auto-recovers -> 100% Old Gen |
| **Real OS `SIGKILL` mid-cutover (`restore_rename` `hit=2`, `alpha=GEN2, beta=GEN1`)** | Subprocess `child.kill()` | `read_transaction` auto-recovers -> 100% Old Gen (zero torn observation!) |
| **Real OS `SIGKILL` at `tx_state_committed`** | Subprocess `child.kill()` | Rolls FORWARD -> 100% New Gen, backups cleaned |
| **Real OS `SIGKILL` mid-`undo_turn_changes` (`restore_rename` `hit=2`)** | Subprocess `child.kill()` | Recovers cleanly to 100% post-turn state |

---

## 11. End-to-End Performance Benchmarks (`--release`, macOS APFS) (Gate J)

| Workload | Commission 009 (`--release`) | Notes vs Commission 008 |
| :--- | ---: | :--- |
| **30 MiB mixed cold capture** (60 × 512 KiB) | `521.83 ms` (`57.49 MiB/s`) | 60 files × APFS `sync_all()` + descriptor-confined walking (`fdopendir`/`openat`) |
| **30 MiB warm 95% dedup capture** (60 × 512 KiB) | **`150.43 ms` (`199.43 MiB/s`)** | Within ~10% of C008 (`136.00 ms` / `220.6 MiB/s`) with full `*at` confinement |
| **30 MiB mixed full restore** (60 × 512 KiB) | `562.02 ms` (`53.38 MiB/s`) | Includes 60 × `sync_all()`, `pre-restore` snapshot, 4 WAL FSM journal barriers, `linkat` backups, `unlinkat` cleanup |
| **16 MiB compressible restore** (16 × 1 MiB) | **`214.60 ms` (`74.56 MiB/s`)** | Full 5-state WAL FSM + `linkat` backups + conflict pre-check |
| **Undo turn changes** (3 modified 512 KiB files in 60-file ws) | `213.73 ms` | Dominated by full 60-file `pre-undo` safety snapshot |
| **`diff_between` live working tree** (60 files, 10 modified) | `124.13 ms` | Under `CasSharedLock` + descriptor-confined `read_regular_file_bounded` |
| **Cooperating `read_transaction` avg latency** (200 reads) | **`64.5 µs / read`** | `flock(LOCK_SH)` + `ConfinedWorkspaceDir::open` + confined read |
| **Crash recovery of 20-file `Publishing` journal** | **`21.97 ms` (`40` actions)** | SHA-256 verification + confined rollback + `sync_rel_dir` + journal removal |

*Cost analysis*: The 5-state WAL FSM adds strictly $O(1)$ constant journal fsync barriers (4 barriers per transaction regardless of file count $N$), and `linkat` backups add zero data copies.

---

## 12. Independent Adversarial Review Log (Gate L)

- **Round 1 (`NEEDS_FIX`) — 8 blocking defects identified and resolved**:
  1. *[P0 WAL]* Phase 4B moved `to_remove` / linked `to_restore` while journal still recorded `Staged` -> Fixed by persisting `BackedUp` BEFORE the first Phase 4B mutation + adding real `SIGKILL` test at `tx_backup_move` `hit=2`.
  2. *[P0 Confinement]* `walk_paths` used path-based `fs::read_dir` -> Replaced with descriptor-confined `walk_regular_files_confined` (`fdopendir` + `readdir` + `openat(O_NOFOLLOW)` + `st_dev`).
  3. *[P1 FSM]* `cas_fault_check("tx_state_committed")` inside `pub_phase` could transition `Committed -> RollingBack` -> Moved outside `pub_phase` into Phase 6.
  4. *[P1 Durability]* Intermediate `created_dirs` omitted from `pub_dirty_dirs` and `sync_rel_dir` / `sync_dir` errors swallowed -> Added `insert_created_dir_and_parents`, `sync_dir_strict`, and error propagation.
  5. *[P1 Rollback]* Swallowed inspect/unlink errors and premature destructive unlink before verifying backups -> Fixed to verify backups first, replace atomically, propagate errors, and test mid-rollback interruption (`tx_recovery_rollback_step` `hit=2`).
  6. *[P1 Confinement & Undo Conflict]* Double `ConfinedWorkspaceDir::open` and `!force` undo TOCTOU -> Single caller-pinned `&ConfinedWorkspaceDir` + `required_old_hashes` + `expected_old_was_dir`.
  7. *[P2 Fail-Closed & Liveness]* `reconcile_cas_with_pins_locked` ignored recovery errors; `has_pending_restore_tx_journal` / `remove_restore_tx_journal` ignored errors -> Fixed to abort GC/eviction on recovery error and propagate `Result`.
  8. *[P2 Missing Proofs]* Added Phase 4B `SIGKILL`, mid-rollback interruption, `undo` `SIGKILL`, confined capture symlink attack, `!force` undo conflict test, and tightened visibility/schedule assertions.
- **Round 2 (`NEEDS_FIX`) — 2 newly introduced walker bugs identified and resolved**:
  1. *[P0]* `dup(root_file)` shared open file description offset, causing 2nd `walk_regular_files_confined` on the same handle to start at EOF and return empty -> Fixed via `openat(root_fd, ".", O_RDONLY | O_DIRECTORY | O_CLOEXEC)`.
  2. *[P1]* Accumulating `subdirs` FDs exhausted `RLIMIT_NOFILE = 256` (`EMFILE`) on wide workspaces -> Fixed via depth-first single-FD-per-level recursion (`<= max_depth + 2 = 16` open FDs max) + 300-subdir & double-walk regression test.
- **Round 3 Final Verdict**: **`PASS`** (zero blocking defects, zero invariant violations, zero missing proofs).

---

## 13. Full Regression Verification Summary (Gate K)

Verified immediately prior to sign-off:
- `cargo test --quiet`: **PASS** (`187` unit/adversarial tests + integration & flight tests, `0` failures).
- `cd native && swift test --quiet`: **PASS** (`0` failures).
- `node /Users/bozoegg/Desktop/HEAV3NS-JOY/bin/joy-check.mjs . --theme strict`: **PASS (SOVEREIGN)** — `0` blocking violations, `0` cycles, every CAS/test module `< 800` lines.
- `node /Users/bozoegg/Desktop/HEAV3NS-JOY/bin/joy-check.mjs . --doctor`: **PASS** (`99%` Stability Index).
- `node bin/docs-check.mjs`: **PASS** (all documentation guardrails, `[LAYER]` headers, and relative links verified).

---

## 14. Remaining Unverified Guarantees & Platform Limits

1. **Workspace-wide atomic visibility to uncooperative external readers**: Fundamentally impossible on an in-place POSIX directory without changing workspace representation; explicitly measured (`563 / 210,216` mixed reads) and isolated only for cooperating `CasSharedLock` / `read_transaction` readers (`0 / 199` mixed reads).
2. **Post-conflict-check uncooperative writes**: Uncooperative external writes between Step 4A and Step 5 `renameat` can still be clobbered (and in-place writes between Step 4B and Step 5 mutate hardlinked backups, caught on rollback via `CAS_RECOVERY_BACKUP_CORRUPT`).
3. **Cross-file snapshot capture isolation against uncooperative writers**: Capture guarantees per-file `FileIdentity` mutation detection, not cross-file point-in-time snapshots against uncooperative external writers.
4. **Hardware power-loss barriers, Linux live execution, Windows, and network filesystems (NFS/SMB/FUSE)**: Remain **UNVERIFIED** on this macOS APFS host (Windows fails closed with `CAS_CONFINEMENT_UNSUPPORTED`).
5. **CAS-root internal opens**: `.cas.lock` and `receipts.jsonl` under mode-`0700` `~/.heav3ns/workspaces/<hash>` still check `reject_if_symlink` before `OpenOptions::open` without `O_NOFOLLOW` (non-blocking advisory).
