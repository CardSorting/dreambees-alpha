<!-- [LAYER: UI] -->
# SOUL.md — Engineering Ethos

**Dreambees Omega** is a lightweight, single-tenant storefront and CMS built on three core commitments:

1. **Architectural Clarity**: Strict 5-zone separation (`UI → CORE → DOMAIN ← INFRASTRUCTURE`, with stateless `PLUMBING`).
2. **Crash-Safe Simplicity**: Zero external database dependencies—just `D1Ledger` (WAL + snapshot compaction), `R2ObjectStore` (CAS + atomic writes), and `HEAV3NS-PRESS`.
3. **Verifiable Correctness**: Every invariant is backed by deterministic tests, strict clippy/formatting gates, and synchronized documentation.
