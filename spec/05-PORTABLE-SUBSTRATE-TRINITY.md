<!-- [LAYER: DOMAIN] -->
# 05 — Portable Substrate Trinity: JoyRide, Spider, and BroccoliDB

Beyond the 5-zone **Joyzoning** spatial model, **HEAV3NS-JOY** provides a portable, **zero-dependency operational substrate trinity**:

1. **JoyRide (`src/core/joyride/`)** — Bounded, self-invalidating execution cache and single-flight deduplication engine.
2. **Spider (`src/plumbing/joy_zoning.rs`)** — Deterministic architectural proof engine, Merkle reality shield, and structural verification.
3. **Storage & State Substrate (`src/storage.rs`, `src/ledger.rs`)** — Sharded content-addressable storage, immutable event segments, and transactional outbox.

---

## 1. JoyRide: Hot Execution Caching

In `GALXAI`, JoyRide provides:
- Bounded memory hot caching for execution runs and provider summaries.
- Deterministic SHA-256 key generation (`create_run_hot_cache_key`).
- Command output summarization with head/tail windowing (`summarize_joyride_command_output`).
- Strict memory budgets (`JoyRideBudgetConfig`).

---

## 2. Spider: Reality Shield & Verification

- Single-pass lexical scanner and layer classifier (`validate_joy_zoning`).
- Principle of Geographic Alignment verification.
- Detection of forbidden I/O in Domain or raw lock unwrap hazards.

---

## 3. Storage & State Substrate

- Cloudflare D1 ledger system of record with transactional outbox.
- Cloudflare R2 immutable event segments (`tenants/<tenant>/runs/<run>/events/<seq>.json`) and SHA-256 `ResultManifest`.
- Authenticated tenant isolation with AES-256-GCM encryption.

