<!-- [LAYER: UI] -->
# Operations

Operational procedures for running, diagnosing, and monitoring **Dreambees Omega** and its `autoroll` corpus recovery runner.

## Health & Telemetry Probes

- `GET /healthz`: Basic process liveness (`200 OK`).
- `GET /readyz`: Returns `D1Ledger` `PersistenceStats` (`durability_mode`, `wal_records`, `compactions`, `truncated_torn_tail_bytes`, `ewma_commit_us`) and `R2ObjectStore` object/byte counts.
- `POST /api/admin/compact`: Triggers manual zero-clone streaming WAL-to-snapshot compaction (admin auth required).

## Autoroll & Corpus CLI Operations

- `python3 autoroll/run_wave.py status`: Instant summary of autoroll accounts, `.wave.lock` state, D1 file sizes, and host RAM/disk/pressure headroom.
- `python3 autoroll/run_wave.py doctor [--repair] [--verify-shards]`: Non-destructive audit of `state.json`, `.bak`, `.wave.lock`, `completed_phases.jsonl`, D1 snapshot/WAL/sealed WAL, R2 shards, and orphan `.tmp.*` files (`--repair` cleans orphans and requeues interrupted `crawling`/`in_progress` accounts).
- `python3 autoroll/run_wave.py compact`: Resource-guarded zero-clone streaming D1 compaction via `dreambees-omega lookup-compact`.
- `python3 autoroll/run_wave.py retry-failed [--limit N] [--account NAME]`: Resets dead-letter `failed` accounts back to `pending`.
- `dreambees-omega lookup-doctor --data-dir .dreambees-local [--verify-shards]`: Zero-load on-disk D1/R2 integrity probe.
- `dreambees-omega lookup-compact --data-dir .dreambees-local`: Explicit streaming snapshot compaction with before/after disk telemetry.

## Resource Safety Tuning

- `DREAMBEES_R2_CACHE_MB` (default `64`): Bounds in-memory R2 object cache in MiB.
- `DREAMBEES_SNAPSHOT_COMPRESSION` (`auto` | `gzip` | `none`, default `auto`): Transparent gzip compression for snapshots with `>= 100` media assets.
- `DREAMBEES_MIN_FREE_DISK_MB` (default `256`): Minimum free disk space required before `D1Ledger` compaction proceeds.
- `DREAMBEES_AUTO_COMPACT` (`1` | `0`, default `1`): Toggles automatic mid-stream compaction (disabled automatically during bulk `lookup-ingest-shards`).

## Incident Playbooks & Post-Mortems

- See [`playbooks/README.md`](playbooks/README.md) for step-by-step recovery procedures.
- See [`post-mortems/README.md`](post-mortems/README.md) for incident records.
