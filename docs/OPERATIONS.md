<!-- [LAYER: UI] -->
# Operations

Operational procedures for running and monitoring **Dreambees Omega**.

## Health & Telemetry Probes

- `GET /healthz`: Basic process liveness (`200 OK`).
- `GET /readyz`: Returns `D1Ledger` `PersistenceStats` (`durability_mode`, `wal_records`, `compactions`, `truncated_torn_tail_bytes`, `ewma_commit_us`) and `R2ObjectStore` object/byte counts.
- `POST /api/admin/compact`: Triggers manual WAL-to-snapshot compaction (admin auth required).

## Incident Playbooks

See [`playbooks/README.md`](playbooks/README.md) for step-by-step recovery procedures.
