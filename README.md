<!-- [LAYER: UI] -->
# Dreambees Omega: Lightweight Single-Tenant Storefront & WAL/CAS Kernel

<div align="center">

```text
██████╗ ██████╗ ███████╗ █████╗ ███╗   ███╗██████╗ ███████╗███████╗███████╗
██╔══██╗██╔══██╗██╔════╝██╔══██╗████╗ ████║██╔══██╗██╔════╝██╔════╝██╔════╝
██║  ██║██████╔╝█████╗  ███████║██╔████╔██║██████╔╝█████╗  █████╗  ███████╗
██║  ██║██╔══██╗██╔══╝  ██╔══██║██║╚██╔╝██║██╔══██╗██╔══╝  ██╔══╝  ╚════██║
██████╔╝██║  ██║███████╗██║  ██║██║ ╚═╝ ██║██████╔╝███████╗███████╗███████║
╚═════╝ ╚═╝  ╚═╝╚══════╝╚═╝  ╚═╝╚═╝     ╚═╝╚═════╝ ╚══════╝╚══════╝╚══════╝
```

### Single-Tenant Commerce • Durable WAL & Snapshot Kernel • HEAV3NS-PRESS Publishing

[![Rust](https://img.shields.io/badge/Rust-1.88%2B-orange.svg?style=flat-square&logo=rust)](https://www.rust-lang.org)
[![Architecture](https://img.shields.io/badge/Architecture-5--Zone_Joyzoning-blueviolet.svg?style=flat-square)](AGENTS.md)
[![Runtime](https://img.shields.io/badge/Runtime-Axum_%7C_React_19_%7C_WAL%2FCAS-success.svg?style=flat-square)](#%EF%B8%8F-the-5-zone-architecture)
[![License: Apache-2.0](https://img.shields.io/badge/License-Apache_2.0-blue.svg?style=flat-square)](Cargo.toml)

<p align="center">
  <b>Dreambees Omega</b> is a lightweight, single-tenant storefront, cart, and checkout runtime derived from GALXAI—powered by the same crash-safe <b>D1Ledger WAL + Snapshot Compaction</b> kernel, <b>R2ObjectStore</b> CAS persistence, and <b>HEAV3NS-PRESS</b> Markdown publishing engine, without multi-tenancy, bookings, or event complexity.
</p>

</div>

---

## ⚡ Quick Navigation

- [🧭 Mental Model in 60 Seconds](#-mental-model-in-60-seconds) — How the database kernel, `HEAV3NS-PRESS`, and storefront fit together.
- [🚀 30-Second Quickstart](#-30-second-quickstart) — Build, test, and run the full-stack server locally with zero external databases.
- [🏗️ The 5-Zone Architecture](#%EF%B8%8F-the-5-zone-architecture) — Strict `UI → CORE → DOMAIN ← INFRA` boundaries and stateless `PLUMBING`.
- [🌐 Axum HTTP API](#-axum-http-api) — Storefront, cart, checkout, order tracking, auth, and admin endpoints.
- [🛡️ Security & Durability](#%EF%B8%8F-security--durability) — WAL torn-tail recovery, idempotent checkout, rate limiting, and CSP headers.
- [🧭 Documentation Portal](#-documentation-portal) — Guides, maps, security reference, and changelog.

---

## 🧭 Mental Model in 60 Seconds

Dreambees Omega unites three self-contained components in one binary and React SPA:

1. **Durable Database Kernel (`D1Ledger` + `R2ObjectStore`)**: Separates transaction validation (`state.read()`), bounded-queue WAL append + `fsync` (`WalWorkerHandle`), and atomic snapshot compaction (`ledger.snapshot.json` + `.bak` fallback).
2. **HEAV3NS-PRESS Publishing Engine (`HEAV3NS-PRESS/`)**: Renders sanitized Markdown-to-HTML store pages (`about`, `shipping-policy`, custom CMS pages) with deterministic SHA-256 content-addressed storage in `R2ObjectStore`.
3. **Single-Tenant Storefront & Admin (`src/` + `frontend/`)**: Provides product catalog search/sort, striped-lock guest/user carts with automatic login merge, promo codes, idempotent checkout, order tracking timeline, and an admin console.

### Where Code Lives (Rosetta Stone)

| If you want to understand… | Start in… | Key Files |
|---|---|---|
| WAL, fsync, & snapshot compaction | `src/ledger.rs` | [`src/ledger.rs`](src/ledger.rs) |
| CAS object store & disk locks | `src/storage.rs` | [`src/storage.rs`](src/storage.rs), [`src/infrastructure/r2_coherence.rs`](src/infrastructure/r2_coherence.rs) |
| Pure domain models & errors | `src/domain/` | [`src/domain/store.rs`](src/domain/store.rs), [`src/domain/errors.rs`](src/domain/errors.rs) |
| Cart, checkout, inventory, & auth | `src/core/` | [`src/core/store_service.rs`](src/core/store_service.rs) |
| HTTP router, rate limits, & headers | `src/api.rs` | [`src/api.rs`](src/api.rs), [`src/main.rs`](src/main.rs) |
| Markdown CMS & CAS publishing | `HEAV3NS-PRESS/` | [`src/infrastructure/press_bridge.rs`](src/infrastructure/press_bridge.rs), [`HEAV3NS-PRESS/src/lib.rs`](HEAV3NS-PRESS/src/lib.rs) |
| React 19 + Tailwind v4 UI | `frontend/` | [`frontend/src/App.tsx`](frontend/src/App.tsx), [`frontend/src/pages/AdminPage.tsx`](frontend/src/pages/AdminPage.tsx) |

---

## 🚀 30-Second Quickstart

```bash
# 1. Build the frontend production bundle
cd frontend && npm install && npm run build && cd ..

# 2. Run Rust tests and clippy
cargo clippy --all-targets -- -D warnings
cargo test

# 3. Start the single-tenant server (serves API + frontend/dist)
DREAMBEES_ADMIN_PASSWORD="change-me-in-prod" cargo run -- serve --port 8787
```

Open `http://127.0.0.1:8787` in your browser. Default seeded credentials (when `DREAMBEES_DISABLE_SEED` is not `1`):
- **Admin**: `admin@dreambees.local` (password from `DREAMBEES_ADMIN_PASSWORD`, or `admin12345` in dev)
- **Promo Codes**: `WELCOME10` (10% off), `SAVE15` (\$15 off \$50+)

---

## 🏗️ The 5-Zone Architecture

Every source file carries a top-of-file `[LAYER: <ZONE>]` header enforcing strict dependency direction (`UI → CORE → DOMAIN ← INFRASTRUCTURE`, with stateless `PLUMBING` at the base):

| Zone | Path | Responsibility |
|---|---|---|
| **PLUMBING** | [`src/plumbing/`](src/plumbing/mod.rs) | Stateless Argon2id/SHA-256 crypto, `SharedState<T>`, `StripedLocks<N>`, `SlidingWindowRateLimiter`. |
| **DOMAIN** | [`src/domain/`](src/domain/mod.rs) | Zero-I/O structs and enums (`StoreConfig`, `Product`, `Cart`, `Order`, `Promotion`, `FabricError`). |
| **INFRASTRUCTURE** | [`src/ledger.rs`](src/ledger.rs), [`src/storage.rs`](src/storage.rs), [`src/infrastructure/`](src/infrastructure/mod.rs) | `D1Ledger` WAL/snapshot kernel, `R2ObjectStore` CAS, `DiskFileLock`, and `PressBridge`. |
| **CORE** | [`src/core/`](src/core/mod.rs) | `StoreService` orchestration for catalog, cart sync, idempotent checkout, order state machine, and auth. |
| **UI** | [`src/api.rs`](src/api.rs), [`src/main.rs`](src/main.rs), [`frontend/`](frontend/src/App.tsx), [`tests/`](tests/store_and_kernel.rs) | Axum HTTP handlers, security middleware, React SPA, and integration tests. |

---

## 🌐 Axum HTTP API

| Method & Path | Access | Purpose |
|---|---|---|
| `GET /healthz`, `GET /readyz` | Public | Liveness and `D1Ledger` / `R2ObjectStore` persistence telemetry. |
| `GET /api/store`, `GET /api/pages/:slug` | Public | Store configuration and `HEAV3NS-PRESS` published pages. |
| `GET /api/catalog`, `GET /api/products/:id` | Public | Product listing (with category/search filters) and product detail. |
| `GET /api/cart`, `POST /api/cart/items`, `PUT/DELETE /api/cart/items/:id` | Guest / User | Per-owner striped-locked cart with live catalog price sync. |
| `POST /api/cart/promo`, `POST /api/cart/checkout` | Guest / User | Promo application and idempotent atomic checkout. |
| `GET /api/orders/track` | Public | Order status lookup by `order_number` and `email`. |
| `POST /api/auth/{register,login,logout,password}`, `GET /api/auth/me` | Public / User | Argon2id auth, guest cart merge, and session-revoking password change. |
| `GET/POST/PUT/DELETE /api/admin/*` | Admin | Product/inventory CRUD, order fulfillment/cancellation, promos, CMS pages, and WAL compaction. |

---

## 🛡️ Security & Durability

- **WAL + Snapshot Recovery**: Torn WAL tails from mid-write crashes are automatically truncated on `D1Ledger::open`; corrupted primary snapshots fall back to `ledger.snapshot.json.bak`.
- **Atomic State Transitions**: Checkout (`RecordCheckout`), guest-to-user cart merge (`MergeCarts`), and order cancellation stock restoration (`CancelOrderRestoreStock`) each commit as single atomic WAL records.
- **Abuse & Transport Controls**: Sliding-window rate limiting on auth/checkout/tracking, 5-attempt login lockout, `2 MiB` body limit, `Content-Security-Policy`, `X-Frame-Options: DENY`, `X-Content-Type-Options: nosniff`, and `no-store` cache headers on private routes.

---

## 🧭 Documentation Portal

| Document | Purpose |
|---|---|
| [`AGENTS.md`](AGENTS.md) | Operational coding rules, 5-zone architecture invariants, and verification commands. |
| [`docs/README.md`](docs/README.md) | Full documentation portal and index. |
| [`docs/GETTING_STARTED.md`](docs/GETTING_STARTED.md) | Local setup, environment variables, and development workflow. |
| [`docs/PROJECT_MAP.md`](docs/PROJECT_MAP.md) | Directory layout and zone ownership map. |
| [`docs/CODE_TO_DOC_MAP.md`](docs/CODE_TO_DOC_MAP.md) | Mapping from source files to owning documentation. |
| [`docs/SECURITY_BEST_PRACTICES.md`](docs/SECURITY_BEST_PRACTICES.md) | Threat model, hardening controls, and production checklist. |
| [`CHANGELOG.md`](CHANGELOG.md) | Autorolled release and unreleased change history. |
