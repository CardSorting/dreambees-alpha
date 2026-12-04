<!-- [LAYER: UI] -->
# Codebase Standards

Coding standards for **Dreambees Omega**:

1. **Top-of-File Layer Tags**: Every `.rs`, `.ts`, `.tsx`, `.md`, `.toml`, and `.yml` file must declare `[LAYER: <ZONE>]` matching its path.
2. **Import Direction**: `UI → CORE → DOMAIN ← INFRASTRUCTURE`; `PLUMBING` imports nothing from other zones.
3. **Poison-Resilient Concurrency**: Use `SharedState<T>` and `StripedLocks<N>` from [`src/plumbing/sync.rs`](../src/plumbing/sync.rs).
4. **Strict Linting**: `cargo clippy --all-targets -- -D warnings` and `cargo fmt --all -- --check` must pass with zero warnings.
