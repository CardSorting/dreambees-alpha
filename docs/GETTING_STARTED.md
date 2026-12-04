<!-- [LAYER: UI] -->
# Getting Started

This guide covers building, running, and configuring **Dreambees Omega** locally.

## Prerequisites

- **Rust**: 1.88+ (`cargo`, `rustc`)
- **Node.js**: 22+ (`node`, `npm`)

## Build & Run

```bash
# Build frontend assets into frontend/dist
cd frontend
npm install
npm run build
cd ..

# Run the backend server (serves API + frontend/dist)
DREAMBEES_ADMIN_PASSWORD="your-strong-password" cargo run -- serve --port 8787
```

## CLI Flags & Environment Variables

| Variable / Flag | Default | Purpose |
|---|---|---|
| `--host` / `DREAMBEES_HOST` | `127.0.0.1` | Bind address for the Axum HTTP server. |
| `--port` / `DREAMBEES_PORT` | `8787` | TCP port to listen on. |
| `--data-dir` / `DREAMBEES_DATA_DIR` | `.dreambees-local` | Directory for `d1/` (WAL + snapshots) and `r2/` (CAS + CMS pages). |
| `--in-memory` | `false` | Run without disk persistence (ephemeral mode). |
| `DREAMBEES_ADMIN_PASSWORD` | `admin12345` | Password for seeded `admin@dreambees.local` account (prints warning if unset). |
| `DREAMBEES_DISABLE_SEED` | `0` | Set to `1` to skip default user/product/promo/page seeding. |
| `DREAMBEES_CORS_ORIGINS` | `localhost:5173,8787` | Comma-separated allowed CORS origins, or `*`. |
| `DREAMBEES_FRONTEND_DIR` | `frontend/dist` | Path to built frontend static assets. |

## Verification Commands

```bash
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
cd frontend && npm test && npm run build
```
