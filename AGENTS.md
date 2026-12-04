<!-- [LAYER: UI] -->
# AGENTS.md — Operational Acquisition Protocol for Coding Agents

This file is the operational entrypoint for coding agents and contributors working in **Dreambees Omega**.

---

## Phase 1: Instant Mental Model

Every source file belongs to one of **five architectural zones**:

1. **`DOMAIN` (`src/domain/`)**: Pure structs, enums, and `FabricError` (`0% I/O`). Never import `infrastructure` or `ui`.
2. **`CORE` (`src/core/`)**: Application orchestration (`StoreService`). Coordinates `domain`, `ledger`, `storage`, and `infrastructure`. Never import `ui`.
3. **`INFRASTRUCTURE` (`src/infrastructure/`, `src/ledger.rs`, `src/storage.rs`)**: `D1Ledger` WAL/snapshot kernel, `R2ObjectStore`, `DiskFileLock`, and `PressBridge` (`HEAV3NS-PRESS`). Never import `ui`.
4. **`UI` (`src/ui/`, `src/api.rs`, `src/main.rs`, `frontend/`, `tests/`, `docs/`)**: Axum HTTP router, middleware, React SPA, and integration tests.
5. **`PLUMBING` (`src/plumbing/`)**: Stateless crypto (`Argon2id`, `SHA-256`) and synchronization (`SharedState`, `StripedLocks`, `SlidingWindowRateLimiter`). Imports nothing from other zones.

---

## Phase 2: Mandatory Coding Rules

1. **Top-of-File `[LAYER: <ZONE>]` Header Tag**:
   - Rust (`.rs`) / TypeScript (`.ts`, `.tsx`): `// [LAYER: <ZONE>]`
   - Markdown (`.md`): `<!-- [LAYER: <ZONE>] -->`
   - TOML (`.toml`): `# [LAYER: <ZONE>]`
2. **Import Direction**: `UI → CORE → DOMAIN ← INFRASTRUCTURE`; `PLUMBING` is a leaf dependency.
3. **Documentation Sync**: Keep internal Markdown links repository-relative (never `file:///...`). Update [`docs/CODE_TO_DOC_MAP.md`](docs/CODE_TO_DOC_MAP.md) and [`CHANGELOG.md`](CHANGELOG.md) when behavior or architecture changes.
4. **Verification Before Finishing**:
   ```bash
   cargo fmt --all -- --check
   cargo clippy --all-targets --no-deps -- -D warnings
   cargo test
   cd frontend && npm test && npm run build
   ```

---

## Phase 3: Agent Self-Check Rubric

- [ ] **Header Present**: Valid `[LAYER: <ZONE>]` comment at top of every modified file.
- [ ] **Domain Purity**: `src/domain/` has zero I/O and zero upward imports.
- [ ] **Plumbing Isolation**: `src/plumbing/` has zero upward imports.
- [ ] **Documentation Synced**: Relative links valid; [`CHANGELOG.md`](CHANGELOG.md) and [`docs/CODE_TO_DOC_MAP.md`](docs/CODE_TO_DOC_MAP.md) current.
- [ ] **Green Verification**: `cargo fmt --check`, `cargo clippy`, `cargo test`, `npm test`, and `npm run build` all pass.
