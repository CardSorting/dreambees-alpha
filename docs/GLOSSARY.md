<!-- [LAYER: UI] -->
# Glossary

| Term | Definition |
|---|---|
| **D1Ledger** | Bounded-queue WAL + atomic snapshot compaction kernel in [`src/ledger.rs`](../src/ledger.rs). |
| **R2ObjectStore** | Content-addressed / key-value disk-backed object store in [`src/storage.rs`](../src/storage.rs). |
| **HEAV3NS-PRESS** | Rust-native Markdown publishing and CAS crate in [`HEAV3NS-PRESS/`](../HEAV3NS-PRESS/README.md). |
| **Joyzoning** | 5-zone architectural discipline (`DOMAIN`, `CORE`, `INFRASTRUCTURE`, `UI`, `PLUMBING`). |
| **Single-Tenant** | One store instance per deployment, with no multi-tenant isolation or platform fee routing. |
