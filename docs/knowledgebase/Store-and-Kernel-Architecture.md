<!-- [LAYER: UI] -->
# Store and Kernel Architecture

**Dreambees Omega** combines:

- **`D1Ledger`** ([`src/ledger.rs`](../../src/ledger.rs)): Synchronous validation under `SharedState::read()`, bounded-channel WAL append + `sync_data()`, and background snapshot compaction.
- **`R2ObjectStore`** ([`src/storage.rs`](../../src/storage.rs)): Atomic key-value & CAS storage (`put_if_absent`).
- **`PressBridge`** ([`src/infrastructure/press_bridge.rs`](../../src/infrastructure/press_bridge.rs)): Integrates [`HEAV3NS-PRESS`](../../HEAV3NS-PRESS/README.md) for XSS-safe Markdown-to-HTML rendering.
- **`StoreService`** ([`src/core/store_service.rs`](../../src/core/store_service.rs)): Single-tenant catalog, cart, checkout, order lifecycle, promotions, and Argon2id auth.
