<!-- [LAYER: UI] -->
# HEAV3NS-PRESS Agent Stack & Operating Substrate

<p align="center">
  <a href="README.md">Docs Hub</a> ·
  <a href="MCP_GUIDE.md">MCP Guide</a> ·
  <a href="wiki/mcp-and-agent-harnesses.md">Agent Harnesses</a> ·
  <a href="../AGENTS.md">Agent Protocol</a> ·
  <a href="../SOUL.md">Soul</a>
</p>

The **HEAV3NS-PRESS Agent Stack** defines how autonomous coding agents, LLM harnesses, and automated runtime daemons interact with the repository and runtime. It spans three distinct surfaces:

1. **Spatial Architecture (Joyzoning)** — 5 structural zones ensuring zero architectural drift.
2. **Autonomous Substrate & Preservation Engine** — Self-healing, crash-resilient WAL, Content-Addressable Storage (CAS), and supervisor state loops.
3. **Agent-Native Tooling** — Native Model Context Protocol (MCP 2024-11-05), CLI `--json` parity, and structured HTTP endpoints.

---

## The Three Surfaces

```mermaid
flowchart TB
  subgraph S1 ["1. Spatial Architecture (Joyzoning)"]
    Z1["DOMAIN (0% I/O)<br/>Pure Models · Policies · Trait Contracts"]
    Z2["CORE (Orchestration)<br/>AutonomousEngine · SelfHealing · ContentService"]
    Z3["INFRASTRUCTURE (I/O Adapters)<br/>FileStore · CasStore · BackupManager · Reconciler"]
    Z4["PLUMBING (Leaf Primitives)<br/>Hash · Slug · Markdown · Time · Id"]
    Z5["UI & Composition Root<br/>CLI · Axum HTTP · Stdio MCP · Presenters"]
    Z1 --> Z2
    Z3 --> Z1
    Z4 --> Z1
    Z4 --> Z2
    Z4 --> Z3
    Z5 --> Z2
  end

  subgraph S2 ["2. Autonomous Substrate & Engine"]
    WAL["Append-Only WAL + Atomic Snapshots"]
    CAS["Sharded SHA-256 Content-Addressable Storage"]
    HEAL["SelfHealingCoordinator (Proof-Before-Mutation)"]
    TICK["AutonomousEngine Daemon (Periodic / Cron / Headless)"]
    QUAR["QuarantineLedger (Zero Data Loss Isolation)"]
    WAL --> HEAL
    CAS --> HEAL
    HEAL --> QUAR
    TICK --> HEAL
  end

  subgraph S3 ["3. Agent-Native Tooling"]
    MCP["Model Context Protocol (Stdio Server)<br/>8 Tools · 2 Resources · 2 Prompts"]
    CLI["Unified CLI (--json Parity across 16 commands)"]
    REST["Structured HTTP & LLM Endpoints<br/>/llms.txt · /.well-known/agent.json · /metrics"]
  end

  S1 --> S2 --> S3
```

---

## 1. Spatial Architecture (Joyzoning)

Every source file in HEAV3NS-PRESS strictly conforms to the **Principle of Geographic Alignment (PGA)**:

| Zone | Path | Responsibility | Boundary Invariants |
| :--- | :--- | :--- | :--- |
| **`DOMAIN`** | `src/domain/` | Pure business models, lifecycle states, policies, formal trait contracts (`I*.rs`) | **0% I/O**. Never import `std::fs`, `std::net`, `axum`, or concrete infrastructure. |
| **`CORE`** | `src/core/` | Application orchestrators: `AutonomousEngine`, `ContentService`, `SelfHealingCoordinator`, `PreservationEngine` | Orchestrates domain and infrastructure via trait contracts. Never imports `ui`. |
| **`INFRASTRUCTURE`** | `src/infrastructure/` | Concrete adapters: `FileContentStore`, `CasStore`, `BackupManager`, `StateReconciler`, `SysInspector` | Implements domain interfaces. Never imports `ui`. |
| **`PLUMBING`** | `src/plumbing/` | Stateless leaf primitives: SHA-256 hashing, Merkle root, slugification, ID generation, Markdown parser | Stateless. Never imports from `domain`, `core`, `infrastructure`, or `ui`. |
| **`UI`** | `src/ui/`, `src/main.rs` | CLI entrypoints, Axum HTTP routes, Stdio MCP server, views, presenters, composition root | Renders state and routes actions through `core`. Never bypasses `core`. |

---

## 2. Autonomous Operational Substrate

The core substrate is designed for **Deploy-and-Abandon**:

1. **Proof-Before-Mutation**: Every state mutation is audited, validated, executed, and verified against physical disk reality.
2. **Crash-Resilience**: In-flight writes are appended to an append-only WAL (`content.wal`). If a process terminates mid-write, torn records are truncated during startup replay without corrupting existing records ([PM-001](postmortems/PM-001-corrupted-wal-mid-stream-torn-write.md)).
3. **Cryptographic Reality Shield**: Every content item and media asset is hashed with SHA-256. If disk bitrot alters an underlying file, the self-healing engine detects the hash discrepancy and rolls back to the latest intact revision ([ADR-0004](adr/0004-sha256-cas-merkle-backups-and-immutable-revisions.md)).
4. **Never Silently Destroy**: Irrecoverable corrupt payloads are placed in `QuarantineLedger` with full forensic evidence intact ([ADR-0005](adr/0005-self-healing-state-reconciliation-and-quarantine.md)).

---

## 3. Agent-Native Tooling Surface

HEAV3NS-PRESS is built from the ground up for autonomous coding and operating agents:

### Model Context Protocol (MCP 2024-11-05)

Run the stdio MCP server:
```bash
heav3ns-press mcp
```

Exposed MCP Tools:
- `publish_post`: Create or update an article with title, slug, content, tags, and status.
- `get_post`: Retrieve an article by slug with full metadata and body.
- `list_posts`: List articles filtered by status (`published`, `draft`, `scheduled`, `archived`).
- `search_posts`: Full-text search across all content items.
- `inspect_health`: Query system diagnostic metrics and component health.
- `run_self_healing`: Force immediate state reconciliation and repair.
- `create_backup`: Trigger an atomic, verified Merkle snapshot.
- `rollback_revision`: Atomically restore an article to a prior revision number.

### CLI `--json` Parity

Every CLI command supports `--json` for predictable parsing:
```bash
heav3ns-press status --json
heav3ns-press list --all --json
heav3ns-press doctor --json
```

### Structured HTTP & LLM Discovery

When the daemon is running (`heav3ns-press serve`):
- `/llms.txt`: Structured, compressed LLM index designed for agent context budgets.
- `/.well-known/agent.json`: Agent capability manifest and tool schema.
- `/metrics`: Prometheus operational metrics for automated telemetry.

