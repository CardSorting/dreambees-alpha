<!-- [LAYER: UI] -->
# Unreleased

## Highlights

### Single-Tenant Storefront, WAL/CAS Database Kernel & HEAV3NS-PRESS Integration
- Implemented `D1Ledger` bounded-queue WAL + snapshot compaction kernel ([`src/ledger.rs`](../../src/ledger.rs)) and `R2ObjectStore` CAS persistence ([`src/storage.rs`](../../src/storage.rs)).
- Integrated `HEAV3NS-PRESS` via [`src/infrastructure/press_bridge.rs`](../../src/infrastructure/press_bridge.rs) for Markdown-to-HTML CMS pages and SHA-256 CAS blobs.
- Built single-tenant `StoreService` ([`src/core/store_service.rs`](../../src/core/store_service.rs)), Axum API ([`src/api.rs`](../../src/api.rs)), and React 19 + Tailwind v4 SPA ([`frontend/src/App.tsx`](../../frontend/src/App.tsx)).

### Security, Atomicity & Durability Hardening
- Added `ledger.snapshot.json.bak` fallback recovery, non-blocking background compaction, and bounded `committed_tx_outcomes` / `carts` / expired session pruning.
- Added atomic `MergeCarts` and `CancelOrderRestoreStock` WAL entries, plus strict order state machine transitions.
- Added Argon2id password bounds, `POST /api/auth/password` with full session revocation, 5-attempt login lockout, sliding-window rate limiting, `2 MiB` body limit, and `CSP` / `X-Frame-Options` / `nosniff` / `no-store` headers.

### Storefront & Admin UX Enhancements
- Added mobile navigation drawer, free-shipping progress bar, low-stock & in-cart badges, catalog sorting, order tracking timeline, and full Admin CRUD for products, orders, promotions, and `HEAV3NS-PRESS` pages.
