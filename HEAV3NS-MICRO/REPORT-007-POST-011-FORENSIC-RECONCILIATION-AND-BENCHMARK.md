<!-- [LAYER: UI] -->
# REPORT-007 (Post-011) — Streaming CAS Compression Kernel Forensic Reconciliation & Reproducible Benchmark (`HEAV3NS-MICRO`)

> **Commission**: Commission 007 Post-011 Forensic Reconciliation + Reproducible Performance & Resource Benchmark
> **Starting Foundation**: Commission 010 Independently Accepted Final Revision (`HEAD = c580759ba993823eef13fe86bd21dc3f390d81b2`; all Commission 010 & Commission 011 source/report/evidence archives preserved 100% unchanged)
> **Independent Adversarial Review Status**: **`INDEPENDENTLY ACCEPTED`** (Round 2 `FINAL VERDICT: PASS`, 8/8 audit items PASS, 0 blocking findings, 0 non-blocking advisories, Subagent `138df203-2bb0-40c5-9b9e-36aa50902ae9` — [`reviewer_findings.txt`](evidence/commission-007-post011/reviewer_findings.txt))
> **Evidence Archive**: [`evidence/commission-007-post011/`](evidence/commission-007-post011/baseline_manifest.json)
> **Historical Record Note**: Standalone original `REPORT-007` and `evidence/commission-007/` are **ABSENT** from this repository checkout. No historical evidence was fabricated; historical pre-streaming and initial C007 figures cited in §8 are explicitly labeled as archived historical reported numbers.

---

## 1. Starting & Final Revisions, Environment, and Exact Source Changes

- **Repository / Branch / Base Commit**: `/Users/bozoegg/Desktop/HEAV3NS-MICRO` · `main` · `c580759ba993823eef13fe86bd21dc3f390d81b2` (no submodules).
- **Host / Kernel / Filesystem**: `Darwin 25.5.0` (`arm64`, Apple M1 Pro, 10 cores, 16 GiB RAM), macOS `26.5.1 (25F80)`, local journaled APFS (`460 GiB` total, `56 GiB` available, 4 KiB blocks). Full capture in [`environment.txt`](evidence/commission-007-post011/environment.txt).
- **Toolchains & Codec Crates**: `rustc 1.88.0`, `cargo 1.88.0`, `Apple Swift 6.3`, `flate2 = "1.1.11"` (`rust_backend` / `miniz_oxide 0.9.1`), `sha2 = "0.10.9"`.
- **Preservation Verification**: **`62 / 64`** frozen baseline files in [`baseline_manifest.json`](evidence/commission-007-post011/baseline_manifest.json) remained **100% byte-for-byte unchanged** — including ALL four Commission 010 modified Rust modules (`workspace_cas.rs`, `workspace_cas_storage.rs`, `workspace_restore_journal.rs`, `workspace_restore_tx.rs`), `REPORT-008/009/010/011`, `evidence/commission-010/`, `evidence/commission-010-post-011/`, and `evidence/commission-011/`.

| File | Before SHA-256 (Baseline) | After SHA-256 (Final) | Lines (`< 800`) | Purpose |
| :--- | :--- | :--- | ---: | :--- |
| [`src/infrastructure/workspace_cas_codec.rs`](src/infrastructure/workspace_cas_codec.rs) | `0e2a2006bbb77f50122515031f167315cb6e696e0e47d5841f7b8a604f7fda3a` (`765`L) | `82e129c1845978880c424ceb631f9c159a442b0443f11805804ac648f5cff270` | `733` | **Only production change**: R2 surgical fix upgrading `validate_existing_blob_header` to full O(1) streaming cryptographic verification (`verify_blob_streaming`) across all 6 hot-dedup sites |
| [`src/core/mod.rs`](src/core/mod.rs) | `1543ad13fd0ff49329ab8fddae2d6f167f8980a243c2140bf57dcdebc8b6ec3d` (`87`L) | `dbe306b8f578fade93ecc50d6ad928d52ac72d7ca8e6d59c00548844de37bb4c` | `89` | Register `#[cfg(test)] pub mod cas_c007_post011_tests;` |
| [`src/core/cas_c007_post011_tests.rs`](src/core/cas_c007_post011_tests.rs) | *(new)* | `ccc433469da14c78104b09fe2fe128fbe80f34f020fc4b939c05e7c4898d44a9` | `541` | Permanent R1–R4 regression, corruption, `FileIdentity`, `EACCES`, and real `SIGKILL` tests |
| [`tests/c007_reconciled_bench.rs`](tests/c007_reconciled_bench.rs) | *(new)* | `11188dffe378486f400da6822e020fad4f3abbd06633beedd9f05f6998598659` | `799` | Reproducible `--release` benchmark harness (20 workload rows, isolated child Peak RSS, JSON export) |

Full cryptographic inventory in [`final_manifest.json`](evidence/commission-007-post011/final_manifest.json) and complete call graph in [`source_call_graph.md`](evidence/commission-007-post011/source_call_graph.md).

---

## 2. Four Commission 007 Residual Dispositions & Evidence

Full forensic breakdown in [`residual_reconciliation.md`](evidence/commission-007-post011/residual_reconciliation.md):

| Residual | Classification | Production Edit? | Summary of Source & Empirical Proof |
| :---: | :--- | :---: | :--- |
| **R1** (Transient staging-disk high-water) | **Documented Architectural Boundary (Non-Defect)** | **NO** | `L <= 64 KiB` writes a single `.obj` temp (zero coexistence). `L > 64 KiB` dual-stages `.raw` + `.z` under pre-write `CasBudgetLedger::reserve(max_staging_bytes_for(L))` (`2L + floor(L/1000) + 184`), enforced per-write by `BudgetedWriter`. Live `codec_finalize` hook measured `tmp_files=2`, `logical=273,660 B <= 547,657 B`, APFS `physical=274,432 B`. Tight raw-only budget rejected pre-write (`CAS_BUDGET_EXCEEDED`, `0` temps). Real subprocess `SIGKILL` at `codec_finalize` stranded 2 temps (`932,538 B` logical / `937,984 B` physical) and `open()` + `reconcile()` reclaimed both to a verified fixed point. |
| **R2** (Compressed `HCASOBJ` v1 hot-dedup integrity) | **Demonstrated Defect -> Surgically Fixed** | **YES** (`workspace_cas_codec.rs` ONLY) | Previously `validate_existing_blob_header` checked only 60 header bytes for `HCASOBJ` v1 (while doing full SHA-256 on legacy raw). Failing-first test proved payload bit-flips and zeroed payloads on compressed & raw `HCASOBJ` v1 blobs were silently accepted as valid dedup hits across all 6 hot-dedup sites, causing `capture_snapshot` to return `Ok` while later `restore_full_snapshot` failed with `CAS_DECOMPRESS_FAILED`. Surgical fix replaced header-only check with `verify_blob_streaming(blob_path, expected_sha256, Some(expected_raw_len))`: all 4 integrity layers (identity, 60B header, full zlib inflate + zero trailing bytes, full raw SHA-256) now run symmetrically across HCASOBJ v1 compressed, HCASOBJ v1 raw, and legacy raw in O(1) memory with automatic atomic self-healing. |
| **R3** (`FileIdentity` limitations) | **Documented Platform/POSIX Limitation (Non-Defect)** | **NO** | `FileIdentity` (`len, mtime_nanos, dev, ino, ctime_sec, ctime_nsec`) is strictly a concurrent-mutation detector — NEVER a CAS content identity authority (`SHA-256(bytes read)` always governs identity). On macOS APFS: mid-stream same-length `pwrite`, `pwrite` + restored `mtime` (caught by `ctime`), and same-`mtime` atomic `rename` (caught by `ino`) all returned `CAS_SOURCE_MUTATED`; `0/100` APFS same-tick collisions; concurrent 512 KiB hammer yielded `15/15` caught, `0` leaked temps, 100% valid blobs. Residual coarse-clock same-tick overwrite limitation (HFS+ 1s, FAT32 2s, coarse Linux clock) and fail-closed non-Unix boundary (`CAS_CONFINEMENT_UNSUPPORTED`) are explicitly documented. |
| **R4** (Platform & crash boundaries) | **Verified Where Host Supports + Explicitly Classified Matrix (Non-Defect)** | **NO** | Real kernel `EACCES` on read-only `blobs/` and `manifests/` (`chmod 0o500`, unprivileged `EROFS`-analog), 5 codec fault seams, and 16 real OS subprocess `SIGKILL` boundaries across C007–C011 all passed with 0 leaked temps and fixed-point recovery. Live `ENOSPC`/`EROFS` mounts, Linux live execution, Windows, NFS/SMB/FUSE, hardware power loss, and VM hard reset are explicitly classified in §5. |

---

## 3. Original Failing-First Results vs Corrected Regressions

- **Original Failing-First Output (100% Unmodified Production Code)**: [`failing_first_reproductions.txt`](evidence/commission-007-post011/failing_first_reproductions.txt) (`3 passed; 1 failed`, exit `101`):
  - `repro_c007_r2_corrupted_hcasobj_hot_dedup_integrity` **FAILED** on unmodified `workspace_cas_codec.rs`:
    `R2 DEFECT: corrupted HCASOBJ v1 COMPRESSED (>64KiB) blob was accepted as dedup hit and NOT healed!: "CAS_DECOMPRESS_FAILED: corrupt deflate stream"`.
- **Corrected Post-Fix Regressions**: [`corrected_regressions.txt`](evidence/commission-007-post011/corrected_regressions.txt) (`OVERALL_RC=0`):
  - `cas_c007_post011_tests`: **4 passed; 0 failed; 1 ignored** (`C007_P11_R2_ALL_DEDUP_PATHS_HEALED: OK`, covering all 6 hot-dedup sites, compressed `<=64 KiB` zeroed payload, compressed `>64 KiB` bit-flip, raw `HCASOBJ` v1 bit-flip, tight-budget dedup, post-dual-stage dedup, publication, and legacy raw symmetry).
  - `cas_streaming_tests`: **6 passed; 0 failed**.
  - `cas_transaction_tests`: **6 passed; 0 failed**.

---

## 4. Storage Accounting Equations & Recovery Fixed-Point Proofs

Full derivation in [`storage_accounting.md`](evidence/commission-007-post011/storage_accounting.md); full multi-suite crash/recovery evidence in [`crash_and_recovery_schedules.txt`](evidence/commission-007-post011/crash_and_recovery_schedules.txt) (`OVERALL_CRASH_RECOVERY_RC=0` across C007, C009, C010, C010-post011, and C011 suites):

- **Per-File Logical Staging Bound** (`max_staging_bytes_for`):
  $$S_{\text{req}}(L) = \begin{cases} 60 + L & L \le 65{,}536\text{ B} \\ 2L + \lfloor L/1000 \rfloor + 184 & L > 65{,}536\text{ B} \end{cases}$$
- **Single-Workspace Batch Logical High-Water** (serialized by `CasLock`, $W_{\text{same}} = 1$):
  $$H_{\text{logical, batch}} = B_{\text{committed}} + \max\!\left(\max_{1 \le k \le N_{\text{new}}}\!\left(\sum_{j=1}^{k-1} E_j + S_{\text{req}}(L_k)\right),\; \sum_{j=1}^{N_{\text{new}}} E_j + M_{\text{json}}\right) \le B_{\max}$$
- **Multi-Workspace Global Logical High-Water**: Additive across $W$ distinct workspaces ($\sum_{w=1}^{W} H_{\text{logical, batch}}(w)$).
- **Physical APFS Block Allocation (`st_blocks * 512`)**: Strictly separated from logical `CasBudgetLedger` (`meta.len()`). Empirically observed up to **`12.57x`** physical/logical ratio on `200 × 4 KiB` compressed files (`67,106 B` logical vs `843,776 B` physical) and **`1.002x–1.004x`** on `1.5–2 MiB` files.
- **Recovery Convergence**: `assert_c007_fixed_point` proves `recover(recover(s)) == recover(s)` with 0 leaked temp files and exact `committed_cas_bytes_locked == logical_cas_bytes` after `R1` `SIGKILL` at `codec_finalize`, `R2` self-healing, and `R4` `EACCES` read-only directory failures.

---

## 5. Platform & Filesystem Guarantee Boundary Matrix (Residual R4)

| Boundary | Disposition | Evidence |
| :--- | :--- | :--- |
| Local macOS 26.5.1 ARM64 APFS (streaming codec, dual-staging, full R2 dedup healing, `*at` confinement, `flock`, `F_FULLFSYNC`, `chmod 0o500` `EACCES`) | **Verified on current host** | `verification_results.txt`, `benchmark_raw_results.json` |
| Codec / manifest / journal / recovery write, sync, and rename error seams | **Verified through deterministic fault seams** | `cas_c007_post011_tests`, `cas_transaction_tests`, `cas_c010_post011_tests` |
| Active dual-staging (`codec_finalize`), publish, restore cutover, `Committed` pre-dir-sync, lock-holder death | **Verified through real OS subprocess `SIGKILL`** | `crash_and_recovery_schedules.txt` (16 `SIGKILL` boundaries) |
| Linux (`ext4`/`xfs`/`btrfs`) live execution | **Unverified on this host** (targeted in source) | `workspace_fs_confined.rs`, `workspace_cas_tx.rs` |
| Windows / non-Unix | **Unsupported and explicitly fail-closed** | `ConfinedWorkspaceDir::open` -> `CAS_CONFINEMENT_UNSUPPORTED` |
| Live `ENOSPC`/`EROFS` mounts, NFS/SMB/FUSE, hardware power loss, VM hard reset, mid-kernel-syscall preemption | **Unverified / Unsupported** | Explicitly bounded; never claimed |

---

## 6. Benchmark Methodology, Raw Results & Baseline Comparisons

Full methodology in [`benchmark_methodology.md`](evidence/commission-007-post011/benchmark_methodology.md), raw stdout in [`benchmark_raw_output.txt`](evidence/commission-007-post011/benchmark_raw_output.txt), machine-readable JSON in [`benchmark_raw_results.json`](evidence/commission-007-post011/benchmark_raw_results.json), full results in [`benchmark_results.md`](evidence/commission-007-post011/benchmark_results.md), and comparisons in [`benchmark_comparison.md`](evidence/commission-007-post011/benchmark_comparison.md).

### Key `--release` Measurements (All 20 Workload Rows Post-Run SHA-256 & Fixed-Point Verified Strictly Outside Timed Loops)

| Workload | Files / Input | Median (ms) | p95 (ms) | Throughput | CPU Med | Peak RSS | Logical / Physical CAS | Ratio | `fsync` / `dsync` |
| :--- | :--- | ---: | ---: | ---: | ---: | :--- | :--- | ---: | :---: |
| `W01_small_200x4k_ingest` | `200` / `800.0 KiB` | `1,005.45` | `1,051.58` | 0.78 MiB/s | 138.07 ms | *(shared harness)* | `65.5 KiB` / `824.0 KiB` | `12.21x` | `201` / `2` |
| `W01_small_200x4k_restore` | `200` / `800.0 KiB` | `1,279.41` | `1,302.84` | 0.61 MiB/s | 320.00 ms | *(shared harness)* | `65.5 KiB` / `824.0 KiB` | `12.21x` | `206` / `11` |
| `W02_medium_40x128k_ingest` | `40` / `5.00 MiB` | `266.03` | `277.41` | 18.79 MiB/s | 73.72 ms | *(shared harness)* | `70.2 KiB` / `168.0 KiB` | `72.95x` | `41` / `2` |
| `W03_large_comp_16m_ingest` | `8` / `16.00 MiB` | `160.90` | `161.71` | 99.44 MiB/s | 97.04 ms | *(shared harness)* | `192.1 KiB` / `200.0 KiB` | `85.28x` | `9` / `2` |
| `W04_large_incomp_16m_ingest` | `8` / `16.00 MiB` | `242.14` | `247.37` | 66.08 MiB/s | 171.12 ms | *(shared harness)* | `16.00 MiB` / `16.04 MiB` | `1.00x` | `9` / `2` |
| **`W05_mixed_30m_ingest`** | `20` / `30.00 MiB` | `389.36` | `410.64` | **77.05 MiB/s** | 256.97 ms | **`3.66 MiB`** *(isolated child)* | `15.18 MiB` / `15.24 MiB` | `1.98x` | `21` / `2` |
| **`W05_mixed_30m_restore`** | `20` / `30.00 MiB` | `376.77` | `417.49` | **79.63 MiB/s** | 188.09 ms | **`3.19 MiB`** *(isolated child)* | `15.18 MiB` / `15.24 MiB` | `1.98x` | `26` / `12` |
| **`W06_scaling_64m_ingest`** | `32` / `64.00 MiB` | `775.29` | `923.29` | **82.55 MiB/s** | 538.99 ms | **`3.78 MiB`** *(isolated child)* | `32.38 MiB` / `32.45 MiB` | `1.98x` | `33` / `2` |
| **`W06_scaling_64m_restore`** | `32` / `64.00 MiB` | `673.78` | `757.54` | **94.99 MiB/s** | 368.57 ms | **`3.25 MiB`** *(isolated child)* | `32.38 MiB` / `32.45 MiB` | `1.98x` | `38` / `12` |
| **`W07_warm95_dedup_30m`** | `20` / `30.00 MiB` | `357.44` | `474.00` | **83.93 MiB/s** | 274.31 ms | *(shared harness)* | `15.30 MiB` / `15.38 MiB` | `1.96x` | `2` / `2` |
| `W08_identical_32x512k_ingest` | `32` / `16.00 MiB` | `140.46` | `148.56` | 113.91 MiB/s | 110.07 ms | *(shared harness)* | `9.6 KiB` / `12.0 KiB` | `1711.96x` | `2` / `2` |
| `W09a_concurrent_4ws_ingest_16m` | `32` / `16.00 MiB` | `217.75` | `227.00` | 73.48 MiB/s | 180.48 ms | *(shared harness)* | `8.10 MiB` / `8.20 MiB` | `1.98x` | `36` / `8` |
| `W09b_concurrent_4ws_restore_16m` | `32` / `16.00 MiB` | `390.46` | `390.73` | 40.98 MiB/s | 175.22 ms | *(shared harness)* | `8.10 MiB` / `8.20 MiB` | `1.98x` | `56` / `40` |
| `W10a_reconcile_noop_100runs` | `1` / `0 B` | `0.20` | `0.34` | — | — | *(shared harness)* | `1.1 KiB` / `8.0 KiB` | — | `0` / `0` |
| `W10b_recovery_publishing_20files` | `20` / `0 B` | `42.59` | `42.86` | — | — | *(shared harness)* | — | — | `1` / `3` |
| `W11_interrupted_dual_stage_reclaim` | `8` / `4.00 MiB` | `11.47` | `12.86` | 348.94 MiB/s | — | *(shared harness)* | `4.00 MiB` / `4.02 MiB` reclaimed | — | `0` / `1` |

### Historical Comparison & Explicit Regressions / Trade-Offs
- **Memory (`30 MiB` & `64 MiB` Isolated Child Process)**: `3.66 MiB` ingest / `3.19 MiB` restore on `30 MiB` (**`8.9x`–`12.6x` lower** than pre-streaming historical `32.55 / 40.23 MiB`), staying flat at `3.78 MiB` / `3.25 MiB` on `64 MiB` (`W06`) — proving O(1) per-blob memory.
- **Restore Throughput (`W05`)**: `79.63 MiB/s` (**`+16.1%` faster** than historical initial C007 `68.6 MiB/s`), while honestly **`-68.4%` slower** than pre-streaming historical `251.7 MiB/s` due to zlib decompression, full SHA-256 verification, `26` `F_FULLFSYNC`s, `12` dir syncs, and 4 WAL journal transitions.
- **Explicit R2 Warm-Dedup Trade-Off (Controlled Same-Machine Measurement on `c010_persistence_bench`)**: Upgrading `validate_existing_blob_header` to full streaming cryptographic verification changed `C010_16M_WARM94_INGEST` from `84.99 ms` (`64.60 ms` CPU, `188.26 MiB/s`) -> **`137.83 ms` (`120.97 ms` CPU, `116.09 MiB/s`)** (`+52.84 ms` wall, `+56.37 ms` CPU, `-38.3%` throughput, still `2` file_syncs and `0` extra disk writes), eliminating silent corrupted-blob dedup acceptance and enabling automatic atomic self-healing.

---

## 7. Full Verification Results & Independent Adversarial Review

- **Full Verification Suite** ([`verification_results.txt`](evidence/commission-007-post011/verification_results.txt)):
  - `cargo test`: **212 passed; 0 failed; 3 ignored** (exit `0`)
  - `cas_c007_post011_tests`: **4/4 ok** · `cas_streaming_tests`: **6/6 ok** · `cas_c010_post011_tests`: **5/5 ok** · `cas_composition_tests`: **11/11 ok** (all exit `0`)
  - `cargo test --release --test c007_reconciled_bench` & `c010_persistence_bench`: **PASS** (exit `0`)
  - `cd native && swift test`: **312 passed; 0 failed; 4 skipped** (exit `0`)
  - `joy-check.mjs . --theme strict` (`PASS (SOVEREIGN)`, **`99%` Stability Index**, **`0` blocking violations**, `Grade B — 80% HEALTHY`, 0 warnings on any C007 file), `--doctor` (exit `0`), `node bin/docs-check.mjs` (`130` markdown files 100% `[LAYER]` tagged, `433` relative links verified, exit `0`): archived in `verification_results.txt`
- **Independent Adversarial Review (Subagent `138df203-2bb0-40c5-9b9e-36aa50902ae9`)**:
  - **Round 1 (`NEEDS_FIX`)**: Passed Items 1–6 and 8 (all four residual dispositions R1–R4, surgical R2 fix in `workspace_cas_codec.rs`, corruption proofs, staging accounting, `FileIdentity`, recovery fixed-point behavior, and 100% Commission 010/011 immutability). Surfaced 3 benchmark/table blockers (`BF-1` exact §2.2–§2.3 high-water formula, `BF-2` 6 JSON-to-markdown transcription/unit mismatches, `BF-3` post-run `verify_workspace_and_cas` on `W07` and clean `W09a`/`W09b` timer isolation) plus 4 advisories.
  - **Round 2 (`FINAL VERDICT: PASS`)**: Verified all 3 blockers and all 4 advisories resolved cleanly (`0` JSON-to-report errors across all 20 workload rows, `62/64` baseline files & `workspace_cas_codec.rs` byte-for-byte locked, `8/8` audit items **`PASS`**, `0` blocking findings, `0` advisories). Full transcript archived in [`reviewer_findings.txt`](evidence/commission-007-post011/reviewer_findings.txt).

---

## 8. Remaining Limitations & Unverified Guarantees

1. **Dual-staging `~2.001x` transient logical disk peak** for `L > 64 KiB` files (pre-admitted by `CasBudgetLedger`, immediately unlinked before `sync_all`, additive across distinct concurrent workspaces).
2. **Logical vs physical disk accounting**: `CasBudgetLedger` governs `meta.len()`, not APFS/ext4 physical blocks (`st_blocks * 512`) or host free disk space.
3. **Coarse-timestamp `FileIdentity` window**: Same-length `pwrite` within one coarse filesystem timer tick (HFS+/FAT32/coarse Linux clock) can produce a torn per-file capture (never corrupting CAS SHA-256 identity).
4. **R2 post-capture external corruption TOCTOU**: An uncooperative external process corrupting `blobs/<sha>` *after* `capture_snapshot` completes is caught fail-closed at `restore_full_snapshot` / `diff_between` time rather than prevented by OS immutability.
5. **Unverified environments**: Live Linux kernel execution, live `ENOSPC`/`EROFS` mounts, Windows (fail-closed), NFS/SMB/FUSE, hardware power loss, and VM hard reset.
