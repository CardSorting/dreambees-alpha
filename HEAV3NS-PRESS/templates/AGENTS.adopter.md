<!-- [LAYER: UI] -->
# AGENTS.md (HEAV3NS-PRESS Autonomous Operator Protocol)

Copy this file into the root of any repository or agent environment to operate **HEAV3NS-PRESS** autonomously.

---

## 1. Architectural Zones

Every source file belongs to exactly one zone, declared by a header in line 1 and matched by its folder:

| Zone | Folder | Owns | Must Never |
| :--- | :--- | :--- | :--- |
| **`DOMAIN`** | `src/domain/` | Pure business models, lifecycle state, validation policies, `I*` trait interfaces | Perform I/O (`std::fs`, `std::net`, `axum`); import infrastructure or UI |
| **`CORE`** | `src/core/` | Autonomous supervisor loop, content orchestration, self-healing | Import UI directly |
| **`INFRASTRUCTURE`** | `src/infrastructure/` | WAL file store, sharded CAS, Merkle backups, host inspector | Import UI; hold domain logic |
| **`PLUMBING`** | `src/plumbing/` | Stateless helpers (SHA-256, Merkle root, slugify, time, markdown) | Import any zone; hold mutable state |
| **`UI`** | `src/ui/`, `src/main.rs` | CLI entrypoints, Axum HTTP routes, Stdio MCP server, views | Import infrastructure directly (except in `src/main.rs`) |

Header syntax: `// [LAYER: <ZONE>]` (Rust/Go/C), `<!-- [LAYER: UI] -->` (Markdown/HTML), `#!/usr/bin/env bash\n# [LAYER: UI]` (Shell).

---

## 2. Rules of Engagement

1. **Top-of-File Header Tag**: Add the correct `[LAYER: <ZONE>]` comment to every file.
2. **Principle of Geographic Alignment**: Keep files in the directory matching their layer tag.
3. **Contractual Sovereignty (`I<Name>`)**: Core depends on formal traits in `src/domain/interfaces/`.
4. **Never Silently Destroy**: Self-healing isolates corrupt payloads to Quarantine with raw evidence intact.
5. **Event-Sourced Provenance**: Rollbacks create a new revision reflecting restored state.
6. **Agent-Native First**: Every capability must be exposed over MCP (`heav3ns-press mcp`) and CLI `--json`.

---

## 3. Verify & Operate

```bash
# Complete repository verification
./scripts/verify.sh

# Run only test suites
cargo test --all-targets

# Check Joyzoning architecture conformance
node /Users/bozoegg/Desktop/HEAV3NS-JOY/bin/joy-check.mjs .

# Verify documentation guardrails
node ./scripts/docs-check.mjs .
```
