<!-- [LAYER: UI] -->
# ADR-0001: Single-Tenant WAL & Snapshot Kernel

## Status

Accepted

## Context

Dreambees Omega requires crash-safe, single-tenant persistence for products, carts, orders, promotions, and sessions without external database dependencies.

## Decision

Adopt the GALXAI `D1Ledger` bounded-queue WAL (`ledger.wal.jsonl` + `sync_data()`) and atomic snapshot compaction (`ledger.snapshot.json` + `.bak` fallback) alongside `R2ObjectStore` CAS persistence in [`src/ledger.rs`](../../src/ledger.rs) and [`src/storage.rs`](../../src/storage.rs).

## Consequences

- Readers never block behind disk I/O or background snapshot compaction.
- Mid-write torn WAL tails are safely truncated on startup.
- Single-node vertical scaling is bounded by in-memory `LedgerState`.

## Verification

Verified by `wal_and_snapshot_crash_recovery_preserves_committed_state` and `snapshot_backup_recovers_from_corrupt_primary_snapshot` in [`tests/store_and_kernel.rs`](../../tests/store_and_kernel.rs).
