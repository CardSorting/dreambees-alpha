<!-- [LAYER: UI] -->
# Project Map

Repository layout and 5-zone ownership for **Dreambees Omega**.

## Top-Level Layout

| Path | Zone | Description |
|---|---|---|
| [`Cargo.toml`](../Cargo.toml) | `INFRASTRUCTURE` | Root Rust package manifest (`dreambees-omega`). |
| [`HEAV3NS-PRESS/`](../HEAV3NS-PRESS/Cargo.toml) | `INFRASTRUCTURE` | Self-contained Markdown publishing, slugification, and CAS crate. |
| [`src/plumbing/`](../src/plumbing/mod.rs) | `PLUMBING` | Stateless Argon2id/SHA-256 crypto, `SharedState`, `StripedLocks`, `SlidingWindowRateLimiter`, zlib codec. |
| [`src/domain/`](../src/domain/mod.rs) | `DOMAIN` | Pure store, product, cart, order, promo, auth, lookup, and error types (`0% I/O`). |
| [`src/ledger.rs`](../src/ledger.rs) | `INFRASTRUCTURE` | `D1Ledger` streaming WAL, sealed-segment compaction, transparent gzip snapshots & atomic `.bak` kernel. |
| [`src/storage.rs`](../src/storage.rs) | `INFRASTRUCTURE` | `R2ObjectStore` lazy disk-indexed CAS with bounded RAM cache (`DREAMBEES_R2_CACHE_MB`). |
| [`src/infrastructure/`](../src/infrastructure/mod.rs) | `INFRASTRUCTURE` | OS `flock(2)` `DiskFileLock`, streaming atomic writers, and `PressBridge` (`HEAV3NS-PRESS`). |
| [`src/core/`](../src/core/mod.rs) | `CORE` | `StoreService` and `GalxLookupKernel` application orchestrators. |
| [`src/api.rs`](../src/api.rs), [`src/main.rs`](../src/main.rs) | `UI` | Axum HTTP router, security middleware, and lookup/admin CLI entrypoint. |
| [`autoroll/`](../autoroll/run_wave.py) | `UI` | Resource-guarded parallel wave orchestrator (`run`, `status`, `doctor`, `compact`, `retry-failed`). |
| [`bin/`](../bin/docs-check.mjs) | `UI` | Docs validator, Mage.space crawlers, and account discovery scripts. |
| [`frontend/`](../frontend/package.json) | `UI` | React 19 + TypeScript + Tailwind v4 single-tenant storefront & admin SPA. |
| [`tests/`](../tests/store_and_kernel.rs) | `UI` | WAL/snapshot crash recovery, security header, lockout, lookup, crawler, and autoroll tests. |
| [`docs/`](README.md) | `UI` | Project documentation portal, ADRs, playbooks, and incident post-mortems. |
