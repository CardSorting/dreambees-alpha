<!-- [LAYER: UI] -->
# Code-to-Doc Map

Maps source modules to their owning documentation.

| Source Path | Subsystem | Owning Documentation |
|---|---|---|
| [`src/ledger.rs`](../src/ledger.rs) | `D1Ledger` WAL & Snapshot Kernel | [`README.md`](../README.md), [`SECURITY_BEST_PRACTICES.md`](SECURITY_BEST_PRACTICES.md) |
| [`src/storage.rs`](../src/storage.rs), [`src/infrastructure/r2_coherence.rs`](../src/infrastructure/r2_coherence.rs) | `R2ObjectStore` & Advisory Locks | [`PROJECT_MAP.md`](PROJECT_MAP.md), [`SECURITY_BEST_PRACTICES.md`](SECURITY_BEST_PRACTICES.md) |
| [`src/infrastructure/press_bridge.rs`](../src/infrastructure/press_bridge.rs), [`HEAV3NS-PRESS/`](../HEAV3NS-PRESS/README.md) | `HEAV3NS-PRESS` CMS Bridge | [`README.md`](../README.md), [`PROJECT_MAP.md`](PROJECT_MAP.md) |
| [`src/plumbing/`](../src/plumbing/mod.rs) | `SHA-256`, `Argon2id`, `SharedState` & `HEAV3NS-MICRO` Compression Codec | [`AGENTS.md`](../AGENTS.md), [`SECURITY_BEST_PRACTICES.md`](SECURITY_BEST_PRACTICES.md) |
| [`src/domain/store.rs`](../src/domain/store.rs), [`src/domain/lookup/`](../src/domain/lookup/mod.rs), [`src/domain/errors.rs`](../src/domain/errors.rs) | Domain Models, Lookup Kernel Types & Error Taxonomy | [`AGENTS.md`](../AGENTS.md), [`PROJECT_MAP.md`](PROJECT_MAP.md) |
| [`src/core/store_service.rs`](../src/core/store_service.rs), [`src/core/lookup/`](../src/core/lookup/mod.rs) | Cart, Checkout, Inventory, Auth & GALX Lookup Kernel | [`README.md`](../README.md), [`SECURITY_BEST_PRACTICES.md`](SECURITY_BEST_PRACTICES.md) |
| [`src/api.rs`](../src/api.rs), [`src/main.rs`](../src/main.rs) | Axum HTTP API & Server Entrypoint | [`README.md`](../README.md), [`GETTING_STARTED.md`](GETTING_STARTED.md) |
| [`frontend/src/`](../frontend/src/App.tsx) | Storefront & Admin React SPA | [`README.md`](../README.md), [`PROJECT_MAP.md`](PROJECT_MAP.md) |
| [`ideogram_crawler/`](../ideogram_crawler/README.md), [`tests/test_ideogram_crawler.py`](../tests/test_ideogram_crawler.py) | Ideogram.ai Explore Feed Crawler (`GLXB` v1 Shards) | [`ideogram_crawler/README.md`](../ideogram_crawler/README.md) |
| [`pixai_crawler/`](../pixai_crawler/README.md), [`tests/test_pixai_crawler.py`](../tests/test_pixai_crawler.py) | PixAI.art Tag & Artwork Crawler (`GLXB` v1 Shards) | [`pixai_crawler/README.md`](../pixai_crawler/README.md) |
| [`pixai_crawler/`](../pixai_crawler/README.md), [`tests/test_pixai_crawler.py`](../tests/test_pixai_crawler.py) | PixAI.art Tag, Home & Sitemap Crawler (`GLXB` v1 Shards) | [`pixai_crawler/README.md`](../pixai_crawler/README.md) |
| [`tests/store_and_kernel.rs`](../tests/store_and_kernel.rs), [`tests/lookup_kernel.rs`](../tests/lookup_kernel.rs) | Integration, Lookup Kernel & WAL Recovery Tests | [`GETTING_STARTED.md`](GETTING_STARTED.md), [`SECURITY_BEST_PRACTICES.md`](SECURITY_BEST_PRACTICES.md) |
