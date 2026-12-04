<!-- [LAYER: UI] -->
# PB-001: WAL Torn-Tail & Snapshot Recovery

## Triage at a glance

- **Signal**: Non-zero `truncated_torn_tail_bytes` in `GET /readyz`, or startup error reading `ledger.snapshot.json`.
- **Safety invariant**: Never delete `ledger.wal.jsonl` while `ledger.snapshot.json` is older than the last committed sequence.

## Remediation steps

1. Inspect `GET /readyz` or `GET /api/admin/stats` to confirm `durability_mode` and `authoritative_seq`.
2. If primary `ledger.snapshot.json` was corrupted, `D1Ledger::open` automatically falls back to `ledger.snapshot.json.bak` and replays `ledger.wal.jsonl`.
3. Trigger `POST /api/admin/compact` once healthy to write a fresh verified snapshot.

## Verification

Confirm `GET /readyz` returns `200 OK` with `wal_records: 0` after compaction and run `cargo test`.
