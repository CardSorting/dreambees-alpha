<!-- [LAYER: UI] -->
# Unreleased

## Highlights

### PixAI.art Media & Tag Crawler (`GLXB` v1 Shards)
- Added self-contained, resumable PixAI.art crawler ([`pixai_crawler/crawler.py`](../../pixai_crawler/crawler.py), [`pixai_crawler/extractor.py`](../../pixai_crawler/extractor.py), [`pixai_crawler/storage.py`](../../pixai_crawler/storage.py)) supporting `--mode tag` (default `original`), `--mode home`, `--mode sitemap`, `--mode artwork-sitemap` (with `--enrich-artwork`), `--mode export`, and `--download-images` (atomic writes with `SHA-256` hashing) via React Router 7 Turbo-Stream `.data` / SSR decoding and graceful `404`/`tagMissing` skipping.
- Added unit and end-to-end tests in [`tests/test_pixai_crawler.py`](../../tests/test_pixai_crawler.py), GALX `GLXB` v1 shard ingestion verification in [`tests/lookup_kernel.rs`](../../tests/lookup_kernel.rs), and regional filtering investigation notes in [`pixai_crawler/README.md`](../../pixai_crawler/README.md).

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
