<!-- [LAYER: UI] -->
# ADR-0001: Total Category Distillation, Elimination of Plugins, and Deploy-and-Abandon Autonomy

- **Status**: Accepted
- **Date**: 2026-11-09
- **Deciders**: HEAV3NS-PRESS Core Architecture Team
- **Technical Story**: [`commission.md`](../../commission.md) · [`docs/CONSTITUTION.md`](../CONSTITUTION.md)

---

## Status

Accepted — Enforced by core design and test suites in [`tests/autonomous_endurance.rs`](../../tests/autonomous_endurance.rs).

## Context

Traditional publishing architectures (such as WordPress, Ghost, or Drupal) require perpetual human administration: updating fragile plugins, running database schema upgrades, manually backing up SQL tables, resolving extension conflicts, and reacting to security vulnerabilities in third-party addons.

For an unattended publishing system, this paradigm is fundamentally broken. A publishing system should be deployable, entrusted with content, and abandoned without failing over months or years.

### Decision drivers

- **Total Category Distillation**: Eliminate the plugin ecosystem entirely.
- **Deploy-and-Abandon**: The software must independently self-bootstrap, monitor disk space, publish on schedule, heal corrupted state, and maintain backups.
- **Single-Binary Footprint**: Zero external database daemons (no MySQL, PostgreSQL, or Redis).

### Considered options

1. **Embedded Plugin Sandbox (Wasm or Lua)**: Preserves extension capability, but introduces complex sandboxing runtimes, version drift, and potential security breakout vectors.
2. **Traditional Multi-Tier CMS with Automation Scripts**: Wraps external scripts around legacy databases; fragile and prone to multi-process deadlocks.
3. **Pure Rust-Native Distillation with Built-in Autonomous Supervisor**: A single compact binary implementing built-in Content-Addressable Storage (CAS), crash-resilient WAL, Axum HTTP engine, and autonomous supervisor daemon.

## Decision

We chose **Option 3**: Total category distillation in pure Rust.

1. Eliminate all dynamic plugin and extension execution.
2. Provide built-in primitives for all publishing needs: Markdown-to-HTML rendering, Atom/RSS feeds, XML sitemaps, full-text search, and Prometheus telemetry.
3. Incorporate an `AutonomousEngine` supervisor loop that runs scheduled publishing, self-healing audits, journal compaction, and health checks on periodic intervals.

## Consequences

### Positive

- Zero dependency on external database daemons or external cron services.
- Attack surface drastically reduced; RCE via third-party plugin vulnerabilities is impossible.
- True unattended deploy-and-abandon operation.

### Negative / trade-offs

- Features cannot be added via dynamic runtime plugins; extending behavior requires modifying source code or integrating via MCP / REST APIs.

## Verification

```bash
cargo test --test autonomous_endurance
heav3ns-press tick --json
```

- **Code**: [`src/core/engine.rs`](../../src/core/engine.rs) · [`src/infrastructure/sys_inspector.rs`](../../src/infrastructure/sys_inspector.rs)
- **Suite**: [`tests/autonomous_endurance.rs`](../../tests/autonomous_endurance.rs)

