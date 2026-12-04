<!-- [LAYER: UI] -->
# PM-002: CAS Bit-Flip & Silent Storage Corruption Prevention

- **Date**: 2026-11-08
- **Severity**: SEV-1
- **Affected Subsystem**: `src/infrastructure/cas_store.rs` & `src/core/self_healing.rs`
- **Related ADR**: [ADR-0005](../adr/0005-self-healing-state-reconciliation-and-quarantine.md)
- **Resolved By**: Deterministic SHA-256 CAS verification, automatic revision rollback, and zero-data-loss quarantine

---

## Summary

In simulated hardware degradation testing, individual storage bytes of a published article's markdown payload on disk were flipped to simulate storage medium bitrot. Standard file systems do not detect silent bit-level decay unless an explicit cryptographic checksum audit is performed.

## Root cause

Without continuous content-addressable checksum verification, bitrot in storage files is served silently to readers or web browsers, permanently corrupting the published historical record and poisoning downstream caches.

## Action items

1. **Immediate Mitigation**: Introduced `ICasStorage::verify_blob_integrity` in `src/infrastructure/cas_store.rs`.
2. **Preventative Engineering**: The `AutonomousEngine` supervisory tick now audits active items against their expected SHA-256 digest on every pass.
3. **Automated Rollback**: If a hash mismatch is detected, `SelfHealingCoordinator` scans the item's revision history for an intact prior version and automatically restores it.
4. **Quarantine Isolation**: If no intact revision is found, the item is moved to `QuarantineLedger` with raw forensic evidence preserved.
5. **Automated Regression Test**: Implemented `test_self_healing_from_corrupted_state` and `test_quarantine_isolation_without_data_loss` in `tests/autonomous_endurance.rs`.

## Lessons learned

- Trusting raw filesystem timestamps and byte counts is inadequate; only cryptographic hashes guarantee data integrity.
- Never delete damaged files during self-healing: isolation preserves evidence for forensic recovery.

