<!-- [LAYER: UI] -->
# Validation Report

This report summarizes the verified state of **Dreambees Omega**.

## Verification Gates

| Gate | Command | Scope |
|---|---|---|
| Rust Formatting | `cargo fmt --all -- --check` | Workspace formatting compliance |
| Rust Lints | `cargo clippy --all-targets -- -D warnings` | Zero-warning strict lints |
| Rust Tests | `cargo test` | Plumbing unit tests + WAL/snapshot recovery, checkout, security, & auth integration tests |
| Frontend Tests & Build | `cd frontend && npm test && npm run build` | Unit tests + `tsc -b` + Vite production bundle |
| Documentation Check | `npm run docs:check` | Required docs, layer tags, relative links, taxonomy indexes, & CI wiring |
