<!-- [LAYER: UI] -->
# ADR-0002: Zero-I/O Domain Purity, Contractual Identity (`I<Name>`), and Spatial Joyzoning

- **Status**: Accepted
- **Date**: 2026-11-09
- **Deciders**: HEAV3NS-PRESS Core Architecture Team
- **Technical Story**: [`AGENTS.md`](../../AGENTS.md) · [`docs/CONSTITUTION.md`](../CONSTITUTION.md)

---

## Status

Accepted — Enforced by `node /Users/bozoegg/Desktop/HEAV3NS-JOY/bin/joy-check.mjs .` (`SPI-206`, `SPI-208`).

## Context

Publishing architectures often intermingle database queries, file reads, network requests, and business rules across controllers, models, and helper functions. This spaghetti coupling causes severe regressions when storage engines are refactored, makes pure unit testing impossible without massive mock setups, and confuses AI coding agents navigating large repositories.

### Decision drivers

- **Strict Spatial Joyzoning**: Exactly five canonical zones (`DOMAIN`, `CORE`, `INFRASTRUCTURE`, `PLUMBING`, `UI`).
- **Principle of Geographic Alignment (PGA)**: File path matches declared layer tag.
- **Zero-I/O Domain**: `src/domain/` must contain 0% I/O code.
- **Contractual Sovereignty (`I<Name>`)**: `CORE` binds only to domain trait contracts in `src/domain/interfaces/`.

### Considered options

1. **Standard Layered Architecture without Linters**: Allows accidental I/O imports into domain logic; deteriorates over time as contributors add quick shortcuts.
2. **Hexagonal Architecture with Trait Contracts Enforced by joy-check**: Formal Rust traits (`IContentStore`, `ICasStorage`, `IEnvironmentValidator`, `IBackupEngine`, `IStateReconciler`) with automated AST-level linting via `joy-check`.

## Decision

We chose **Option 2**:
1. Place all business models, lifecycle state machines, and validation policies in `src/domain/` with a hard invariant of **0% I/O**.
2. Declare trait interfaces in `src/domain/interfaces/` with the canonical `I` prefix.
3. Keep `src/plumbing/` 100% stateless and free of upward imports.
4. Enforce strict geographic alignment via top-of-file `// [LAYER: <ZONE>]` headers.

## Consequences

### Positive

- Complete testability of all publishing policies and state transitions with zero mocking overhead.
- Total decoupling of application orchestration from physical disk/network adapters.
- 100% automated conformance verified in CI.

### Negative / trade-offs

- Requires declaring trait interfaces in `src/domain/interfaces/` before implementing infrastructure adapters.

## Verification

```bash
node /Users/bozoegg/Desktop/HEAV3NS-JOY/bin/joy-check.mjs .
cargo test --lib domain
```

- **Invariants**: `src/domain/` has 0 imports of `std::fs`, `std::net`, `axum`, or `tokio::fs`.
- **Suite**: [`src/domain/content.rs`](../../src/domain/content.rs), [`src/domain/policy.rs`](../../src/domain/policy.rs)

