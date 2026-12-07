<!-- [LAYER: UI] -->
# REPORT-010 — Persistence and Recovery Proof Kernel (`HEAV3NS-MICRO`)

> **Commission 010**: Evidence-Derived Failure Semantics · Durable Ordering · Recovery Convergence · Storage Contract Verification
> **Post-011 Closure Status**: **`INDEPENDENTLY ACCEPTED`** (Round 2 `FINAL VERDICT: PASS` across all 12 Gates A–L, 0 blocking findings, Subagent `9fd86274-c7bd-4116-8a07-f60af45bfb3d` — [`post-fix/reviewer_findings.txt`](evidence/commission-010-post-011/post-fix/reviewer_findings.txt). Historical Pre-011 Round 3 `PASS` was invalidated when Commission 011 modified `workspace_cas.rs`, `workspace_cas_storage.rs`, and `workspace_restore_tx.rs`; §1–§15 are preserved verbatim for historical audit traceability, and §16 documents the complete Post-011 closure against the exact final source revision.)
> **Post-011 Evidence Archive**: [`evidence/commission-010-post-011/`](evidence/commission-010-post-011/baseline_manifest.json) (`baseline_manifest.json`, `blocker2_state_machine.md`, `blocker3_sync_telemetry_analysis.md`, `failing_first_reproductions.txt`, `gate_a_l_ledger.md`, `post-fix/`)
> **Historical Pre-011 Evidence Archive (Preserved Untouched)**: [`evidence/commission-010/`](evidence/commission-010/environment.txt) (`environment.txt`, `bench_c010_release.txt`, `test_c010_proof_suite.txt`, `reviewer_findings.txt`)

---

## 1. Exact Repository Identity and Tested Environment

- **Repository**: `/Users/bozoegg/Desktop/HEAV3NS-MICRO` · **Branch**: `main` · **Base Commit**: `c580759ba993823eef13fe86bd21dc3f390d81b2` (uncommitted Commission 006–010 kernel modules in working tree; full `git status -s` in [`evidence/commission-010/environment.txt`](evidence/commission-010/environment.txt)).
- **Host / Kernel**: `Darwin MacBookPro.lan 25.5.0` (`xnu-12377.121.6~2/RELEASE_ARM64_T6000 arm64`) · **macOS**: `26.5.1 (25F80)`.
- **Filesystem**: `/dev/disk3s1 on /System/Volumes/Data (apfs, local, journaled, nobrowse, protect, root data)`.
- **Toolchains**: `rustc 1.88.0 (6b00bc388 2025-06-23)`, `cargo 1.88.0`, `Apple Swift 6.3 (swiftlang-6.3.0.123.5)`.

| Source / Proof Module | Post-C010 SHA-256 | Lines (`< 800`) |
| :--- | :--- | ---: |
| `src/infrastructure/workspace_cas.rs` | `c82310acce6c01e56d3856418bbd0cf65c46a42895aa0ae58248a250f8f23377` | `755` |
| `src/infrastructure/workspace_cas_codec.rs` | `0e2a2006bbb77f50122515031f167315cb6e696e0e47d5841f7b8a604f7fda3a` | `765` |
| `src/infrastructure/workspace_cas_storage.rs` | `5c601beb838e044a2dbc81d3f5c03ee1f781573991bc1172ee2c92e9bf2bfc24` | `730` |
| `src/infrastructure/workspace_cas_tx.rs` | `0f6bc7461e7f1f26b2f101dd1e8f021177db1e6bbd7ab46cc0c65a17379336d3` | `467` |
| `src/infrastructure/workspace_fs_confined.rs` | `d43bb64b96a6c92667d6fca4495a18a4fe8d9c6a6f01a57e12bc7070280044d5` | `667` |
| `src/infrastructure/workspace_restore_journal.rs` | `550a1144c126ec14c31158a719df35764e5a4d3ebd2884cdee2493c2516a67ca` | `225` |
| `src/infrastructure/workspace_restore_tx.rs` | `e645e935344c668741d9ae6fdf9f3adadaa21fa232b23415b9404a63342c607f` | `638` |
| `src/core/cas_persistence_proof_tests.rs` | `9c40d7d5280f87cdc6a3027ff0a831d0021579d3c35431693454d17dd367f312` | `579` |
| `src/core/cas_workspace_tx_tests.rs` | `45c7073924c5d629f30a430d960398c0b79ea14c2f5a93abae339f9629e64d7d` | `724` |
| `src/core/cas_transaction_tests.rs` | `b4ebe78b81b12b089e37d4a672ea903d9743ff137b797a06b452557712dacff6` | `572` |
| `src/core/cas_streaming_tests.rs` | `a654a9ff6bf9d5c061d94b3caba631e1b0b09fe5c58c4ac0232ebc55fdbde1ed` | `457` |
| `tests/c010_persistence_bench.rs` | `c79c807dd9cd407a62d2d51e1467d12f6e59b5a35bbef3293b291dc2bcf415f1` | `220` |

---

## 2. Source Reconstruction and Production Call Graph (Gate 010-A)

### Complete Public Entrypoints & Recovery Gates
| Public API (`workspace_cas.rs`) | Lock Acquired | Recovery Entrypoint | Bypass Path / Notes |
| :--- | :--- | :--- | :--- |
| `WorkspaceSnapshotCas::open(ws)` (`L42-86`) | `acquire_cas_lock` (`LOCK_EX`) | `reconcile_cas_locked(cas_root, confined.as_ref(), ...)` -> `recover_restore_tx_journal` | If `confined` fails to open (deleted/symlinked `ws`), R2 fails closed without touching `journal.workspace_root` or running GC. If lock fails, falls back to read-only `load_existing_manifests`. |
| `reconcile(&mut self)` (`L94-110`) | `acquire_cas_lock` (`LOCK_EX`) | `recover_restore_tx_journal(cas_root, Some(&confined))?` | Fails closed on corrupt/contradictory journal before `reconcile_cas_with_pins_locked`. |
| `read_transaction(&self, f)` (`L130-137`) | `acquire_clean_shared_lock` (`LOCK_SH` -> upgrade `LOCK_EX` if journal exists -> `LOCK_SH`) | `recover_restore_tx_journal(cas_root, Some(&confined))?` | Zero bypass: cooperating readers never observe unrecovered crash state. |
| `diff_between(&self, base, target)` (`L580-629`) | `acquire_clean_shared_lock` | Same as `read_transaction` | Reads live files strictly via `confined.read_regular_file_bounded`. |
| `capture_snapshot(&mut self, label, turn)` (`L574-578`) | `acquire_cas_lock` (`LOCK_EX`) | `recover_restore_tx_journal(cas_root, Some(&confined))?` (when `reclaim_restore_journal=true`) | Propagates recovery error; `pre-restore`/`pre-undo` passes `reclaim_restore_journal=false` with `extra_pins`. |
| `restore_full_snapshot(&mut self, id)` (`L697-736`) | `acquire_cas_lock` (`LOCK_EX`) | `recover_restore_tx_journal(cas_root, Some(&confined))?` (pre-scan + inside `execute_confined_restore_tx`) | Single caller-pinned `&ConfinedWorkspaceDir` passed throughout. |
| `undo_turn_changes(&mut self, pre, post, force)` (`L631-695`) | `acquire_cas_lock` (`LOCK_EX`) | Same as `restore_full_snapshot` | Passes `required_old_hashes` from `post` manifest when `!force`. |
| `append_turn_receipt(&self, r)` (`L139-143`) | `acquire_cas_lock` (`LOCK_EX`) | None (independent `receipts.jsonl` append/compaction) | Uses `O_NOFOLLOW`, heals torn trailing newline, `sync_all()` + `sync_dir_strict`. |
| `load_recent_receipts(&self, limit)` (`L145-148`) | `acquire_cas_shared_lock` (`LOCK_SH`) | None (read-only) | Uses `open_file_nofollow`, skips malformed trailing lines. |

### Persistence Syscalls, Wrappers, and `Drop` Guards
- **Workspace POSIX `*at` (`workspace_fs_confined.rs`)**: `open(O_RDONLY|O_DIRECTORY|O_NOFOLLOW|O_CLOEXEC)`, `openat(O_DIRECTORY|O_NOFOLLOW|O_CLOEXEC)` (dirs), `openat(O_RDONLY|O_NOFOLLOW|O_NONBLOCK|O_CLOEXEC)` (leaf inspect & walk), `openat(O_WRONLY|O_CREAT|O_EXCL|O_NOFOLLOW|O_CLOEXEC)` (`create_file_excl`), `mkdirat(0o755)`, `renameat`, `linkat(..., 0)`, `unlinkat(..., 0 | AT_REMOVEDIR)`, `fdopendir`/`readdir`/`closedir`, `File::sync_all()` (dirs via `sync_rel_dir`).
- **CAS-Root I/O (`workspace_cas.rs`, `workspace_cas_codec.rs`, `workspace_cas_storage.rs`, `workspace_restore_journal.rs`)**: `OpenOptions::create_new(true)` (staged blobs, manifests, journal temps, receipt compaction temps), `open_file_nofollow` (existing blobs, journals, receipts), `fs::rename`, `fs::remove_file`, `File::sync_all()`, `sync_dir_strict` (`File::open(dir)` + `sync_all()`).
- **`Drop` Implementations**: `CasLock::drop` (`flock(LOCK_UN)` -> `proc_lock.unlock_exclusive()`), `CasSharedLock::drop` (`flock(LOCK_UN)` -> `proc_lock.unlock_shared()`), `StagedBatchGuard::drop` (unlinks unpublished `blobs/ingest.tmp.*` on capture abort), `TempPairGuard::drop` (unlinks losing/aborted `.raw`/`.z` staging pair).

---

## 3. Exact Guarantee Matrix (Gate 010-B)

| # | Property | Operation & State | Mechanism | Required Assumptions | Strongest Current Evidence | Tested Failures | Untested Failures | Classification |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| 1 | **Process-crash recoverability** | Capture, restore, undo, post-commit cleanup, recovery | `RestoreTxJournal` v2 WAL + `flock` kernel release + `recover_restore_tx_journal` | OS preserves completed syscalls in page cache across process death | Real OS `SIGKILL` subprocesses across 14 boundaries (`cas_transaction_tests`, `cas_workspace_tx_tests`, `cas_persistence_proof_tests`) | `SIGKILL` at staging, backup loop, publish `hit=2`, pre-snapshot compound, post-commit cleanup, undo | OOM killer under memory pressure | **Empirically tested (macOS APFS)** |
| 2 | **OS-crash recoverability** | Same as #1 across kernel panic / reboot | `sync_all()` + `sync_dir_strict()` + manifest-before-blob-GC ordering + unconditional recovery ancestor dir syncs | Filesystem honors `F_FULLFSYNC`/`fsync` ordering on files & parent directories | Source-verified ordering graphs + real `cas_telemetry` sync counts + `tx_recovery_pre_sync` test | Injected sync/IO errors, interrupted recovery sync barrier | Live VM hard reset / kernel panic | **Conditional (ordering proven in source; live VM reset UNVERIFIED)** |
| 3 | **Power-loss durability** | Committed snapshots, manifests, journals, restored files | macOS `File::sync_all()` (`F_FULLFSYNC` fallback `fsync`); Linux `fsync` | Honest drive write-cache barrier (FUA / flush) + local journaled FS | Source contract inspection + measured APFS `F_FULLFSYNC` latency (`~4.8 ms/file`) | None at hardware/block layer | Sudden host power loss, `dm-flakey`/`dm-log-writes`, volatile write cache | **Conditional / UNVERIFIED at hardware layer** |
| 4 | **Per-file operation atomicity** | Single restored/published file or manifest | Temp + `sync_all()` + `renameat` + `linkat` old inode backup | Local POSIX atomic `renameat` on same filesystem (`st_dev`) | Uncooperative reader observed `0` `ENOENT`/I/O errors across `218,344` polls | Concurrent uncooperative reader during 8 restore toggles | Non-hardlink FS fallback (`rename` backup introduces `ENOENT` window); NFS/SMB | **Proven on local POSIX FS with hardlinks** |
| 5 | **Journal state-transition atomicity** | `.restore.staging.json` replacement | Temp `.restore.staging.tmp.*` + `sync_all()` + `rename()` + `sync_dir_strict(cas_root)` | Atomic same-dir `rename` + `fsync(cas_root)` | Coexisting valid journal + truncated `.restore.staging.tmp.*` recovery test | Truncated temp, truncated JSON, version mismatch, contradictory fields | Torn single-sector overwrite without atomic rename | **Proven (process crash); conditional (power loss)** |
| 6 | **Recovery idempotence** | `recover_restore_tx_journal` repeated from any reachable state | Pure disk-state inspection (`inspect_leaf` + SHA-256 + `(dev,ino)` same-inode check) | Filesystem metadata reflects completed ops | Triple-recovery & multi-fault tests (`0` actions on clean re-run) | Repeated runs from `Staged`, `BackedUp`, `Publishing`, `RollingBack`, `Committed` | Concurrent external mutation during recovery | **Proven & empirically tested** |
| 7 | **Recovery convergence** | Interrupted recovery restarted until terminal state | Strict progress per step + unconditional ancestor `sync_rel_dir` before journal unlink | Underlying FS ops eventually succeed | Interrupted recovery across all 7 recovery mutation boundaries (`cas_persistence_proof_tests`) | `Staged`, `RollingBack`, Step 1, Step 2, Step 3 (`file->dir` & `dir->file`), `pre_sync` (3-level deep), `Committed` | Permanent `EIO`/`EROFS` (fails closed without deleting journal) | **Proven & empirically tested** |
| 8 | **Cooperative reader isolation** | `read_transaction`, `diff_between`, `load_recent_receipts` | `CasSharedLock` (`flock(LOCK_SH)`) + `acquire_clean_shared_lock` upgrade | All participating readers use `WorkspaceSnapshotCas` APIs; callbacks non-reentrant | `0 / 239` mixed reads during concurrent restores; 4 pre-opened OS readers racing after `SIGKILL` (`0` mixed reads) | Live concurrent restores, post-`SIGKILL` mid-cutover race | Re-entrant callback (self-deadlocks); NFS advisory `flock` | **Proven & empirically tested (local OS)** |
| 9 | **Uncooperative reader visibility** | External processes reading workspace directly via `fs::read` | **NOT PROVIDED** (in-place POSIX directory) | N/A | Empirically disproved: `561 / 218,344` (`0.257%`) mixed-generation observations (`0` errors) | Concurrent 8-round toggle restore | N/A | **Unsupported (proven NOT provided)** |
| 10 | **Cross-process serialization** | All writers & cooperating readers on same `cas_root` | `ReleasableProcessRwLock` + OS `flock(LOCK_EX\|LOCK_SH)` on `<cas_root>/.cas.lock` | Local OS `flock` support (`#[cfg(unix)]`) | Real OS `SIGKILL` holding `LOCK_EX`/`LOCK_SH` + 3-process schedule + 4-process upgrade race | Process death holding locks, concurrent capture/restore/undo | Windows (`flock` is no-op — UNVERIFIED); NFS/SMB | **Proven on Unix local FS; UNSUPPORTED on Windows** |
| 11 | **Storage-capacity admission correctness** | Logical bytes in `blobs/` + `manifests/` (`<= max_cas_bytes`) | `CasBudgetLedger` (`committed + reserved + staged <= max_cas_bytes`) + `BudgetedWriter` + `json_escaped_max` + `extra_pins` | Enforces **logical bytes (`meta.len()`)**, NOT physical filesystem blocks or free disk capacity | Exact disk parity check (`accounted == actual_cas_disk_bytes`), 250-control-byte label test, compound `SIGKILL` test | Tight budget, multi-file infeasible, JSON escaping, compound `SIGKILL`, 6-process admission | Physical APFS/ext4 block overhead, kernel `ENOSPC`/`EROFS` | **Proven for logical bytes under `CasLock`** |
| 12 | **Namespace confinement during recovery** | Workspace operations during `open()`, `reconcile()`, `restore`, `undo`, `capture`, `read_transaction` | Caller-pinned `ConfinedWorkspaceDir` (`*at` + `O_NOFOLLOW` + `st_dev == root_dev`); `open()` fails closed if `confined=None` | Supported macOS/Linux target; root ancestor path trusted at initial `open` | Parent/intermediate/leaf/walker symlink swaps, root swap, cross-workspace journal escape (`ws_a` valid AND missing) | All workspace symlink/root/cross-ws attacks + 300-subdir `EMFILE` | Live Linux host execution; Windows fails closed (`CAS_CONFINEMENT_UNSUPPORTED`) | **Proven on macOS; fail-closed on unsupported OS** |

---

## 4. Durable Happens-Before Ordering Graphs (Gate 010-C)

1. **CAS Object Creation & Publication** (`workspace_cas_codec.rs`, `workspace_cas.rs`):
   `openat(ws_file, O_NOFOLLOW)` -> `stream hash + compress into blobs/ingest.tmp.*` -> `verify_source_unchanged(fd + confined recheck)` -> `header write` -> `f.sync_all()` (`stage_sync`) -> `fs::rename(tmp, blobs/<sha>)` (`blob_publish_rename`) -> `sync_dir_strict(blobs/)` (`blob_dir_sync`).
   *Justification*: `f.sync_all()` precedes `rename` so no committed blob directory entry points to zeroed/partial data; `sync_dir_strict(blobs/)` precedes manifest publication so no committed manifest references an unsynced blob entry.
2. **Snapshot Capture & Eviction** (`workspace_cas.rs`, `workspace_cas_storage.rs`):
   `(all blobs published & blobs/ synced)` -> `create_new(manifests/.tmp_*)` -> `write_all(json)` -> `f.sync_all()` -> `fs::rename(.tmp_*, manifests/<ts>_<id>.json)` -> `sync_dir_strict(manifests/)` -> *(if eviction needed)* `fs::remove_file(evicted_manifest)` (before `manifests.remove`) -> **`sync_dir_strict(manifests/)`** -> `gc_unreferenced_blobs` -> `sync_dir_strict(blobs/)`.
   *Justification*: Manifest unlink is durably synced in `manifests/` *before* any orphan blob is unlinked, eliminating dangling committed manifests on OS crash.
3. **Restore & Undo Transaction** (`workspace_restore_tx.rs`):
   `recover_restore_tx_journal` -> `Inventory (confined.inspect_leaf + required_old_hashes for !force undo)` -> `persist_restore_tx_journal(Staged)` -> `(for each target: create_file_excl -> decode+SHA256 -> f.sync_all())` -> `capture_pre_snapshot(extra_pins, reclaim=false)` -> `conflict_check (verify_root_identity + SHA-256)` -> **`persist_restore_tx_journal(BackedUp)` [WAL BEFORE MUTATION]** -> `(linkat overwritten / renameat+prune removed -> sync_rel_dir)` -> `persist_restore_tx_journal(Publishing)` -> `(for each target: renameat(stg, rel))` -> `sync_rel_dir(all created_dirs + parents + pub_dirty_dirs)` -> **`persist_restore_tx_journal(Committed)` [LINEARIZATION POINT]** -> `(unlink backups -> sync_rel_dir("") -> remove_restore_tx_journal)`.
4. **Journal Creation & Replacement** (`workspace_restore_journal.rs`):
   `create_new(.restore.staging.tmp.*)` -> `write_all(json)` -> `f.sync_all()` -> `fs::rename(tmp, .restore.staging.json)` -> `sync_dir_strict(cas_root)`.
5. **Rollback & Recovery Cleanup** (`workspace_restore_tx.rs`):
   `cleanup_journal_tmp_files` -> `open_file_nofollow` -> `validate_restore_tx_journal` -> `verify_root_identity` -> *(if BackedUp/Publishing)* `persist_restore_tx_journal(RollingBack)` -> `Step 1 (unlink uncommitted new files matching target_sha256 + staged temps)` -> `Step 2 (rmdir created_dirs deepest-first)` -> `Step 3 (verify backup SHA-256 -> same-inode unlink OR atomic renameat)` -> **`collect_all_recovery_sync_dirs` (root + ALL ancestor prefixes) -> `sync_recovery_dirs`** -> `remove_restore_tx_journal(cas_root)`.
6. **Receipts Persistence** (`workspace_cas_storage.rs`):
   - Append path: `O_NOFOLLOW` open -> heal missing trailing `\n` if prior write was torn -> `writeln!` -> `f.sync_all()` -> *(if newly created)* `sync_dir_strict(cas_root)`.
   - Compaction path: `open_file_nofollow` read (fail-closed on non-`NotFound` error) -> `create_new(.receipts.jsonl.tmp.*)` -> `write_all` -> `f.sync_all()` -> `fs::rename` -> `sync_dir_strict(cas_root)`.
7. **Budget Ledger Accounting** (`workspace_cas_tx.rs`, `workspace_cas_storage.rs`):
   In-memory `CasBudgetLedger` is derived fresh on every `capture_snapshot` from `committed_cas_bytes_locked` *after* `reconcile_cas_with_pins_locked` cleans all orphaned `.tmp.` / `.tmp_*` / unreferenced blobs. No separate persisted accounting ledger file exists that can drift from disk.

---

## 5. Ambiguous Syscall Outcomes (Gate 010-D)

| Operation | Ambiguous Outcome (Effect Applied, Caller Sees Error/Crash) | Deterministic Non-Destructive Resolution |
| :--- | :--- | :--- |
| **Journal `rename(tmp, .restore.staging.json)`** | Rename succeeded on disk before crash (new state durable) OR did not (old state durable + leftover `.restore.staging.tmp.*`). | `cleanup_journal_tmp_files` removes leftover `.tmp.*`; recovery inspects exact durable `.restore.staging.json` state. |
| **Phase 4B `linkat(rel, bak)` / `renameat(rel, bak)`** | Entry `i` may be (a) unattempted (`bak` absent, `rel` has `old_sha`), (b) hardlinked (`bak` & `rel` share `(dev,ino)`), or (c) moved (`bak` has `old_sha`, `rel` absent). | Because `BackedUp` WAL is persisted *before* Phase 4B, Step 3 resolves (a) verify `rel == old_sha`, (b) `same_inode` -> `unlink(bak)`, (c) `renameat(bak, rel)` — all 3 idempotent and non-destructive! |
| **Phase 5 `renameat(stg, rel)`** | Target may hold `old_sha` (`stg` still present) OR `target_sha256` (`stg` consumed). | `RollingBack` unlinks `stg` if present, never unlinks backed-up `rel` before verifying `bak`, and atomically restores `bak -> rel` (or unlinks newly-added `rel` only when `actual_sha == target_sha256`). |
| **Directory creation (`mkdirat`) / pruning (`unlinkat AT_REMOVEDIR`)** | Partial nested chain created or pruned before crash. | `planned_created_dirs` is persisted before `Staged`; Step 2 ignores `ENOENT`/`ENOTEMPTY`/`ENOTDIR`; Step 3 `rename_confined(..., create_dst_parents=true)` recreates pruned dirs and `collect_all_recovery_sync_dirs` syncs every ancestor prefix. |
| **Phase 6 post-commit `unlink(bak)`** | Some backups unlinked, one fails (`EIO`/crash). | `Committed` journal stays on disk (`all_clean=false`); next recovery/reconcile/reader unlinks remaining validated private `.heav3ns-cas-tmp-*` backups without rejecting legitimate post-commit edits. |
| **Eviction `fs::remove_file(manifest)`** | Unlink fails (`EPERM`/`EBUSY`) vs succeeds. | Unlink happens *before* `manifests.remove(idx)`, and blob GC is strictly gated on `sync_dir_strict(manifests/)`; live blobs can never be GC'd while a manifest remains on disk. |

---

## 6. Persistent-State Model & 7. Recovery Convergence Proof (Gate 010-E)

### Persistent State Space
A workspace/CAS persistent state is the tuple $S = (J, T_{\text{jtmp}}, T_{\text{stg}}, B_{\text{bak}}, W, D_{\text{new}}, O_{\text{cas}}, M_{\text{cas}}, R)$ where $J \in \{\bot, \text{Staged}, \text{BackedUp}, \text{Publishing}, \text{RollingBack}, \text{Committed}\}$ is `.restore.staging.json`, $T_{\text{jtmp}}$ are `.restore.staging.tmp.*`, $T_{\text{stg}}$ are `.stg.*.heav3ns-cas-tmp-*`, $B_{\text{bak}}$ are `.bak.*.heav3ns-cas-tmp-*`, $W$ is the workspace regular-file map, $D_{\text{new}}$ are newly created directories, $O_{\text{cas}}$ are committed+temp blobs, $M_{\text{cas}}$ are committed+temp manifests, and $R$ is `receipts.jsonl`.

### Preservation Invariant & Convergence Argument
- **Preservation Invariant**: At every reachable state prior to `Committed`, for every pre-existing workspace file $f \in W_{\text{old}}$, at least one intact regular-file copy with $\text{SHA256} = \text{expected\_old\_sha256}(f)$ exists at either $f$ or $\text{bak}(f)$ (and at `Committed`, every target $g \in W_{\text{new}}$ exists at $g$ with synced parent directories).
- **Monotonic Convergence Measure**: Define $\Phi(S)$ as the lexicographic tuple:
  1. Journal phase rank (`Staged|BackedUp|Publishing -> RollingBack` = 1 -> 0; `Committed` = 0),
  2. Count of remaining uncommitted new files + staged temps + `created_dirs` (for `RollingBack`) or remaining backups (for `Committed`),
  3. Count of un-restored backups in $B_{\text{bak}}$,
  4. Journal presence indicator ($1$ if $J \neq \bot$, $0$ if terminal).
  Every successful recovery step strictly decreases $\Phi(S)$ without ever increasing an earlier component; re-running after interruption at any of the 7 mutation boundaries skips completed steps idempotently, unconditionally syncs all ancestor directories (`collect_all_recovery_sync_dirs`), and deletes $J$ only when $\Phi = (0, 0, 0, 0)$ (valid terminal state).
- **Invalid/Contradictory Journals**: `validate_restore_tx_journal` rejects any malformed, version-mismatched, or internally contradictory journal (`CAS_JOURNAL_CORRUPT`) before mutating a single file or directory.

---

## 8. Failure Taxonomy and Crash-Boundary Coverage (Gate 010-F)

| Failure Class | What It Establishes | Disposition in Commission 010 |
| :--- | :--- | :--- |
| **Injected application / syscall error** (`arm_fault`, `arm_hook`) | Deterministic error-path, rollback, conflict, and non-destructive abort handling | **EXERCISED** across 25+ ingestion, restore, undo, cleanup, and all 7 recovery mutation seams (`cas_transaction_tests`, `cas_workspace_tx_tests`, `cas_persistence_proof_tests`). |
| **Real OS Process `SIGKILL`** (`HEAV3NS_CAS_PAUSE_AT` + `child.kill()`) | Process interruption, kernel `flock` release, OS-managed page-cache persistence, multi-process recovery races | **EXERCISED** across 14 boundaries: `stage_write_comp` (cold & compound inside restore), `blob_publish_rename`, `manifest_create`, `manifest_publish_rename`, `manifest_dir_sync`, `gc_or_reconcile`, `restore_sync`, `tx_state_staged`, `tx_backup_move` (`hit=2`), `tx_state_backed_up`, `tx_state_publishing`, `restore_rename` (`hit=2`, restore + undo + 4-reader race), `tx_state_committed`, `tx_post_commit_cleanup` (`hit=2`), plus `LOCK_EX`/`LOCK_SH` crash release. |
| **VM hard reset** | Abrupt guest OS interruption | **NOT TESTABLE IN HOST ENVIRONMENT** (no disposable guest VM provisioned on host; mitigated by source-verified `sync_all`/`sync_dir_strict` ordering, marked conditional in Guarantee Matrix). |
| **Host power interruption / block-layer fault injection** (`dm-flakey`/`dm-log-writes`) | Actual storage controller barrier honesty & write-reordering resilience | **NOT SAFELY TESTABLE ON LIVE MACOS HOST** (requires Linux `dm-log-writes` or hardware power-cut rig; explicitly classified `UNVERIFIED` at hardware layer). |

---

## 9. Platform/Filesystem Contract Matrix & 10. Journal Durability (Gate 010-G)

| Platform / Filesystem | Confinement (`*at` + `st_dev`) | Locking (`flock`) | Sync (`sync_all` + `sync_dir_strict`) | Status |
| :--- | :--- | :--- | :--- | :--- |
| **macOS APFS (local, journaled)** | `openat`/`mkdirat`/`renameat`/`linkat`/`unlinkat`/`fdopendir`/`readdir`, `ENOTDIR`->`ELOOP` symlink probe | `flock(LOCK_EX\|LOCK_SH)` + `ReleasableProcessRwLock` | Rust `sync_all()` uses `fcntl(F_FULLFSYNC)` (fallback `fsync`) | **SUPPORTED & EMPIRICALLY VERIFIED** |
| **Linux ext4/xfs/btrfs (x86_64/x86/aarch64/arm/riscv64)** | Arch-specific `O_DIRECTORY`/`O_NOFOLLOW`/`O_NONBLOCK`/`AT_REMOVEDIR`/`ENOTEMPTY` & `readdir64` (`gnu`) | `flock(LOCK_EX\|LOCK_SH)` + `ReleasableProcessRwLock` | `fsync(2)` (depends on mount barriers & drive write-cache) | **TARGETED IN SOURCE; LIVE EXECUTION UNVERIFIED ON THIS HOST** |
| **Windows / Unlisted OS** | Fails closed (`CAS_CONFINEMENT_UNSUPPORTED`) | No-op (`#[cfg(unix)]` only) | `sync_dir_strict` no-op on non-Unix | **UNSUPPORTED (FAILS CLOSED)** |
| **Network FS (NFS / SMB / FUSE)** | `st_dev` check holds, but server-side rename/link/flock semantics vary | Advisory `flock` non-uniform | Cache-flush semantics server-dependent | **UNSUPPORTED / UNVERIFIED** |

- **Journal Contract (`workspace_restore_journal.rs`)**: JSON v2 (`RESTORE_TX_JOURNAL_VERSION = 2`), atomic temp + `sync_all` + `rename` + `sync_dir_strict(cas_root)`, strict bi-directional `validate_restore_tx_journal`, `open_file_nofollow` read, `(dev, ino)` `root_id` verification, self-contained reconstruction with zero reliance on volatile process memory.

---

## 11. Storage Budget and Lock-Order Invariants (Gate 010-H)

- **Budget Accounting (`CasBudgetLedger` + `ensure_cas_budget_locked`)**: Enforces exact logical bytes (`meta.len()`) of `blobs/` + `manifests/` plus active staging reservations (`committed + reserved + staged <= max_cas_bytes`). Explicitly does **not** equate logical bytes with physical filesystem blocks or available disk free space. Verified byte-for-byte after compound `SIGKILL` (`committed_cas_bytes_locked == actual_cas_disk_bytes`) and with 250-control-byte JSON-escaped labels (`D7`).
- **Lock-Order Graph (Provably Acyclic — 1-Level Per Workspace)**:
  `POOL Mutex (short lookup only, dropped immediately)` -> `ReleasableProcessRwLock (writer-preferring)` -> `flock(cas_root/.cas.lock, LOCK_EX | LOCK_SH)`.
  - `Drop` releases strictly in reverse (`flock(LOCK_UN)` -> `unlock_*`).
  - `acquire_clean_shared_lock` drops `CasSharedLock` completely BEFORE acquiring `CasLock` (no in-place upgrade deadlock), then drops `CasLock` completely BEFORE re-acquiring `CasSharedLock`.
  - Proven across 4 pre-opened OS reader processes simultaneously racing after mid-cutover `SIGKILL` (`cas_persistence_proof_tests.rs:480-538`).
  - **Contractual constraint**: Callbacks supplied to `read_transaction` MUST NOT re-entrantly invoke `WorkspaceSnapshotCas` methods on the same workspace (would self-deadlock on `ReleasableProcessRwLock`).

---

## 12. Performance Measurements (`--release`, Real Atomic `cas_telemetry`) (Gate 010-I)

Reproduced via permanent harness `cargo test --release --test c010_persistence_bench -- --ignored --nocapture` (raw output archived in [`evidence/commission-010/bench_c010_release.txt`](evidence/commission-010/bench_c010_release.txt)):

| Workload | Wall Time | CPU Time | Throughput | Peak RSS | Measured `file_syncs` | Measured `dir_syncs` | Measured `journal_writes` | `linkat_backups` / `staging_bytes` |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | :--- |
| **16 MiB cold mixed ingest** (16 × 1 MiB) | `225.31 ms` | `122.75 ms` | `71.01 MiB/s` | `3.80 MiB` | `17` | `2` | `0` | — |
| **16 MiB warm 94% dedup ingest** (1/16 mod) | `72.48 ms` | `53.75 ms` | `220.74 MiB/s` | — | `2` | `2` | `0` | — |
| **16 MiB large restore** (16 × 1 MiB) | `215.23 ms` | `76.57 ms` | `74.34 MiB/s` | `4.05 MiB` | `22` | `10` | `4` | `16` (`0` B copy) / `16,777,216` B |
| **200 × 4 KiB small-file ingest** | `1,088.91 ms` | — | — | — | `201` | `2` | `0` | — |
| **200 × 4 KiB small-file restore** | `1,339.72 ms` | `364.05 ms` | — | — | `206` | `10` | `4` | `200` (`0` B copy) / `784,000` B |
| **Recovery `Publishing -> RollingBack` (`N=5`)** | `18.96 ms` | — | — | — | `1` | `3` | `1` | — |
| **Recovery `Publishing -> RollingBack` (`N=20`)** | `22.02 ms` | — | — | — | `1` | `3` | `1` | — |
| **Recovery `Publishing -> RollingBack` (`N=100`)** | `32.98 ms` | — | — | — | `1` | `3` | `1` | — |
| **Recovery clean no-op scan** (`1,000` runs) | `14.4 µs / scan` | — | — | — | `0` | `0` | `0` | — |
| **4-thread cooperating `read_transaction`** (`1,000` reads) | `38.85 ms` (`3.33 ms` max) | — | **`25,737.3 reads/s`** | — | `0` | `0` | `0` | — |

*Finding*: Every synchronization count matches the ordering graphs algebraically (`dir_syncs = 10` constant on both 16-file and 200-file restores; `dir_syncs = 3, file_syncs = 1` constant on recovery from $N=5$ to $N=100$). On 200 small files, APFS per-file `F_FULLFSYNC` latency (`~975 ms` of `1,340 ms` wall) dominates CPU (`364 ms`) — no sync barrier was weakened to chase benchmark throughput.

---

## 13. Independent Adversarial Proof Review Findings & Verdict (Gate 010-J)

Full transcript archived in [`evidence/commission-010/reviewer_findings.txt`](evidence/commission-010/reviewer_findings.txt) (Subagent `dda4cfbf-71d1-4444-8f98-b1eda22ee5bd`):
- **Round 1 (`NEEDS_FIX`)**: Identified 9 blocking defects (`D1`–`D9`: dropped recovery dir fsyncs on retry, post-commit edit bricking, incomplete journal semantic validation, `open()` unconfined recovery fallback, manifest unlink error ignoring before blob GC, `Staged` abort cleanup gating, JSON-escaped `est_manifest_bytes`, receipts compaction/torn-line/locking, tight-budget fast-path & walker error propagation) and 6 missing proofs (`MP1`–`MP6`). All 15 items addressed.
- **Round 2 (`NEEDS_FIX`)**: Verified `D2`, `D3`, `D5`–`D9`, `MP1`–`MP6` fixed; caught 2 surgical residual loopholes (`R1`: intermediate ancestor syncs for depth `>= 3` resumed rollback; `R2`: `confined_opt = None` fallback in `reconcile_cas_with_pins_locked`). Both closed and regression-tested.
- **Round 3 Final Verdict**: **`PASS`** (0 blocking defects, 0 blocking missing proofs, all 12 SHA-256 hashes verified).

---

## 14. Every Unresolved Limitation & Documented Assumption

1. **No hardware power-loss / block-layer write-reordering test**: Live `SIGKILL` tests OS process crash; VM hard reset and `dm-log-writes` / power-cut experiments were not performed on this macOS host.
2. **Linux live kernel & Windows**: Linux `*at` FFI constants and `Dirent` layouts are uncompiled/untested on a Linux host in this archive; Windows/unlisted platforms fail closed (`CAS_CONFINEMENT_UNSUPPORTED`).
3. **Uncooperative external POSIX readers & writers**: No workspace-wide atomic visibility for uncooperative readers (`561 / 218,344` mixed reads), no cross-file point-in-time capture isolation against uncooperative writers, and residual post-conflict-check TOCTOU window between Step 4A and Step 5 `renameat`.
4. **Wall-clock `timestamp_ms` ordering & 32-bit `fnv1a_32` workspace key**: A backwards NTP step can reorder snapshots relative to index 0; `cas_root` uses a 32-bit hash of canonical workspace path.
5. **CAS-root `.cas.lock` path-based symlink check**: `acquire_cas_lock`/`acquire_cas_shared_lock` call `reject_if_symlink` before `OpenOptions::open` under mode-`0700` `~/.heav3ns/workspaces/<hash>` (unlike workspace `*at` confinement).
6. **Non-reentrant `read_transaction` closure & unbounded upgrade retry**: Callbacks must not re-enter `WorkspaceSnapshotCas`; `acquire_clean_shared_lock` loops until no pending journal remains.
7. **`hardlink_confined` fallback**: On non-hardlink filesystems, falling back to `rename_confined` introduces a transient `ENOENT` window for uncooperative readers during Phase 4B -> Phase 5.

---

## 15. Exact Acceptance Results for Gates A–L

| Gate | Requirement | Result | Supporting Artifact / Command |
| :--- | :--- | :--- | :--- |
| **A** | Source & call-graph reconstruction | **PASS** | Section 2 + [`evidence/commission-010/environment.txt`](evidence/commission-010/environment.txt) |
| **B** | Precise 12-property guarantee matrix | **PASS** | Section 3 (explicit scope & evidence classification) |
| **C** | Complete durable-ordering graphs | **PASS** | Section 4 (7 graphs; `D1`, `D5`, `R1`, eviction & receipts ordering fixed) |
| **D** | Deterministic ambiguous-outcome handling | **PASS** | Section 5 + `cas_persistence_proof_tests.rs` |
| **E** | Recovery idempotence & convergence | **PASS** | Sections 6–7 + all 7 recovery mutation boundaries tested (`cas_persistence_proof_tests.rs`) |
| **F** | Complete failure-boundary disposition | **PASS** | Section 8 (explicit exercised vs untestable taxonomy) |
| **G** | Supported platform & journal contracts | **PASS** | Sections 9–10 + `workspace_restore_journal.rs` (`D3` bi-directional validation) |
| **H** | Resource & concurrency invariants | **PASS** | Section 11 + exact disk budget parity (`MP3`) + 4-process pre-opened upgrade race (`MP1`) |
| **I** | Performance integrity (real telemetry) | **PASS** | Section 12 + `tests/c010_persistence_bench.rs` + [`evidence/commission-010/bench_c010_release.txt`](evidence/commission-010/bench_c010_release.txt) |
| **J** | Independent adversarial proof review | **PASS** | Section 13 + [`evidence/commission-010/reviewer_findings.txt`](evidence/commission-010/reviewer_findings.txt) (Round 3 **`PASS`**) |
| **K** | Full existing regression suite | **PASS** | `cargo test`, `cd native && swift test`, `joy-check.mjs . --theme strict`, `--doctor`, `node bin/docs-check.mjs` |
| **L** | Reproducible report & evidence archive | **PASS** | `REPORT-010-PERSISTENCE-AND-RECOVERY-PROOF-KERNEL.md` + `evidence/commission-010/` |


---

## 16. Post-011 Final Closure (Orders 1–8 — Exact Final Revision Reconciliation)

> **Why Section 16 Exists**: Commission 011 subsequently modified three core persistence modules (`workspace_cas.rs`, `workspace_cas_storage.rs`, `workspace_restore_tx.rs`), invalidating the Pre-011 Round 3 review verdict in §13. Under the Post-011 Correctness Closure directive, zero gates inherited Pre-011 `PASS`. Every defect below was first reproduced as a **failing-first** test on the unmodified frozen baseline ([`failing_first_reproductions.txt`](evidence/commission-010-post-011/failing_first_reproductions.txt)), fixed with minimal surgical patches, proven across 8 compound failure schedules, and re-verified against one exact final source revision ([`post-fix/final_manifest.json`](evidence/commission-010-post-011/post-fix/final_manifest.json)).

### 16.1 Exact Post-Fix Source Revision & Before/After SHA-256 Manifest
- **Base Git Commit**: `c580759ba993823eef13fe86bd21dc3f390d81b2` (`main`) · **Historical Preservation**: 48/53 frozen baseline files untouched (`4` Rust production modules + `REPORT-010` = `5` modified from baseline; `evidence/commission-010/*`, `evidence/commission-011/*`, `REPORT-008`, `REPORT-009`, `REPORT-011` verified 100% identical SHA-256).

| Source / Test Module | Frozen Post-011 Baseline SHA-256 | Post-Fix Final SHA-256 | Lines (`< 800`) |
| :--- | :--- | :--- | ---: |
| `src/infrastructure/workspace_cas.rs` | `a5fd9a38125d587da9f5e8b23bf8f1de6837dd5df5e549abce551e7d5d6a995e` | `e0f8340264b542dc6cd8de3b3886364e08fbe85b4a9e1a12852a7b13275fedeb` | `785` |
| `src/infrastructure/workspace_cas_storage.rs` | `b66fa888fd52e93220775e79daa0e33a3e5ea27df1b1e1f35f5edbbc79203134` | `6ca3dcd83fa77eeea900ce09dd0ef0909dfce17d317ca84e28a4efacf9c62cab` | `799` |
| `src/infrastructure/workspace_restore_journal.rs` | `550a1144c126ec14c31158a719df35764e5a4d3ebd2884cdee2493c2516a67ca` | `49a3e41dce03634e89a7d7e2209e9a3465fbba0372809e30b2bcb2408573a12d` | `255` |
| `src/infrastructure/workspace_restore_tx.rs` | `65613773bb79a2668adb070325f8506b716e5cc62435e7b8e9df0bf43fe8f66f` | `c3a5fcefd4220ac2586dafeb84622692c69ab9e369f2d64f6ca8c7a4bd1a5c45` | `662` |
| `src/infrastructure/workspace_cas_codec.rs` | `0e2a2006bbb77f50122515031f167315cb6e696e0e47d5841f7b8a604f7fda3a` | *(unchanged)* | `765` |
| `src/infrastructure/workspace_cas_tx.rs` | `0f6bc7461e7f1f26b2f101dd1e8f021177db1e6bbd7ab46cc0c65a17379336d3` | *(unchanged)* | `467` |
| `src/infrastructure/workspace_fs_confined.rs` | `d43bb64b96a6c92667d6fca4495a18a4fe8d9c6a6f01a57e12bc7070280044d5` | *(unchanged)* | `667` |
| `src/core/cas_c010_post011_tests.rs` | *(new permanent suite)* | `cb1a7c47bf432674b5f8b9508fdde8bdbdb68d3d7df25e63a2a725835ef6aba8` | `650` |
| `src/core/mod.rs` | *(test module wiring)* | `1543ad13fd0ff49329ab8fddae2d6f167f8980a243c2140bf57dcdebc8b6ec3d` | `87` |

### 16.2 Post-011 Defect Closure & Rejected Non-Defects
- **Fix A (`C010-D2` — Illegal `Committed -> RollingBack` on `cas_root` dir-sync failure)**:
  - *Root cause*: `workspace_restore_tx.rs` persisted `RestoreTxState::Committed` inside the `pub_phase` closure; when `sync_dir_strict(cas_root)` failed after `fs::rename` had already published `Committed` (reproduced with real kernel `EACCES` via `chmod(cas_root, 0o300)`), `pub_phase` returned `Err`, overwriting `Committed` with `RollingBack` and reverting the workspace to `"OLD-A"`.
  - *Fix*: Added `JournalPersistError::{BeforeRename, AfterRenameDirSync}` and `persist_restore_tx_journal_checked` in `workspace_restore_journal.rs:58-113` (`journal_write_before_rename`, `journal_dir_sync`). Split Phase 5 in `workspace_restore_tx.rs:564-648`: Phase 5A executes workspace renames + `sync_rel_dir` under `Publishing`; Phase 5B calls `persist_restore_tx_journal_checked(Committed)`. `BeforeRename` rolls back cleanly (`Publishing -> RollingBack`, strictly pre-linearization while exclusive `CasLock` is held and caller has not received `Ok`). `AfterRenameDirSync` performs **ZERO rollback**, preserves `.restore.staging.json (Committed)` and ALL `.bak.*` backups untouched, and returns `Err("CAS_COMMIT_DURABILITY_AMBIGUOUS: ...")`. Full 12-outcome state machine in [`blocker2_state_machine.md`](evidence/commission-010-post-011/blocker2_state_machine.md).
- **Fix B (`C010-D3a` — `reconcile_cas_with_pins_locked` swallowed directory sync errors & C2.1 retry barrier)**:
  - *Fix*: Changed `reconcile_cas_with_pins_locked` and `reconcile_cas_locked` (`workspace_cas_storage.rs:403-544`) to return `Result<(Vec<(PathBuf, CasSnapshotManifest)>, CasReconcileStats), String>`, strictly propagating `gc_or_reconcile`, `reconcile_manifests_dir_sync` (aborting strictly **before** blob GC on failure), `reconcile_cas_root_dir_sync`, and `reconcile_blobs_dir_sync` via `sync_dir_strict` (`?`). Closed the Order 8 Round 1 retry-barrier loophole via `list_unreferenced_blob_paths_locked`: whenever `!orphan_blobs.is_empty()` and `!manifests_synced`, `reconcile_cas_with_pins_locked` **unconditionally** executes `reconcile_manifests_dir_sync` (`sync_dir_strict(&manifests_dir)`) strictly **before** unlinking any blob (preserving `dir_syncs == 0` on clean no-op reconciles while closing retry-after-sync-error, `open()`, eviction, and post-unlink `SIGKILL` paths). Updated all 3 callers in `workspace_cas.rs` (`open()` remains non-panicking without GC; `reconcile()` and `capture_snapshot_locked_with_pins()` propagate `?`).
- **Fix C (`C010-D3b` — `manifest_dir_sync` fault check result discarded)**:
  - *Fix*: `workspace_cas.rs:533` now chains `cas_fault_check("manifest_dir_sync").and_then(|()| sync_dir_strict(&manifests_dir))?;`.
- **Fix D (`C010-D3c` — `compact_receipts_atomic` under-counted `FILE_SYNCS`)**:
  - *Fix*: `workspace_cas_storage.rs:782-797` adds `cas_fault_check("receipt_compact_sync")?`, records `cas_telemetry::record_file_sync()` strictly **after** `f.sync_all()?` succeeds, and chains `cas_fault_check("receipt_compact_dir_sync").and_then(|()| sync_dir_strict(cas_root))?`.
- **Rejected Non-Defects (Explicitly Unchanged)**:
  - `append_turn_receipt` (`workspace_cas.rs:151-155`): proven auxiliary fire-and-forget best-effort audit log (`-> ()`, outside restore/snapshot/budget invariants; while `AgentEngine::new` at `src/core/engine_state.rs:57` hydrates `self.turn_receipts` via `load_recent_receipts(32)` for post-restart `/undo` UX convenience, snapshots remain 100% durable/restorable via `/restore <snap_id>` and `undo_turn_changes` always validates authoritative on-disk manifests; full proof in [`blocker3_sync_telemetry_analysis.md`](evidence/commission-010-post-011/blocker3_sync_telemetry_analysis.md)).
  - `CasBudgetLedger::release_reservation` (`workspace_cas_tx.rs:252`): exact pre-admission invariant verified; no defect.

### 16.3 Order 6 Compound Failure Schedules & Fixed-Point Convergence (`cas_c010_post011_tests.rs`)
Every schedule asserts full normalized persistent state convergence (`recover(recover(s)) == recover(s)` across workspace file hashes, journal absence, zero temp files, manifests, blobs, logical bytes, and physical APFS `st_blocks * 512`; raw output in [`post-fix/order6_compound_schedules.txt`](evidence/commission-010-post-011/post-fix/order6_compound_schedules.txt)):
1. **Schedule 1 & 3A** (`Committed` rename succeeds, `journal_dir_sync` fails, process alive -> recovery): `CAS_COMMIT_DURABILITY_AMBIGUOUS`, `Committed` + 2 `.bak.*` preserved -> converges to 100% New Gen (`logical=862 B`, `physical=24,576 B`).
2. **Schedule 3B** (Simulated OS-crash drop of unsynced `Committed` rename: `Publishing` restored while New Gen + intact `.bak.*` exist): production recovery converges to 100% Old Gen (`logical=1,307 B`, `physical=36,864 B`).
3. **Schedule 2** (**Real OS subprocess `SIGKILL`** at `HEAV3NS_CAS_PAUSE_AT=journal_dir_sync`, `hit=4`, post-rename `Committed` / pre-dir-sync): crash state inspected (`Committed` + 2 `.bak.*` intact), production `open` + `reconcile` converges to 100% New Gen (`logical=890 B`, `physical=24,576 B`).
4. **Schedule 4** (Double-interrupted recovery: `tx_recovery_committed_step hit=2`, then `tx_recovery_pre_sync hit=1`): journal retained until final ancestor sync succeeds; converges cleanly (`logical=866 B`, `physical=24,576 B`).
5. **Schedule 5** (Incomplete reconcile + C2.1 retry barrier: `reconcile_manifests_dir_sync` fails on Attempt 1 AND AGAIN on Attempt 2 after manifest unlink is in page cache): uniquely referenced `evicted_blob` AND `orphan` blob BOTH survive Attempt 1 and Attempt 2; Attempt 3 completes `manifests/` sync + blob GC and converges (`logical=10,197 B`, `physical=323,584 B`, `40` manifests, `39` blobs).
6. **Schedule 6** (4 **pre-opened** concurrent cooperating `read_transaction` handles exercising `acquire_clean_shared_lock` upgrade during ambiguous `Committed` recovery): `0` mixed-generation reads, all threads observe 100% New Gen (`logical=863 B`, `physical=24,576 B`).
7. **Schedule 7** (Receipt compaction `receipt_compact_sync` + `receipt_compact_dir_sync` failures): `0` leaked `.receipts.jsonl.tmp.*`, prior receipts preserved identically on sync failure, isolated subprocess proves exact `file_syncs = 0` on failure / `1` on compaction / `3` on 3 compactions.
8. **Schedule 8** (Tight budget `40,960 B` overlapping ambiguous `Committed` recovery + planted orphan blob + pinned target `S1`): `S1` survives, orphan reclaimed, `logical_cas_bytes = 33,437 B <= 40,960 B` while `physical_cas_bytes = 49,152 B` (empirically proving logical-vs-physical separation; full 7-class equations & sync matrix in [`post-fix/accounting_and_sync_matrix.md`](evidence/commission-010-post-011/post-fix/accounting_and_sync_matrix.md)).

### 16.4 Updated Post-Fix `--release` Benchmarks (`bench_c010_post011_release.txt`)
Reproduced on the exact final source revision via `cargo test --release --test c010_persistence_bench -- --ignored --nocapture` ([`post-fix/bench_c010_post011_release.txt`](evidence/commission-010-post-011/post-fix/bench_c010_post011_release.txt)):

| Workload | Wall Time | CPU Time | Throughput | Peak RSS | `file_syncs` | `dir_syncs` | `journal_writes` | `linkat_backups` / `staging_bytes` |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | :--- |
| **16 MiB cold mixed ingest** | `265.25 ms` | `124.50 ms` | `60.32 MiB/s` | `4.83 MiB` | `17` | `2` | `0` | — |
| **16 MiB warm 94% dedup ingest** | `84.99 ms` | `64.60 ms` | `188.26 MiB/s` | — | `2` | `2` | `0` | — |
| **16 MiB large restore** | `252.00 ms` | `91.66 ms` | `63.49 MiB/s` | `5.14 MiB` | `22` | `10` | `4` | `16` (`0` B copy) / `16,777,216` B |
| **200 × 4 KiB small-file ingest** | `944.39 ms` | — | — | — | `201` | `2` | `0` | — |
| **200 × 4 KiB small-file restore** | `1,164.77 ms` | `225.23 ms` | — | — | `206` | `10` | `4` | `200` (`0` B copy) / `784,000` B |
| **Recovery `Publishing -> RollingBack` (`N=5/20/100`)** | `18.88 / 23.02 / 46.53 ms` | — | — | — | `1 / 1 / 1` | `3 / 3 / 3` | `1 / 1 / 1` | — |
| **Recovery clean no-op scan** (`1,000` runs) | `16.9 µs / scan` | — | — | — | `0` | `0` | `0` | — |
| **4-thread cooperating `read_transaction`** (`1,000` reads) | `47.89 ms` (`4.87 ms` max) | — | **`20,881.7 reads/s`** | — | `0` | `0` | `0` | — |

### 16.5 Order 7 Verification & Order 8 Independent Review Disposition
- **Order 7 Full Verification** (all exit `0` on exact final revision):
  - `cargo test`: **208 passed; 0 failed; 2 ignored** (subprocess worker entries) ([`order7_rust_tests.txt`](evidence/commission-010-post-011/post-fix/order7_rust_tests.txt))
  - `cd native && swift test`: **312 passed; 0 failed; 4 skipped** ([`order7_swift_tests.txt`](evidence/commission-010-post-011/post-fix/order7_swift_tests.txt))
  - `joy-check.mjs . --theme strict`, `joy-check.mjs . --doctor`, `node bin/docs-check.mjs`: archived in [`order7_governance_checks.txt`](evidence/commission-010-post-011/post-fix/order7_governance_checks.txt)
- **Order 8 Independent Adversarial Review (Subagent `9fd86274-c7bd-4116-8a07-f60af45bfb3d`)**:
  - **Round 1 (`NEEDS_FIX`)**: Verified Fix A (`C010-D2`), Fix C (`C010-D3b`), Fix D (`C010-D3c`), and rejected non-defects; surfaced **Blocking Finding 1** (C2.1 eviction-before-GC retry-barrier bypass in `workspace_cas_storage.rs` when `evicted_any == false` after an interrupted `manifests/` dir-sync) and **Blocking Finding 2** (7 factual doc mismatches).
  - **Round 2 (`FINAL VERDICT: PASS`)**: Independently verified all 53 baseline (`48/53` untouched) + 13 new/evidence SHA-256 hashes on disk, audited all blob GC call sites across the entire persistence kernel, verified the unconditional C2.1 retry barrier + hardened Schedules 5 & 6 + fresh Order 7 logs & `--release` benchmarks, and issued **`PASS`** across all **12 Gates A–L** with **0 blocking findings**. Full transcript archived in [`post-fix/reviewer_findings.txt`](evidence/commission-010-post-011/post-fix/reviewer_findings.txt); final gate dispositions in [`gate_a_l_ledger.md`](evidence/commission-010-post-011/gate_a_l_ledger.md) (all 12 Gates **`INDEPENDENTLY ACCEPTED`**).
