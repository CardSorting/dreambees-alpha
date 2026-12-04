<!-- [LAYER: UI] -->
# ADR-0004: Content-Addressable Storage (CAS), Deterministic Merkle Backups, and Event-Sourced Revisions

- **Status**: Accepted
- **Date**: 2026-11-09
- **Deciders**: HEAV3NS-PRESS Core Architecture Team
- **Technical Story**: [`docs/CONSTITUTION.md`](../CONSTITUTION.md) · [`docs/papers/whitepaper.md`](../papers/whitepaper.md)

---

## Status

Accepted — Enforced by [`src/infrastructure/cas_store.rs`](../../src/infrastructure/cas_store.rs) and unit tests in [`tests/autonomous_endurance.rs`](../../tests/autonomous_endurance.rs).

## Context

Traditional CMS platforms store published content and uploaded assets as mutable records in relational database tables. If a database record is modified directly via SQL injection, file corruption, or manual tampering, there is no cryptographic trail of what changed or when. Furthermore, standard backup dumps are non-deterministic, hard to verify without full restoration, and vulnerable to silent corruption.

### Decision drivers

- **Cryptographic Immutability**: All article versions must be immutable and addressable by SHA-256.
- **Mathematical Backup Verification**: Backups must be sealed with a deterministic Merkle root.
- **Deduplication**: Identical content payloads must share the same underlying storage blob.

### Considered options

1. **Standard Relational Database Tables with Auto-Increment IDs**: Traditional, but lacks tamper-evidence and cryptographic verification.
2. **Git-Backed Repository Storage**: Rich versioning, but heavy dependency on external git CLI or large libgit2 C-bindings, causing severe build and deployment overhead.
3. **Rust-Native Content-Addressable Storage (CAS) + Merkle Backups**: Pure Rust sharded storage (`.heav3ns/cas/<hex>/<hash>`), event-sourced revision lists, and binary Merkle tree root computation.

## Decision

We chose **Option 3**:
1. Store all body content and binary payloads in a sharded CAS tree addressed by SHA-256 digest.
2. Structure article revisions as an append-only event log (`ContentRevision`) storing author, timestamp, hash, and version number.
3. Seal backup manifests with a deterministic Merkle tree root hash computed across all item hashes.

## Consequences

### Positive

- Bitrot and disk decay are immediately detected when reading blobs from disk.
- Backups can be verified for integrity in milliseconds without restoring files.
- Deduplication of identical revisions happens automatically.

### Negative / trade-offs

- CAS blobs require garbage collection when unreferenced content items are permanently purged.

## Verification

```bash
cargo test --package heav3ns-press --lib infrastructure::cas_store
cargo test --package heav3ns-press --lib infrastructure::backup_manager
```

- **Code**: [`src/infrastructure/cas_store.rs`](../../src/infrastructure/cas_store.rs) · [`src/plumbing/hash.rs`](../../src/plumbing/hash.rs)
- **Suite**: [`tests/autonomous_endurance.rs`](../../tests/autonomous_endurance.rs)

