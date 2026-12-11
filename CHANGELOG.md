<!-- [LAYER: UI] -->
# Changelog

Behavior, interface, and documentation changes are recorded in [`docs/changelog/`](docs/changelog/README.md).

<!-- AUTOROLL:START -->
## Unreleased Highlights

- **Multi-Provider BYOK Factory, Router, Encrypted Dual-Channel Vault & Dedicated Settings Routing** ([`src/plumbing/crypto.rs`](src/plumbing/crypto.rs), [`src/domain/ml/hybrid_model.rs`](src/domain/ml/hybrid_model.rs), [`src/infrastructure/byok_vault.rs`](src/infrastructure/byok_vault.rs), [`src/infrastructure/providers/`](src/infrastructure/providers/mod.rs), [`src/core/lookup/pseudo_inference.rs`](src/core/lookup/pseudo_inference.rs), [`src/api.rs`](src/api.rs), [`frontend/src/byok/`](frontend/src/byok/router.ts), [`frontend/src/components/ByokSettingsPanel.tsx`](frontend/src/components/ByokSettingsPanel.tsx), [`frontend/src/pages/MicroStudioPage.tsx`](frontend/src/pages/MicroStudioPage.tsx), [`tests/micro_pseudo_inference.rs`](tests/micro_pseudo_inference.rs))
- **Public Landing Page (`/`): Imagine, Direct & Collect Story** ([`frontend/src/pages/LandingPage.tsx`](frontend/src/pages/LandingPage.tsx), [`frontend/src/pages/landing.css`](frontend/src/pages/landing.css), [`frontend/src/App.tsx`](frontend/src/App.tsx), [`frontend/public/landing/`](frontend/public/landing/), [`frontend/index.html`](frontend/index.html))
- **Hybrid Generative Model (`gpt-image-2.6-sunburst` + `gpt-6-luna` Escalation Gate + Shard-Trained Traditional ML Creative Assistant)** ([`src/domain/lookup/hybrid_model.rs`](src/domain/lookup/hybrid_model.rs), [`src/domain/lookup/creative_assistant.rs`](src/domain/lookup/creative_assistant.rs), [`src/infrastructure/sunburst_client.rs`](src/infrastructure/sunburst_client.rs), [`src/infrastructure/luna_client.rs`](src/infrastructure/luna_client.rs), [`src/infrastructure/micro_bridge.rs`](src/infrastructure/micro_bridge.rs), [`src/core/lookup/pseudo_inference.rs`](src/core/lookup/pseudo_inference.rs), [`src/api.rs`](src/api.rs), [`frontend/src/pages/MicroStudioPage.tsx`](frontend/src/pages/MicroStudioPage.tsx), [`tests/micro_pseudo_inference.rs`](tests/micro_pseudo_inference.rs))
- **Embedded `HEAV3NS-MICRO` Zero-LLM Pseudo-Inference Studio (NOVAV2 Charcoal & Coral UI) & Direct-Shard Traditional ML Weight Engine (`GLXW`)** ([`HEAV3NS-MICRO/`](HEAV3NS-MICRO/README.md), [`src/domain/lookup/ml_weights.rs`](src/domain/lookup/ml_weights.rs), [`src/infrastructure/micro_bridge.rs`](src/infrastructure/micro_bridge.rs), [`src/core/lookup/pseudo_inference.rs`](src/core/lookup/pseudo_inference.rs), [`src/api.rs`](src/api.rs), [`src/main.rs`](src/main.rs), [`frontend/src/pages/MicroStudioPage.tsx`](frontend/src/pages/MicroStudioPage.tsx), [`frontend/src/components/NovaImageDialog.tsx`](frontend/src/components/NovaImageDialog.tsx), [`tests/micro_pseudo_inference.rs`](tests/micro_pseudo_inference.rs))
- **OOM & Disk-Corruption Elimination: Streaming Gzip `D1Ledger`, OS `flock(2)`, Bounded `R2ObjectStore` & Resource-Guarded Autoroll** ([`src/ledger.rs`](src/ledger.rs), [`src/storage.rs`](src/storage.rs), [`src/infrastructure/r2_coherence.rs`](src/infrastructure/r2_coherence.rs), [`src/core/lookup/sharded_backup.rs`](src/core/lookup/sharded_backup.rs), [`src/main.rs`](src/main.rs), [`autoroll/wave/`](autoroll/wave/runner.py), [`docs/post-mortems/PM-001-autoroll-oom-and-disk-corruption.md`](docs/post-mortems/PM-001-autoroll-oom-and-disk-corruption.md))
- **Multi-Source Media Trace Parsing & Tag-Merging Ingestion** ([`src/domain/lookup/mage_trace.rs`](src/domain/lookup/mage_trace.rs), [`src/core/lookup/ingestion.rs`](src/core/lookup/ingestion.rs))
- **PixAI.art Media & Tag Crawler (`GLXB` v1 Shards)** ([`pixai_crawler/`](pixai_crawler/README.md), [`pixai_crawler/graphql_wave.py`](pixai_crawler/graphql_wave.py), [`tests/test_pixai_crawler.py`](tests/test_pixai_crawler.py))
- **Ideogram.ai Explore Media Crawler (`GLXB` v1 Shards)** ([`ideogram_crawler/`](ideogram_crawler/README.md), [`tests/test_ideogram_crawler.py`](tests/test_ideogram_crawler.py))
- **GALX Pseudo-Inference Lookup Kernel, Modular Sharded JSONB & HEAV3NS-MICRO Zlib Compression** ([`src/plumbing/compression.rs`](src/plumbing/compression.rs), [`src/domain/lookup/`](src/domain/lookup/mod.rs), [`src/core/lookup/`](src/core/lookup/mod.rs), [`src/ledger.rs`](src/ledger.rs), [`src/api.rs`](src/api.rs), [`src/main.rs`](src/main.rs), [`tests/lookup_kernel.rs`](tests/lookup_kernel.rs))
- **Single-Tenant Storefront, WAL/CAS Database Kernel & HEAV3NS-PRESS Integration** ([`src/ledger.rs`](src/ledger.rs), [`src/storage.rs`](src/storage.rs), [`src/infrastructure/press_bridge.rs`](src/infrastructure/press_bridge.rs), [`src/core/store_service.rs`](src/core/store_service.rs), [`src/api.rs`](src/api.rs), [`frontend/src/App.tsx`](frontend/src/App.tsx))
- **Security, Atomicity & Durability Hardening** ([`src/ledger.rs`](src/ledger.rs), [`src/core/store_service.rs`](src/core/store_service.rs), [`src/api.rs`](src/api.rs), [`tests/store_and_kernel.rs`](tests/store_and_kernel.rs))
- **Storefront & Admin UX Enhancements** ([`frontend/src/components/Layout.tsx`](frontend/src/components/Layout.tsx), [`frontend/src/pages/CatalogPage.tsx`](frontend/src/pages/CatalogPage.tsx), [`frontend/src/pages/CartPage.tsx`](frontend/src/pages/CartPage.tsx), [`frontend/src/pages/TrackOrderPage.tsx`](frontend/src/pages/TrackOrderPage.tsx), [`frontend/src/pages/AccountPage.tsx`](frontend/src/pages/AccountPage.tsx), [`frontend/src/pages/AdminPage.tsx`](frontend/src/pages/AdminPage.tsx))

See [`docs/changelog/unreleased.md`](docs/changelog/unreleased.md) for full details.

## Changelog Archive Index (`docs/changelog/`)

| Slice | Scope | Status |
|---|---|---|
| [`docs/changelog/unreleased.md`](docs/changelog/unreleased.md) | Unreleased | Active |
<!-- AUTOROLL:END -->
