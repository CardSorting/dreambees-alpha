<!-- [LAYER: UI] -->
# PM-001: Autoroll OOM, Disk Exhaustion, and Emergency macOS System Restart

- **Date**: 2026-12-06 (UTC)
- **Severity**: SEV-1
- **Status**: Resolved
- **Affected zones**: CORE | INFRASTRUCTURE | UI
- **Related ADR / playbook**: [`ADR-0003`](../adr/ADR-0003-streaming-compressed-ledger-and-resource-guarded-autoroll.md), [`PB-001`](../playbooks/PB-001-wal-and-snapshot-recovery.md)

## Summary

On `2026-12-06` (~`08:09 UTC` / `01:09 MST`), autoroll corpus ingestion on a `16 GiB` macOS host exhausted physical RAM, saturated swap on a `93%`-full APFS volume, left a stale `ledger.lock` alongside `8.9 GiB` of uncompressed `D1Ledger` files (`4.04 GiB` `ledger.snapshot.json`, `4.04 GiB` `.bak`, and `1.52 GiB` uncompacted `ledger.wal.jsonl`), and forced an emergency macOS system restart. No committed corpus records were lost after WAL replay; all root causes have been eliminated across `D1Ledger`, `R2ObjectStore`, `DiskFileLock`, `GalxLookupKernel`, `autoroll/wave/`, and companion crawlers.

## Timeline

| Time (UTC) | Event | Evidence |
|---|---|---|
| 2026-12-06 06:46 | R2 sharded backup reached `528,324` records (`642 MiB` compressed / `2.22 GiB` raw) | `.dreambees-local/r2/lookup/shards/manifest.json` |
| 2026-12-06 07:05 | Uncompressed pretty-printed `ledger.snapshot.json` and `.bak` grew to `4.04 GiB` each (`seq 59686`) | `.dreambees-local/d1/ledger.snapshot.json` |
| 2026-12-06 08:06 | `688` uncompacted WAL batch entries accumulated (`1.52 GiB`, `seq 59687..60374`) | `.dreambees-local/d1/ledger.wal.jsonl` |
| 2026-12-06 08:09 | Peak memory spike during open/ingest/compaction exhausted `16 GiB` RAM + swap, forcing macOS restart | Stale `.dreambees-local/d1/ledger.lock` timestamp |
| 2026-12-06 08:30 | Root causes remediated across Rust kernel + Python autoroll; live D1 compacted and verified | Regression suites + `lookup-compact` / `autoroll doctor` |

## Root cause

1. **Multi-GB eager heap loads in `D1Ledger::open()`**: Reading `ledger.snapshot.json` (`4.04 GiB`) via `fs::read_to_string()` and `ledger.wal.jsonl` (`1.52 GiB`) via `fs::read()` allocated multi-GB contiguous buffers simultaneously alongside deserialized `LedgerState`.
2. **Triple-clone + pretty-print OOM bomb in `D1Ledger::compact_snapshot()`**: Compaction cloned `LedgerState` twice (`guard.clone()` + `snapshot.clone()`) and serialized pretty-printed JSON into a contiguous `Vec<u8>` (`+4 GiB`), pushing peak RAM above `25 GiB` on a `16 GiB` host while performing a non-atomic `4.04 GiB` `fs::copy` to `.bak`.
3. **Compaction ordering race & `30s` lock expiry corruption vector**: `DiskFileLock` deleted live locks after `30s` based on `mtime`; `D1Ledger::commit()` dropped `tx_lock` before queuing compaction and checked `compaction_in_progress` before the worker set it, risking concurrent compactions and WAL truncation of newly appended records.
4. **Unbounded eager `R2ObjectStore::open()` + full-corpus clone in `export_sharded_jsonb_to_r2()`**: Every CLI call read `642 MiB+` of R2 shards into RAM even when R2 was unused, and shard export cloned all `528,324` full asset records at once.
5. **Unguarded `autoroll/` orchestration**: `autoroll/wave/runner.py`, `autoroll/run_next_phase.py`, and `pixai_crawler/graphql_wave.py` lacked host RAM/disk preflight circuit breakers, process-group isolation (`killpg`), live RSS watchdogs, and chunked ingestion; `WaveLock` truncated `.wave.lock` before acquiring `flock`.

## Action items

| Action | Owner role | Priority | Status | Verification |
|---|---|---|---|---|
| Replace `DiskFileLock` 30s expiry with OS `flock(2)` + parent-dir `fsync` + `TempFileGuard` | Infrastructure | P0 | Done | `flock_disk_lock_enforces_mutual_exclusion_and_releases_on_drop` |
| Overhaul `D1Ledger` to stream snapshots/WAL, zero-clone `SnapshotView`, auto gzip, sealed WAL rotation, and atomic hard-link `.bak` | Infrastructure | P0 | Done | `gzip_streaming_snapshot_roundtrip_and_sealed_wal_crash_recovery` |
| Convert `R2ObjectStore` to lazy disk metadata index + bounded RAM cache | Infrastructure | P0 | Done | `r2_disk_backed_store_enforces_bounded_memory_cache` |
| Eliminate full-corpus clone in `export_sharded_jsonb_to_r2` and batch `restore_sharded_jsonb_from_r2` | Core | P0 | Done | `sharded_jsonb_export_restore_and_streaming_dir_ingest` |
| Add host resource circuit breakers, RSS watchdog, process-group cleanup, non-truncating `WaveLock`, and `status`/`doctor`/`compact`/`retry-failed` CLI to `autoroll/wave/` | UI / Ops | P0 | Done | `python3 -m unittest tests/test_run_wave.py` |
| Harden `run_next_phase.py`, `bin/crawl-mage-jsonb.py`, `bin/discover-mage-accounts.py`, and `pixai_crawler/graphql_wave.py` | UI / Ops | P1 | Done | `tests/test_run_wave.py` & `tests/test_pixai_crawler.py` |
| Compact live `.dreambees-local/d1/` with new streaming binary and verify zero data loss | Ops | P0 | Done | `autoroll/run_wave.py compact` & `doctor` |

## Lessons learned

- Never use `mtime`-based lockfile expiration for operations whose runtime scales with corpus size; kernel-managed `flock(2)` guarantees mutual exclusion and automatic cleanup on crash/OOM.
- Pretty-printed JSON snapshots and whole-file `fs::read_to_string` do not scale beyond tens of thousands of records; streaming readers/writers, borrowed zero-clone serialization views, and transparent gzip compression reduce both RAM and disk footprint by an order of magnitude.
- Any orchestrator driving heavy child processes on a developer workstation must enforce host disk/memory circuit breakers and per-process-group RSS watchdogs before the OS kernel intervenes.

## Verification

- Full verification suite (`cargo fmt --all -- --check`, `cargo clippy --all-targets --no-deps -- -D warnings`, `cargo test`, `python3 -m unittest`, `frontend` test + build, `npm run docs:check`).
- Live `.dreambees-local/d1/` remediation measured results:
  - Cleaned `6` orphaned `.ledger.snapshot.json.tmp.*` files left by crashed compactions (`00:19`–`01:05`).
  - Replayed all `688` WAL batches (`seq 59687..60374`, `0` torn-tail bytes) recovering `978,416` media assets with zero data loss.
  - Compressed `ledger.snapshot.json` to `1.27 GB` (verified with `gzip -t`) with `7.13 GiB` peak RSS (down from `25+ GiB`), reducing `.dreambees-local/d1/` from `8.9 GiB` on disk to `1.2 GiB` (`~7.7 GiB` reclaimed).
