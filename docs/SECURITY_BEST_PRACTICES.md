<!-- [LAYER: UI] -->
# Security Best Practices

Security and durability controls implemented in **Dreambees Omega**.

## Implemented Controls

| Control | Mechanism | Source |
|---|---|---|
| **Password Hashing** | Argon2id (`19456` KiB, `t=2`, `p=1`), bounded `8..=128` char input. | [`src/plumbing/crypto.rs`](../src/plumbing/crypto.rs) |
| **Brute-Force Lockout** | 5 failed logins lock an email for 300s; map capped at 10,000 entries. | [`src/core/store_service.rs`](../src/core/store_service.rs) |
| **Session Revocation** | `POST /api/auth/password` revokes all prior user sessions via `RevokeUserSessions`. | [`src/core/store_service.rs`](../src/core/store_service.rs) |
| **Rate Limiting** | Sliding-window limiter on login, register, checkout, and order tracking. | [`src/api.rs`](../src/api.rs), [`src/plumbing/sync.rs`](../src/plumbing/sync.rs) |
| **Security Headers** | `CSP`, `X-Frame-Options: DENY`, `X-Content-Type-Options: nosniff`, `Referrer-Policy`, `no-store` on private routes. | [`src/api.rs`](../src/api.rs) |
| **Input & XSS Guards** | Rejects `javascript:`/`data:` `image_url`, reserved CMS slugs, oversized carts/bodies (`2 MiB`). | [`src/core/store_service.rs`](../src/core/store_service.rs), [`src/infrastructure/press_bridge.rs`](../src/infrastructure/press_bridge.rs) |
| **Crash Recovery** | Torn WAL tail truncation + `ledger.snapshot.json.bak` fallback on corrupt primary snapshot. | [`src/ledger.rs`](../src/ledger.rs) |

## Production Deployment Checklist

1. Set a strong `DREAMBEES_ADMIN_PASSWORD` (and optionally `DREAMBEES_DISABLE_SEED=1` after initial bootstrap).
2. Configure `DREAMBEES_CORS_ORIGINS` to your exact storefront origin(s).
3. Terminate TLS in front of the Axum server (e.g., Caddy, Nginx, or Cloudflare Tunnel).
4. Back up `DREAMBEES_DATA_DIR` (`d1/ledger.snapshot.json` and `r2/`) on a regular schedule.
