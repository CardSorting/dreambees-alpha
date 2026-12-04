<!-- [LAYER: UI] -->
# Release Policy & Procedure

<p align="center">
  <a href="README.md">Docs Hub</a> ·
  <a href="MAINTAINER.md">Maintainer Guide</a> ·
  <a href="CI_INTEGRATION.md">CI Integration</a> ·
  <a href="../CHANGELOG.md">Changelog</a>
</p>

This document defines the release process, versioning standards, and artifact verification protocol for **HEAV3NS-PRESS**.

---

## 1. Semantic Versioning Policy

HEAV3NS-PRESS strictly follows **Semantic Versioning (SemVer 2.0.0)** (`MAJOR.MINOR.PATCH`):

- **MAJOR (`X.0.0`)**: Breaking changes to domain trait interfaces, public CLI command syntax, database file formats requiring migration, or MCP tool signatures.
- **MINOR (`0.X.0`)**: Backward-compatible new capabilities, new CLI flags, new MCP tools/resources, or non-breaking performance enhancements.
- **PATCH (`0.0.X`)**: Backward-compatible bug fixes, security hardening, or documentation clarifications.

---

## 2. Pre-Release Verification Checklist

Before tagging any release:

1. **Clean Code & Formatting**:
   ```bash
   cargo fmt --check
   ```
2. **Clippy Static Analysis**:
   ```bash
   cargo clippy --all-targets -- -D warnings
   ```
3. **Full Test Suite & Endurance Benchmark**:
   ```bash
   cargo test --all-targets
   ```
4. **Joyzoning Conformance**:
   ```bash
   node /Users/bozoegg/Desktop/HEAV3NS-JOY/bin/joy-check.mjs .
   ```
   Must yield `PASS (SOVEREIGN)` with 0 blocking violations.
5. **Documentation Guardrails**:
   ```bash
   node ./scripts/docs-check.mjs .
   ```
   Must verify 100% relative link resolution and metric parity.
6. **Update Documentation & Changelog**:
   - Record changes in [`CHANGELOG.md`](../CHANGELOG.md).
   - Update version in [`Cargo.toml`](../Cargo.toml) and [`docs/README.md`](README.md).

---

## 3. Creating the Release

```bash
# 1. Commit release preparation
git add Cargo.toml Cargo.lock CHANGELOG.md docs/
git commit -m "chore(release): prepare v0.1.0"

# 2. Tag signed release
git tag -s v0.1.0 -m "Release v0.1.0 - Autonomous Distillation"

# 3. Push to repository
git push origin main --tags
```

---

## 4. Release Artifacts

Each release build generates:
- `heav3ns-press-x86_64-unknown-linux-gnu.tar.gz`
- `heav3ns-press-aarch64-unknown-linux-gnu.tar.gz`
- `heav3ns-press-x86_64-apple-darwin.tar.gz`
- `heav3ns-press-aarch64-apple-darwin.tar.gz`
- `SHA256SUMS` signed with the project release key.

