<!-- [LAYER: UI] -->
# CI Integration

Continuous integration is defined in [`.github/workflows/ci.yml`](../.github/workflows/ci.yml) and runs `npm run verify`:

1. `cargo fmt --all -- --check`
2. `cargo clippy --all-targets -- -D warnings`
3. `cargo test`
4. `cd frontend && npm test && npm run build`
5. `node bin/docs-check.mjs .`
