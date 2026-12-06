<!-- [LAYER: UI] -->
# ADR-0003: Streaming Compressed `D1Ledger`, Bounded `R2ObjectStore`, OS `flock(2)`, and Resource-Guarded Autoroll

## Status

Accepted

## Context

When the GALX media corpus scaled past `528,000` indexed assets on a `16 GiB` macOS host, `autoroll` / `pixai_crawler` invocations of `dreambees-omega` triggered host-wide out-of-memory (OOM) exhaustion, swap saturation, and emergency kernel restart:

1. `D1Ledger::open()` loaded the entire `4.04 GiB` pretty-printed `ledger.snapshot.json` into a heap `String` and the entire `1.52 GiB` `ledger.wal.jsonl` into a `Vec<u8>`.
2. `D1Ledger::compact_snapshot()` cloned `LedgerState` twice in memory and serialized pretty-printed JSON into a contiguous `4.04 GiB` `Vec<u8>`, spiking RAM above `25 GiB`, while performing a non-atomic `fs::copy` to `.bak`.
3. `DiskFileLock` expired lockfiles after `30` seconds based solely on `mtime`, allowing concurrent processes to delete live locks during long compactions and corrupt ledger files.
4. `R2ObjectStore::open()` eagerly read all `642 MiB+` of on-disk R2 objects into an unbounded RAM `HashMap`.
5. `autoroll/wave/` lacked host RAM/disk circuit breakers, process-group isolation, RSS watchdogs, and truncated `.wave.lock` metadata before acquiring `flock`.

## Decision

1. **Zero-Clone Streaming & Transparent Gzip Snapshots (`src/ledger.rs`)**:
   - Stream `ledger.snapshot.json` via `BufReader` (auto-detecting gzip magic `0x1f 0x8b` vs plain JSON) and stream `ledger.wal.jsonl` line-by-line with exact byte-offset torn-tail truncation.
   - Serialize snapshots via a zero-clone borrowed `SnapshotView<'a>` streamed directly to disk through `BufWriter` + `GzEncoder` (`auto` gzip for `>= 100` media assets, configurable via `DREAMBEES_SNAPSHOT_COMPRESSION`).
   - Seal active WAL into `ledger.wal.sealed.jsonl` before snapshot serialization and rotate previous snapshots to `.bak` using O(1) atomic hard-link + rename (`atomic_backup_existing`) + parent-dir `fsync`.
   - Preflight free disk space (`DREAMBEES_MIN_FREE_DISK_MB`, default `256 MiB`) before compaction.
2. **OS-Level `flock(2)` Locks (`src/infrastructure/r2_coherence.rs`)**:
   - Replace `30s` mtime-based lock deletion with kernel-enforced `libc::flock(LOCK_EX | LOCK_NB)` on Unix/macOS without unlinking on release, plus RAII `TempFileGuard` cleanup and `fsync_dir`.
3. **Lazy Disk-Indexed Bounded-Cache `R2ObjectStore` (`src/storage.rs`)**:
   - Index disk-backed R2 objects by metadata only (`0` eager payload reads on `open()`) and bound in-memory cache bytes (`DREAMBEES_R2_CACHE_MB`, default `64 MiB`).
4. **Streaming Sharded Export & CLI Diagnostics (`src/core/lookup/sharded_backup.rs`, `src/main.rs`)**:
   - Bucket only `image_id` keys first and materialize one shard at a time in `export_sharded_jsonb_to_r2`; batch `restore_sharded_jsonb_from_r2`; add `lookup-compact` and `lookup-doctor`.
5. **Resource-Guarded Autoroll Orchestrator (`autoroll/wave/`)**:
   - Add host disk/RAM/macOS pressure preflight circuit breakers, process-group isolation (`start_new_session` + `killpg`), bounded pipe capture, live RSS watchdogs, non-truncating `WaveLock`, chunked ingestion, empty-backup skipping, and operational subcommands (`run`, `status`, `doctor`, `retry-failed`, `compact`).

## Consequences

- Peak compaction memory overhead drops from `> 14 GiB` of transient clones/buffers to `~256 KiB` streaming buffers; snapshot size on disk shrinks `~6x–7x` via transparent gzip while remaining 100% backwards-compatible with existing plain JSON snapshots.
- Long-running compactions can never be corrupted by 30-second stale-lock deletion races.
- Runaway child processes are terminated cleanly by the RSS watchdog before macOS swap exhaustion or kernel panic can occur.
- Operators gain familiar `status`, `doctor --repair`, `retry-failed`, and `compact` subcommands.

## Verification

- `cargo test` (including `flock_disk_lock_enforces_mutual_exclusion_and_releases_on_drop`, `gzip_streaming_snapshot_roundtrip_and_sealed_wal_crash_recovery`, and `r2_disk_backed_store_enforces_bounded_memory_cache`).
- `python3 -m unittest tests/test_run_wave.py` (lock metadata preservation, resource guard halt/degrade, RSS watchdog, empty-backup skip, doctor/repair, and `crawl-mage-jsonb.py` checkpoint regression).
- Live remediation of `.dreambees-local/d1/` via `autoroll/run_wave.py compact` and `doctor`.
