<!-- [LAYER: UI] -->
# Project Map

Repository layout and 5-zone ownership for **Dreambees Omega**.

## Top-Level Layout

| Path | Zone | Description |
|---|---|---|
| [`Cargo.toml`](../Cargo.toml) | `INFRASTRUCTURE` | Root Rust package manifest (`dreambees-omega`). |
| [`HEAV3NS-PRESS/`](../HEAV3NS-PRESS/Cargo.toml) | `INFRASTRUCTURE` | Self-contained Markdown publishing, slugification, and CAS crate. |
| [`src/plumbing/`](../src/plumbing/mod.rs) | `PLUMBING` | Stateless Argon2id/SHA-256 crypto, `SharedState`, `StripedLocks`, `SlidingWindowRateLimiter`. |
| [`src/domain/`](../src/domain/mod.rs) | `DOMAIN` | Pure store, product, cart, order, promo, auth, and error types (`0% I/O`). |
| [`src/ledger.rs`](../src/ledger.rs) | `INFRASTRUCTURE` | `D1Ledger` WAL + snapshot compaction + `.bak` fallback kernel. |
| [`src/storage.rs`](../src/storage.rs) | `INFRASTRUCTURE` | `R2ObjectStore` CAS + atomic on-disk persistence. |
| [`src/infrastructure/`](../src/infrastructure/mod.rs) | `INFRASTRUCTURE` | `DiskFileLock` coherence and `PressBridge` (`HEAV3NS-PRESS` integration). |
| [`src/core/`](../src/core/mod.rs) | `CORE` | `StoreService` application orchestrator. |
| [`src/api.rs`](../src/api.rs), [`src/main.rs`](../src/main.rs) | `UI` | Axum HTTP router, security middleware, and CLI entrypoint. |
| [`frontend/`](../frontend/package.json) | `UI` | React 19 + TypeScript + Tailwind v4 single-tenant storefront & admin SPA. |
| [`tests/`](../tests/store_and_kernel.rs) | `UI` | WAL crash recovery, security header, lockout, and end-to-end HTTP tests. |
| [`docs/`](README.md) | `UI` | Project documentation portal. |
