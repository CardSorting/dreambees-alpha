<!-- [LAYER: UI] -->
# ADR-0005: Proof-Before-Mutation State Reconciliation, Bitrot Rollback, and Zero-Data-Loss Quarantine

- **Status**: Accepted
- **Date**: 2026-11-09
- **Deciders**: HEAV3NS-PRESS Core Architecture Team
- **Technical Story**: [`commission.md`](../../commission.md) · [`docs/CONSTITUTION.md`](../CONSTITUTION.md)

---

## Status

Accepted — Enforced by [`src/core/self_healing.rs`](../../src/core/self_healing.rs) and [`tests/autonomous_endurance.rs`](../../tests/autonomous_endurance.rs).

## Context

When systems attempt automated recovery from corrupt disk states, naive implementations often either:
1. Crash immediately upon encountering corrupted bytes (infinite crash loop).
2. Silently delete or overwrite damaged files, permanently destroying human data and wiping out forensic evidence.

In an autonomous deploy-and-abandon publishing infrastructure, neither behavior is acceptable. The system must autonomously recover without human intervention while **never silently destroying data**.

### Decision drivers

- **Proof-Before-Mutation**: Self-healing decisions must follow strict causal proof (Audit -> Diagnosis -> Remediation Plan -> Post-Verification).
- **Automated Rollback**: If the active revision of an item is corrupted, rollback to the most recent intact historical revision.
- **Zero Data Loss Isolation**: If no intact revision exists, isolate the raw bytes into a designated quarantine area rather than deleting them.

### Considered options

1. **Fail-Stop and Crash**: Halts the daemon; unacceptable for deploy-and-abandon systems running unattended for years.
2. **Silent Discard**: Drops corrupt records; catastrophic data loss for authors and publishers.
3. **Rollback with Quarantine Isolation**: Attempts rollback to the latest valid cryptographic revision; if impossible, relocates the corrupted record and disk bytes to an isolated `QuarantineLedger`.

## Decision

We chose **Option 3**:
1. Implement `SelfHealingCoordinator` in `src/core/self_healing.rs`.
2. On every supervisory tick, audit active items against their expected SHA-256 CAS hash.
3. When bitrot is detected:
   - Search the item's revision history in reverse chronological order for an intact revision.
   - If found, create a new revision reflecting the restored state (preserving audit provenance).
   - If no valid revision exists, move the item to the `QuarantineLedger` and preserve raw disk bytes in `.heav3ns/quarantine/payloads/`.

## Consequences

### Positive

- Self-healing never causes silent data loss.
- Full forensic evidence is maintained for postmortem analysis.
- The web server and publishing engine remain available even if individual records degrade.

### Negative / trade-offs

- Quarantined records require operator or agent review via `heav3ns-press quarantine` if manual recovery is desired.

## Verification

```bash
cargo test test_self_healing_from_corrupted_state
cargo test test_quarantine_isolation_without_data_loss
```

- **Code**: [`src/core/self_healing.rs`](../../src/core/self_healing.rs) · [`src/infrastructure/state_reconciler.rs`](../../src/infrastructure/state_reconciler.rs)
- **Suite**: [`tests/autonomous_endurance.rs`](../../tests/autonomous_endurance.rs)

