<!-- [LAYER: UI] -->
# PB-001: WAL Torn-Tail & Snapshot Recovery

## Triage at a glance

- **Signal**: Non-zero `truncated_torn_tail_bytes` in `GET /readyz`, presence of `ledger.wal.sealed.jsonl`, oversized uncompressed `ledger.snapshot.json` / `ledger.wal.jsonl`, or startup error reading `ledger.snapshot.json`.
- **Safety invariant**: Never delete `ledger.wal.jsonl` or `ledger.wal.sealed.jsonl` while `ledger.snapshot.json` is older than the last committed sequence. Never manually delete `ledger.lock` while a live `dreambees-omega` process holds its `flock(2)`.

## Remediation steps

1. Run `python3 autoroll/run_wave.py doctor` (or `dreambees-omega lookup-doctor --data-dir .dreambees-local`) for a zero-load inspection of D1 snapshot compression, WAL size, sealed WAL presence, orphan `.tmp.*` files, and host RAM/disk headroom.
2. If interrupted accounts or orphan temp files exist and no lock is active, run `python3 autoroll/run_wave.py doctor --repair`.
3. If primary `ledger.snapshot.json` was corrupted, `D1Ledger::open` automatically falls back to `ledger.snapshot.json.bak` and replays `ledger.wal.sealed.jsonl` followed by `ledger.wal.jsonl` line-by-line (truncating any torn tail safely).
4. Run `python3 autoroll/run_wave.py compact` (or `POST /api/admin/compact` on a live server) to stream a fresh verified compressed snapshot, atomically hard-link `.bak`, and clear sealed WAL segments.

## Verification

Confirm `python3 autoroll/run_wave.py doctor` reports `"healthy": true` (and `GET /readyz` returns `200 OK` with `wal_records: 0` after compaction), then run `cargo test`.
