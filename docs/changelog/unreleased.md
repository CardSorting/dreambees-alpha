<!-- [LAYER: UI] -->
# Unreleased

## Highlights

### OOM & Disk-Corruption Elimination (`D1Ledger`, `R2ObjectStore`, `DiskFileLock`, `autoroll`)
- Replaced eager multi-GB `D1Ledger::open()` reads and double-clone pretty-printed compaction with streaming `BufReader` replay, zero-clone `SnapshotView<'a>` serialization, transparent auto-gzip snapshots (`~6x–7x` smaller), sealed WAL segment rotation (`ledger.wal.sealed.jsonl`), atomic hard-link `.bak` rotation, and free-disk preflight ([`src/ledger.rs`](../../src/ledger.rs)).
- Replaced `30s` `mtime`-based `DiskFileLock` deletion with kernel-enforced `flock(2)` on Unix/macOS, RAII `TempFileGuard` cleanup, and parent-directory `fsync` ([`src/infrastructure/r2_coherence.rs`](../../src/infrastructure/r2_coherence.rs)).
- Converted disk-backed `R2ObjectStore` to lazy metadata-only indexing with a bounded RAM cache (`DREAMBEES_R2_CACHE_MB`, default `64 MiB`) ([`src/storage.rs`](../../src/storage.rs)).
- Eliminated full-corpus cloning in `export_sharded_jsonb_to_r2`, batched `restore_sharded_jsonb_from_r2`, added low-memory `ingest_sharded_jsonb_dir_summary`, and added `lookup-compact` and `lookup-doctor` CLI subcommands ([`src/core/lookup/sharded_backup.rs`](../../src/core/lookup/sharded_backup.rs), [`src/main.rs`](../../src/main.rs)).
- Overhauled `autoroll/wave/` with host disk/RAM/macOS-pressure circuit breakers, process-group isolation (`killpg`), live RSS watchdogs, non-truncating `WaveLock`, chunked ingestion, empty-backup skipping, operational CLI subcommands (`run`, `status`, `doctor`, `retry-failed`, `compact`), hardened `run_next_phase.py`, fixed `bin/crawl-mage-jsonb.py` `NameError`, locked `bin/discover-mage-accounts.py`, and hardened `pixai_crawler/graphql_wave.py` autoroll ingest ([`autoroll/wave/resources.py`](../../autoroll/wave/resources.py), [`autoroll/wave/runner.py`](../../autoroll/wave/runner.py), [`docs/post-mortems/PM-001-autoroll-oom-and-disk-corruption.md`](../post-mortems/PM-001-autoroll-oom-and-disk-corruption.md)).

### PixAI.art Media & Tag Crawler (`GLXB` v1 Shards)
- Added self-contained, resumable PixAI.art crawler ([`pixai_crawler/crawler.py`](../../pixai_crawler/crawler.py), [`pixai_crawler/extractor.py`](../../pixai_crawler/extractor.py), [`pixai_crawler/storage.py`](../../pixai_crawler/storage.py), [`pixai_crawler/browser_bridge.py`](../../pixai_crawler/browser_bridge.py)) supporting `--mode tag` (default `original`), `--mode home`, `--mode sitemap`, `--mode artwork-sitemap` (with `--enrich-artwork`), `--mode export`, `--download-images`, and browser-session JP-VPN recovery via loopback `postMessage` + HTTP collector.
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
