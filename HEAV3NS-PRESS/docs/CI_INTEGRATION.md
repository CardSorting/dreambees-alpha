<!-- [LAYER: UI] -->
# Continuous Integration & Tooling Integration

<p align="center">
  <a href="README.md">Docs Hub</a> ·
  <a href="MAINTAINER.md">Maintainer Guide</a> ·
  <a href="OPERATIONS.md">Operations</a> ·
  <a href="CODEBASE_STANDARDS.md">Codebase Standards</a>
</p>

This guide explains how CI/CD pipelines, pre-commit hooks, and development workflows integrate automated verification for **HEAV3NS-PRESS**.

---

## The Verification Gate (`scripts/verify.sh`)

HEAV3NS-PRESS provides a unified verification script that enforces formatting, static analysis, unit/integration tests, sovereign Joyzoning compliance, and documentation guardrails:

```bash
./scripts/verify.sh
```

### Stages Executed in `scripts/verify.sh`:

1. **Rust Code Formatting**:
   ```bash
   cargo fmt --check
   ```
2. **Clippy Linter (Zero Warnings)**:
   ```bash
   cargo clippy --all-targets -- -D warnings
   ```
3. **Comprehensive Test Suite**:
   ```bash
   cargo test --all-targets
   ```
   Runs all 34 unit tests and 14 integration/endurance tests.
4. **Joyzoning Sovereign Architecture Validator**:
   ```bash
   node /Users/bozoegg/Desktop/HEAV3NS-JOY/bin/joy-check.mjs .
   ```
   Ensures 0 blocking violations across all 5 canonical zones (`DOMAIN`, `CORE`, `INFRASTRUCTURE`, `PLUMBING`, `UI`).
5. **Documentation Guardrails**:
   ```bash
   node ./scripts/docs-check.mjs .
   ```
   Ensures all required documents exist, 100% of relative links resolve, and mandatory sections are present.

---

## GitHub Actions CI Workflow

Example `.github/workflows/ci.yml` configuration:

```yaml
name: CI

on:
  push:
    branches: [main]
  pull_request:
    branches: [main]

jobs:
  verify:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@stable
        with:
          components: rustfmt, clippy
      - uses: actions/setup-node@v4
        with:
          node-version: 20
      - name: Cache Cargo Dependencies
        uses: actions/cache@v4
        with:
          path: |
            ~/.cargo/bin/
            ~/.cargo/registry/index/
            ~/.cargo/registry/cache/
            ~/.cargo/git/db/
            target/
          key: ${{ runner.os }}-cargo-${{ hashFiles('**/Cargo.lock') }}
      - name: Run Full Verification
        run: ./scripts/verify.sh
```

---

## Local Git Pre-Commit Hook

Install a pre-commit hook to catch regressions before git commits are created:

```bash
cat << 'EOF' > .git/hooks/pre-commit
#!/usr/bin/env bash
set -e
echo "--> Executing HEAV3NS-PRESS pre-commit verification..."
./scripts/verify.sh
EOF
chmod +x .git/hooks/pre-commit
```

