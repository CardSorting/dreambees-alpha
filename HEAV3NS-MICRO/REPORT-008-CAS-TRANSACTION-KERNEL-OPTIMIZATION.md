<!-- [LAYER: UI] -->
# REPORT-008 — CAS Transaction Kernel Optimization (`HEAV3NS-MICRO`)

**Commission**: COMMISSION 008 — CAS Transaction Kernel Optimization  
**Target**: Eliminate redundant restore I/O, enforce pre-write storage admission reservations, prove memory complexity with dual instrumentation, harden source consistency and crash recovery, and certify via independent adversarial review.  
**Independent Adversarial Reviewer Verdict**: **PASS** (after 2 rigorous review rounds uncovering and resolving 2 invariant violations, 7 confirmed defects, and 7 missing-proof gaps).

---

## 1. Exact Baseline & Reproduction Evidence (Gate 1)

- **Branch / HEAD**: `main` @ `c580759ba993823eef13fe86bd21dc3f390d81b2` (with Commission 006 and Commission 007 changes applied).
- **Exact Codec Dependencies (`Cargo.lock`)**:
  - `flate2 = "1.1.11"` (`default-features = false, features = ["rust_backend"]`)
  - `miniz_oxide = "0.9.1"` (pure Rust, zero C FFI)
  - `sha2 = "0.10.9"`
- **Frozen Pre-C008 SHA-256 Baselines**:
  - `src/infrastructure/workspace_cas.rs`: `48a1c92989b506f4991de97acf93cb28347433385951020f55b04aad7098b0c3`
  - `src/infrastructure/workspace_cas_codec.rs`: `0cd5afaa9f3fde56bb769f85f054884af9f7afc275b4e6d3666946bcf8e97f95`
  - `src/infrastructure/workspace_cas_storage.rs`: `43e081aa9fc27f308a7df06ce369aa86601c9fb227d6be86d4629741d95a3ba1`
  - `Cargo.toml`: `d1bec87220db68ff9de68509047b77cfc00f4c3c6dd8a79f6763c1da6b3463dc`
- **Commission 007 Baseline Reproduction (`--release`, macOS APFS, `20 × 1.5 MiB = 31,457,280 B` mixed workspace)**:

| Workload / Metric | Commission 007 Report | Reproduced Pre-C008 Baseline | Delta |
| :--- | ---: | ---: | :--- |
| **30 MiB mixed ingestion** | `95.3 MiB/s` (`207.55 ms` CPU) | `90.0 MiB/s` (`333.52 ms` wall, `202.93 ms` CPU) | Reproduced within run variance |
| **30 MiB mixed restoration** | `68.6 MiB/s` (`258.48 ms` CPU) | `68.1 MiB/s` (`440.66 ms` wall, `259.51 ms` CPU) | Reproduced within 0.7% |
| **16 MiB compressible restore** | — | `100.7 MiB/s` (`158.85 ms`, `134.64 ms` CPU) | 2× full decode + SHA-256 confirmed |
| **16 MiB new-raw v1 restore** | — | `112.0 MiB/s` (`142.79 ms`, `122.46 ms` CPU) | 2× full SHA-256 confirmed |
| **16 MiB legacy-raw restore** | — | `112.3 MiB/s` (`142.47 ms`, `122.06 ms` CPU) | 2× full SHA-256 confirmed |
| **30 MiB warm 95% dedup ingest** | — | `123.8 MiB/s` (`242.23 ms`, `202.84 ms` CPU, `9.75 MB` heap allocs) | Wasted dual-staging on 19 unchanged files |
| **3,000 tiny files restore** | — | `35,298.81 ms` (`1.66 GB` heap churn) | 2 passes + 3,000 `sync_dir` calls |

---

## 2. Complete Before / After Restore Call Graph & Operation Matrix

### Before (Commission 007 — Two Full Traversals + N Directory Syncs)
```
restore_full_snapshot / undo_turn_changes
  ├─ acquire_cas_lock(&self.cas_root)
  ├─ scan_working_tree_hashes()              [1× streaming SHA-256 over live workspace]
  ├─ PASS 1 (REDUNDANT): for each target blob
  │    └─ verify_blob_streaming()            [Read blob + zlib inflate + SHA-256 -> io::sink()]
  ├─ capture_snapshot_locked_with_pins("pre-restore")
  ├─ remove extra workspace files
  └─ PASS 2: for each target blob
       └─ stream_restore_blob_to_file()      [Read blob AGAIN + zlib inflate AGAIN + SHA-256 AGAIN -> tmp -> sync_all -> rename -> sync_dir × N]
```

### After (Commission 008 — Single-Pass Verified Transactional Restore)
```
restore_full_snapshot / undo_turn_changes
  ├─ acquire_cas_lock(&self.cas_root)
  ├─ scan_working_tree_hashes()              [1× streaming SHA-256 over live workspace]
  └─ execute_one_pass_restore_tx()
       ├─ 0. reclaim_restore_staging_journal(&self.cas_root)
       ├─ 1. Pre-validate ALL to_remove + to_restore paths (verify_workspace_target_safe)
       │     Allocate private temp_paths (nearest existing dir) & workspace_root backup_moves
       │     write_restore_staging_journal() [1× atomic journal write + sync_all + sync_dir(cas_root)]
       ├─ 2. SINGLE PASS: for each to_restore blob
       │     └─ stage_restore_blob_to_temp() [Read ONCE + header validate + zlib inflate + SHA-256 + length + zero-trailing check -> tmp -> sync_all]
       ├─ 3. capture_snapshot_locked_with_pins("pre-restore", reclaim_restore_journal=false)
       │     (walk_paths ignores *.heav3ns-cas-tmp-*)
       ├─ 4. Reversible cutover:
       │     ├─ Move to_remove -> workspace_root backup_tmp + prune_empty_parents_under()
       │     ├─ Create target parent dirs (recording created_dirs component-by-component)
       │     ├─ Atomically fs::rename(&tmp, &target) for every verified staged file
       │     │   (on any error: remove created_dirs deepest-first, roll back moved_removals, sync dirty_dirs)
       │     ├─ Unlink moved_removals backups
       │     ├─ sync_dir() ONCE per unique mutated parent directory in dirty_dirs
       │     └─ clear_restore_staging_journal(&self.cas_root)
```

---

## 3. Exact Redundant Traversal Removed (Gate 2)

- **Removed**: The separate pre-flight `verify_blob_streaming` loop in `restore_full_snapshot` and `undo_turn_changes` (formerly reading, decompressing, and SHA-256 hashing every target blob into `std::io::sink()` before `stream_restore_blob_to_file` repeated the exact same work).
- **Replacement Invariant**: Every target blob is decoded, length-checked, trailing-byte-checked, SHA-256-verified, flushed, and `sync_all()`'d into a private sibling temp file (`stage_restore_blob_to_temp`) **before** any workspace file is deleted or overwritten. If file $k$ of $N$ fails verification, `RestoreStageGuard::drop` unlinks temps $1..k$ and returns `Err` with **zero workspace mutation**.
- **Additional Redundant Work Removed**:
  - Deduplicated `sync_dir` calls across restored/removed files (`1` per unique mutated directory instead of $N$).
  - Eliminated duplicate staging writes on warm unchanged/duplicate files (`<= 64 KiB` single-read bounded path + hint-guided `> 64 KiB` cryptographic SHA-256 check).

---

## 4. One-Pass Restore Transaction & Publication Boundary (Gate 3)

- **Staging Boundary**: `stage_restore_blob_to_temp` (`src/infrastructure/workspace_cas_codec.rs`) creates private temp files via `OpenOptions::create_new(true)` in the nearest existing ancestor directory (`allocate_restore_temp_path`), never creating premature empty directories on failure and supporting both `file -> dir` and `dir -> file` transitions.
- **Publication Linearization Point**: `fs::rename(&tmp, &target)` executes only after ALL target temp files are verified and `sync_all()`'d.
- **Crash-Recoverable Journal (`RestoreStagingJournal`)**: `<cas_root>/.restore.staging.json` separates `temp_paths` (unlinked on crash recovery) from `backup_moves: Vec<(orig, bak)>` (restored via `bak -> orig` when `!orig.exists()` on restart), committed with `sync_all()` + `sync_dir(cas_root)` and verified component-by-component against symlinks during `reclaim_restore_staging_journal`.

---

## 5. Storage Reservation Model & Concurrent-Process Proof (Gate 4)

Implemented in `CasBudgetLedger` and `BudgetedWriter` (`src/infrastructure/workspace_cas_tx.rs`) under exclusive `CasLock` (`ReleasableProcessLock` + Unix `flock(LOCK_EX)` on `.cas.lock`):

- **Exact Enforced Measure**: **Logical bytes** (`meta.len()`) of `blobs/` + `manifests/` + active staging reservations (`MAX_WORKSPACE_CAS_BYTES = 128 MiB`, configurable via `with_max_cas_bytes`). Explicitly NOT a physical filesystem block quota.
- **Invariant at Every Observable Point**:
  $$\text{committed} + \text{reserved} + \text{staged} \le \text{max\_cas\_bytes}$$
- **Exact State Transitions**:
  - Pre-staging: `ledger.reserve(req)` reserves `max_staging_bytes_for(raw_len)` (`60 + L` for `L <= 64 KiB`; `(60 + L) + (60 + L + L/1000 + 64)` for `L > 64 KiB` dual staging) BEFORE creating any staging file.
  - During staging: `BudgetedWriter` enforces `written <= reserved` on every `write()`.
  - Stage completion: `ledger.finish_stage(reserved, actual_staged_bytes)` atomically transfers `reserved -= req; staged += actual` (`actual <= req`, zero double-counting or omission).
  - Failure / cancellation: `ledger.release_reservation(req)` releases the reservation and RAII guards unlink temp files.
  - Non-destructive eviction: When `tight_budget` triggers and `manifests.len() > 1`, `capture_snapshot_locked_with_pins` first checks if the current file is already validly deduplicated; if genuinely new, it probes ALL remaining workspace files via zero-disk-write streaming `probe_encoded_size_streaming` to compute exact sequential peak + `est_manifest_bytes` (including `label.len()`) BEFORE calling `ensure_cas_budget_locked`, ensuring committed non-baseline snapshots are NEVER evicted for an infeasible capture, and immediately refreshing `self.snapshots`.
- **Concurrent-Process Proof**: `test_c008_multi_process_concurrent_admission_and_source_mutation` spawns 6 real OS child processes (`Command::new(current_exe)`) racing concurrently against a `96 KiB` budget; asserts `committed <= 96 KiB`, `snapshots.len() > 1` (non-tautological commit progress), `snapshots.len() <= 40`, `0` leaked `.tmp.` files, and 100% streaming SHA-256 integrity across all retained blobs.

---

## 6. Deduplication Identity & Integrity Policy (Gate 5)

- **Canonical Identity**: `SHA-256(original uncompressed bytes)` exclusively. `latest_hints` (`rel -> size` from latest manifest) is ONLY a branch-prediction hint deciding whether to run a streaming SHA-256 check before dual-staging `> 64 KiB` files — metadata is NEVER trusted as identity.
- **Explicit Existing-Object Reuse Policy (`validate_existing_blob_header`)**:
  - **`HCASOBJ` v1 objects**: Bounded 60-byte header validation (`magic`, `version == 1`, `flags == 0`, valid `(encoding, codec_id)`, `raw_len == expected_raw_len`, `file_len == 60 + payload_len`, `raw_sha256 == expected_sha256`). Full payload cryptographic verification occurs on streaming restore/undo; we do NOT promote this 60-byte check as full payload verification during dedup.
  - **Legacy raw objects** (`prefix[0..8] != b"HCASOBJ\0"`): Full streaming `SHA-256` + exact length verification (never reused on length alone). Corrupted legacy raw blobs fail dedup and are automatically healed by re-encoding the clean source file into `HCASOBJ` v1.

---

## 7. Source-Consistency Guarantee & Platform Boundaries (Gate 6)

- **Implemented Detection**: Single stable opened file handle (`open_file_nofollow` using `O_NOFOLLOW`: macOS `0x0100`, Linux `x86`/`x86_64`/`riscv64` `0x20000`, Linux `arm`/`aarch64` `0x8000`) + immediate post-open and post-EOF `verify_source_unchanged` comparing `fstat(fd)` and `lstat(path)` across `(len, mtime_nanos, dev, ino, ctime_sec, ctime_nsec)` + in-loop `raw_len <= initial_id.len` check + `pre_checked_hash == final_sha256` on hint-miss re-reads.
- **Case-by-Case Honesty Matrix**:
  1. Unchanged throughout ingestion -> Consistent, committed.
  2. Modified before open -> Captures post-modification content consistently.
  3. Extended / truncated while being read -> **Detected (`CAS_SOURCE_MUTATED`)**, aborted, zero leaked temps.
  4. Replaced by another inode (`rename`/unlink+create) or deleted while being read -> **Detected (`CAS_SOURCE_MUTATED` / `CAS_SOURCE_UNREADABLE`)**, aborted.
  5. Modified via another hard link (with `ctime`/`mtime`/size change on Unix) -> **Detected (`CAS_SOURCE_MUTATED`)** via `fstat`.
  6. **Same-length in-place overwrite (`pwrite`) within one filesystem timestamp tick** (e.g. HFS+ 1s, FAT32 2s, coarse Linux timer tick) -> **NOT guaranteed detectable** (platform limitation; no portable POSIX point-in-time file snapshot exists without OS-specific filesystem snapshots).
  7. **Non-Unix targets (`#[cfg(not(unix))]`, Windows)** -> `FileIdentity` only compares `(len, mtime_nanos)` (no inode/file-index or ctime); same-size same-mtime replacement is **UNVERIFIED**.

---

## 8. Memory Complexity, Measurements & Instrumentation (Gate 7)

### Exact Analytical Formula
$$\text{total memory} = \underbrace{M_{\text{stream}}}_{\text{bounded per-worker}} + \underbrace{O(F) \text{ metadata}}_{F \le 25{,}000} + \underbrace{O(W) \text{ concurrency}}_{W \text{ concurrent workspaces}}$$
- **Per-blob streaming state ($M_{\text{stream}}$)**:
  - Ingestion: `64 KiB` read chunk + `2 × 64 KiB` `BufWriter` + `~320 KiB` `miniz_oxide` `CompressorOxide` = **`~484 KiB` exact measured heap peak** (constant independent of blob size $N$).
  - Restoration (compressed): `64 KiB` decode chunk + `64 KiB` `BufReader` + `64 KiB` `BufWriter` + `~36 KiB` `InflateState` = **`~210 KiB` exact measured heap peak**.
  - Restoration (raw): **`~68 KiB` exact measured heap peak**.
- **Per-snapshot metadata ($O(F)$)**: Scales linearly with tracked file count $F$ ($\approx 850\text{ B/file}$ for `workspace_files` + `files` `BTreeMap` + `staged_guard` + serialized manifest JSON), hard-capped by `MAX_CAS_TRACKED_FILES = 25,000` ($\le \sim 21\text{ MiB}$ worst-case).
- **Concurrency ($O(W)$)**: `CasLock` serializes writers per workspace; $W$ distinct concurrent workspaces scale linearly at $W \times \sim 485\text{ KiB}$.

### Dual-Instrumented Measurements (`TrackingAllocator` `#[global_allocator]` + `getrusage` `ru_maxrss`, `--release`)

| Workload | Ingest Heap Peak | Ingest Max Single Alloc | Restore Heap Peak | Restore Max Single Alloc | Process Peak RSS |
| :--- | ---: | ---: | ---: | ---: | ---: |
| **1 MiB single blob (comp)** | `484,159` B | `85,196` B | `209,939` B | `65,536` B | `3,162,112` B (`3.02 MiB`) |
| **8 MiB single blob (comp)** | `484,159` B | `85,196` B | `209,939` B | `65,536` B | `3,342,336` B (`3.19 MiB`) |
| **32 MiB single blob (comp)** | `484,161` B | `85,196` B | `209,944` B | `65,536` B | `3,391,488` B (`3.23 MiB`) |
| **64 MiB single blob (comp)** | `484,161` B | `85,196` B | `209,944` B | `65,536` B | `3,424,256` B (`3.27 MiB`) |
| **32 MiB single blob (rand)** | `484,161` B | `85,196` B | `68,408` B | `65,536` B | `3,489,792` B (`3.33 MiB`) |
| **4 concurrent workspaces (32 MiB)** | `1,940,564` B (`4×485 KiB`) | `85,196` B | (combined) | `85,196` B | `5,767,168` B (`5.50 MiB`) |
| **10 files (metadata scaling)** | `359,979` B | `85,196` B | `77,818` B | `65,536` B | `3,047,424` B (`2.91 MiB`) |
| **100 files (metadata scaling)** | `428,943` B | `85,196` B | `199,475` B | `65,536` B | `3,850,240` B (`3.67 MiB`) |
| **1,000 files (metadata scaling)** | `1,106,283` B | `131,072` B | `1,965,419` B | `262,144` B | `6,733,824` B (`6.42 MiB`) |
| **3,000 files (metadata scaling)** | `2,925,935` B | `524,288` B | `5,995,237` B | `524,288` B | `10,371,072` B (`9.89 MiB`) |

---

## 9. Crash-Injection Matrix & Recovery Results (Gate 8)

Implemented in `src/core/cas_transaction_tests.rs` using `#[cfg(test)]` deterministic `arm_fault` and real OS `SIGKILL` (`HEAV3NS_CAS_PAUSE_AT` + `child.kill()`):

| Transaction Boundary | In-Process Fault Test | Real Subprocess `SIGKILL` Test | Verified Post-Recovery State |
| :--- | :--- | :--- | :--- |
| `reservation_update` | PASS | — | Zero staging files, baseline intact |
| `stage_temp_create` (large & small) | PASS | — | Zero `.tmp.` files, reservation released |
| `stage_header_write` | PASS | — | Zero `.tmp.` files, baseline intact |
| `stage_write_raw` (`hit=2` mid-stream & small) | PASS | — | Partial staging unlinked, reservation released |
| `stage_write_comp` (`hit=2` mid-stream) | PASS | **PASS (`SIGKILL`)** | `flock` released, staging reclaimed on `open()` |
| `codec_finalize` (large & small) | PASS | — | Zero `.tmp.` files, baseline intact |
| `stage_sync` (raw-winner, comp-winner & small) | PASS | — | Zero `.tmp.` files, baseline intact |
| `blob_publish_rename` (`hit=2` multi-blob) | PASS | **PASS (`SIGKILL`)** | Remaining temps deleted, orphan 1st blob GC'd |
| `blob_dir_sync` | PASS | — | Published orphan blobs GC'd |
| `manifest_create` | PASS | **PASS (`SIGKILL`)** | Uncommitted blobs GC'd, manifest count unchanged |
| `manifest_publish_rename` | PASS | **PASS (`SIGKILL`)** | `.tmp_*` manifest + orphan blobs reclaimed |
| `manifest_dir_sync` | — | **PASS (`SIGKILL`)** | Committed manifest + referenced blobs valid |
| `gc_or_reconcile` | — | **PASS (`SIGKILL`)** | Idempotent restart reconciliation, all live blobs valid |
| `restore_temp_write` (post-write partial) | PASS | — | Partial workspace temp removed, destination untouched |
| `restore_sync` | PASS | **PASS (`SIGKILL`)** | Original destination & `to_remove` intact, temps reclaimed |
| `restore_rename` (restore, undo, nested `file->a/b/c`) | PASS | **PASS (`SIGKILL`)** | Created dirs removed, `to_remove` rolled back/recovered via `backup_moves`, zero leaked temps |

---

## 10. End-to-End Performance Comparison (Gate 9)

Identical `--release` workloads on macOS APFS before (C007) vs after (C008):

| Workload / Metric | Commission 007 (Before C008) | Commission 008 (After) | Improvement |
| :--- | ---: | ---: | :--- |
| **30 MiB mixed restore throughput** | `68.1 MiB/s` (`440.66 ms`) | **`113.3 MiB/s` (`264.79 ms`)** | **+66.4% throughput (-39.9% wall)** |
| **30 MiB mixed restore CPU** | `259.51 ms` | **`138.27 ms`** | **-46.7% CPU (2× -> 1× pass)** |
| **30 MiB mixed restore heap peak / total** | `511 KB` / `13.94 MB` | **`233 KB` / `2.86 MB`** | **-54.3% peak / -79.5% alloc churn** |
| **16 MiB compressible restore** | `100.7 MiB/s` (`134.64 ms` CPU) | **`154.7 MiB/s` (`70.56 ms` CPU)** | **+53.6% throughput (-47.6% CPU)** |
| **16 MiB new-raw v1 restore** | `112.0 MiB/s` (`122.46 ms` CPU) | **`174.3 MiB/s` (`64.14 ms` CPU)** | **+55.6% throughput (-47.6% CPU)** |
| **16 MiB legacy-raw restore** | `112.3 MiB/s` (`122.06 ms` CPU) | **`176.9 MiB/s` (`63.37 ms` CPU)** | **+57.5% throughput (-48.1% CPU)** |
| **30 MiB cold mixed ingest** | `90.0 MiB/s` (`333.52 ms`) | **`96.4 MiB/s` (`311.16 ms`)** | **+7.1% throughput** |
| **30 MiB warm 95% dedup ingest** | `123.8 MiB/s` (`242.23 ms`, `202.84 ms` CPU, `9.75 MB` allocs) | **`220.6 MiB/s` (`136.00 ms`, `119.64 ms` CPU, `555 KB` allocs)** | **+78.2% throughput, -41.0% CPU, -94.3% alloc churn** |
| **3,000 tiny files restore** | `35,298.81 ms` (`1.66 GB` allocs) | **`19,569.79 ms` (`214.6 MB` allocs)** | **1.80× faster, -87.1% alloc churn** |
| **3,000 tiny files ingest** | `19,407.14 ms` (`1.46 GB` allocs) | **`17,460.59 ms` (`1.06 GB` allocs)** | **-10.0% wall, -27.1% alloc churn** |

*Why restore (`113.3 MiB/s`) remains below pre-C007 unverified `251.7 MiB/s`*: Pre-C007 performed zero SHA-256 verification and zero decompression during restore (`23.75 ms` CPU). Commission 008 performs the irreducible minimum of **1× streaming SHA-256 (`~64 ms` per 16 MiB) + 1× zlib inflate (`~7 ms` per 16 MiB) + per-file `sync_all()` + deduplicated `sync_dir()`** — eliminating 100% of the redundant second traversal while preserving complete cryptographic integrity.

---

## 11. Independent Reviewer Findings & Resolutions (Gate 11)

- **Round 1 (`NEEDS_FIX`)**:
  1. *Invariant violation — destructive eviction on omitted `manifest_len`, unhinted duplicate `>64 KiB`, stale `self.snapshots`*: Fixed by including `est_manifest_bytes`, checking `stream_hash_file` + `validate_existing_blob_header` before eviction on `tight_budget`, and refreshing `self.snapshots` immediately on eviction.
  2. *Defect — `.max(req_bound)` / summed dual-staging bounds / single-shot eviction*: Fixed with sequential peak computation and `validate_existing_blob_header`.
  3. *Defect — `to_remove` pre-validation, unbacked deletion before `restore_rename`, missing `dirty_dirs` sync on error*: Fixed by Phase-1 `to_remove` validation, reversible `backup_moves`, rollback on rename error, and `dirty_dirs` flush on error.
  4. *Defect — multi-handle `.restore.staging.json` overwrite, missing `sync_dir(cas_root)`, conditional journal clear, intermediate symlink checks*: Fixed in `execute_one_pass_restore_tx` and `workspace_cas_tx.rs`.
  5. *Defect — premature `create_dir_all` breaking `file->dir` and polluting workspace on abort*: Fixed via `allocate_restore_temp_path` nearest-existing-ancestor staging.
  6. *Defect — legacy raw dedup length-only check*: Fixed with full streaming SHA-256 verification & healing in `validate_existing_blob_header`.
  7. *Missing proofs*: Fixed with `RestoreWriteGuard`, `hit=2` multi-chunk/multi-blob faults, compressed-winner & small-file faults, `undo_turn_changes` fault, expanded `SIGKILL` points, non-tautological 6-process & `CAS_SOURCE_MUTATED` assertions, and `latest_hints` miss test.
- **Round 2 (`NEEDS_FIX`)**:
  1. *Invariant violation — multi-file infeasible snapshot evicting `S1` & `label.len()` omitted*: Fixed via zero-disk-write streaming `probe_encoded_size_streaming` across all remaining workspace files + `label.len()` in `est_manifest_bytes`.
  2. *Defect — `dir -> file` `EISDIR`, nested `file -> a/b/c.txt` rollback, `SIGKILL` deleting `backup_tmp`*: Fixed by placing `backup_moves` directly in `workspace_root`, pruning empty dirs before rename, component-by-component `created_dirs` rollback, and recovering `backup_moves` (`bak -> orig`) in `reclaim_restore_staging_journal`.
  3. *Defect — Linux `O_NOFOLLOW` `0x20000` wrong on `aarch64`/`arm`*: Fixed with arch-specific constants (`0x20000` on `x86`/`x86_64`/`riscv64`, `0x8000` on `arm`/`aarch64`, `0x0100` on macOS).
- **Round 3 Final Verdict**: **`PASS`**.

---

## 12. Exact Commands & Verification Results (Gate 10)

- `cargo test --quiet`: **180 passed, 0 failed, 0 ignored**.
- `cd native && swift test --quiet`: **PASS** (0 failures).
- `node /Users/bozoegg/Desktop/HEAV3NS-JOY/bin/joy-check.mjs . --theme strict`: **PASS (SOVEREIGN)** — 0 blocking violations, 99% Stability Index.
- `node /Users/bozoegg/Desktop/HEAV3NS-JOY/bin/joy-check.mjs . --doctor`: **Grade B (80% HEALTHY)** — 99% Stability Index.
- `node bin/docs-check.mjs`: **OK** (all required docs, `[LAYER]` tags, and relative links verified).
- Tier 1 Module Size Caps (`< 800` lines): `workspace_cas.rs` (`791`), `workspace_cas_codec.rs` (`796`), `workspace_cas_storage.rs` (`636`), `workspace_cas_tx.rs` (`471`), `cas_transaction_tests.rs` (`550`).

---

## 13. Remaining Unverified Guarantees

1. **Power-loss durability beyond OS `fsync`/`sync_dir`**: A successful `sync_all()` + `sync_dir()` + `rename()` return cannot prove hardware write-cache barrier honesty on unverified storage controllers or sudden power loss; macOS APFS `F_FULLFSYNC` is not invoked explicitly.
2. **Non-Unix (Windows) platforms**: `flock(2)` cross-process locking, `O_NOFOLLOW`, `sync_dir`, and inode/ctime `FileIdentity` fields are `#[cfg(unix)]`-only; Windows cross-process serialization and file-index mutation detection remain **UNVERIFIED**.
3. **Coarse-timestamp filesystems & network filesystems (NFS/SMB/FUSE)**: In-place same-length source writes within one timestamp quantum and non-local `flock`/`rename` semantics remain **UNVERIFIED**.
4. **Physical filesystem block allocation & kernel `ENOSPC`/`EROFS`**: `CasBudgetLedger` enforces logical bytes (`meta.len()`), not physical APFS/ext4 `4 KiB` block allocation; live kernel `ENOSPC`/`EROFS` fault injection remains **UNVERIFIED**.
5. **HCASOBJ v1 dedup payload bit-rot**: On the hot ingestion dedup path, `validate_existing_blob_header` checks the 60-byte header + exact file length (full payload cryptographic integrity is verified during restore/undo, while legacy raw blobs undergo full streaming SHA-256 verification on dedup).
