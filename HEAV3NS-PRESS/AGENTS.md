<!-- [LAYER: UI] -->
# AGENTS.md — Operational Protocol for Autonomous Coding Agents

This file is the operational acquisition protocol for any autonomous coding agent, AI assistant, or automated workflow working on **HEAV3NS-PRESS**.

---

## Phase 1: Architectural Mental Model

Every source file in HEAV3NS-PRESS belongs to exactly **one of five architectural zones** defined by Joyzoning:

1. **`DOMAIN` (`src/domain/`)**: Pure business models, lifecycle state machines, validation policies, and formal trait contracts (`src/domain/interfaces/I*.rs`).
   - **Hard Invariant**: **0% I/O**. Never import `std::fs`, `std::net`, `axum`, or concrete database/network crates in `domain`. Never import from `infrastructure` or `ui`.
2. **`CORE` (`src/core/`)**: Application use cases: `AutonomousEngine`, `ContentService`, `SelfHealingCoordinator`, and `PreservationEngine`.
   - **Hard Invariant**: Coordinates `domain` logic and `infrastructure` ports via trait contracts. Never import `ui`.
3. **`INFRASTRUCTURE` (`src/infrastructure/`)**: Concrete I/O adapters implementing `domain/interfaces/I*` (`FileContentStore`, `CasStore`, `BackupManager`, `StateReconciler`, `SysInspector`).
   - **Hard Invariant**: Implements domain interfaces. Never import `ui`.
4. **`PLUMBING` (`src/plumbing/`)**: Stateless, context-free primitives (SHA-256 hash/Merkle trees, ID generators, slugification, time handling, markdown parser).
   - **Hard Invariant**: Leaf dependency layer. Completely stateless. Never imports from `domain`, `core`, `infrastructure`, or `ui`.
5. **`UI` (`src/ui/` and `src/main.rs`)**: CLI entrypoints, Axum HTTP routes, Model Context Protocol (MCP) server, terminal presenters, and HTML views.
   - **Hard Invariant**: Renders state and captures intent, routing all actions through `core`. Never imports directly from `infrastructure`.

---

## Phase 2: Rules of Engagement

1. **Top-of-File Header Tag**: Every source file must include its zone header:
   - Rust (`.rs`): `// [LAYER: <ZONE>]`
   - Markdown / HTML (`.md`, `.html`): `<!-- [LAYER: UI] -->`
   - Shell (`.sh`): `#!/usr/bin/env bash\n# [LAYER: UI]`
2. **Principle of Geographic Alignment (PGA)**: Physical file path must match the layer tag:
   - `src/domain/**` -> `[LAYER: DOMAIN]`
   - `src/core/**` -> `[LAYER: CORE]`
   - `src/infrastructure/**` -> `[LAYER: INFRASTRUCTURE]`
   - `src/plumbing/**` -> `[LAYER: PLUMBING]`
   - `src/ui/**` -> `[LAYER: UI]`
   - `docs/**` -> `[LAYER: UI]`
3. **Contractual Sovereignty (`I<Name>`)**: Core depends on formal traits in `domain/interfaces/`, never concrete infrastructure implementations.
4. **Never Silently Destroy**: Self-healing must detect corrupt records and bitrot, attempt revision rollback, and isolate irrecoverable corrupt payloads to Quarantine with raw evidence intact.
5. **Event-Sourced Provenance**: Rollbacks create a new revision reflecting the restored state, preserving the full historical audit trail.
6. **Agent-Native First**: Every capability must be exposed over MCP (`heav3ns-press mcp`), CLI `--json`, and structured HTTP endpoints (`/llms.txt`, `/.well-known/agent.json`).

---

## Phase 3: Autonomous Verification Protocol

Before declaring completion of any turn, execute the unified verification script:

```bash
./scripts/verify.sh
```

Which verifies:
1. `cargo fmt --check`: Formatting must pass cleanly.
2. `cargo clippy --all-targets -- -D warnings`: Zero linter warnings.
3. `cargo test --all-targets`: All 48 unit and integration tests must pass.
4. `joy-check`:
   ```bash
   node /Users/bozoegg/Desktop/HEAV3NS-JOY/bin/joy-check.mjs .
   ```
   Must yield `PASS (SOVEREIGN)` with 0 blocking violations.
5. `docs-check`:
   ```bash
   node ./scripts/docs-check.mjs .
   ```
   Must verify 100% relative links and documentation integrity.

---

## Operational References for Agents

- **Encountering an error or violation?** Look up the diagnostic code in [`docs/kb/symptom-diagnosis-matrix.md`](docs/kb/symptom-diagnosis-matrix.md).
- **Joyzoning or boundary violation?** Follow [`docs/playbooks/architectural-violation-remediation.md`](docs/playbooks/architectural-violation-remediation.md) (PB-01).
- **Corrupted data or quarantine recovery?** Follow [`docs/playbooks/corrupted-state-and-quarantine-recovery.md`](docs/playbooks/corrupted-state-and-quarantine-recovery.md) (PB-02).
- **MCP server integration?** Consult [`docs/MCP_GUIDE.md`](docs/MCP_GUIDE.md) and [`docs/wiki/mcp-and-agent-harnesses.md`](docs/wiki/mcp-and-agent-harnesses.md).
