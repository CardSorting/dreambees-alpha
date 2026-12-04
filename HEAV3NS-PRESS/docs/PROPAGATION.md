<!-- [LAYER: UI] -->
# Autonomous Propagation & Deployment Guide

<p align="center">
  <a href="README.md">Docs Hub</a> ·
  <a href="GETTING_STARTED.md">Getting Started</a> ·
  <a href="OPERATIONS.md">Operations</a> ·
  <a href="papers/philosophy.md">Philosophy</a>
</p>

Guidelines for deploying, managing, and adopting **HEAV3NS-PRESS** across servers, containers, serverless runners, and edge nodes under the **Deploy-and-Abandon** doctrine.

---

## 1. The Autonomous Deployment Model

HEAV3NS-PRESS replaces multi-tier CMS stacks (web servers, PHP/Node runtimes, database clusters, cron daemons) with a **single, self-contained binary**:

```mermaid
flowchart LR
  subgraph Traditional ["Legacy Publishing Stack"]
    N["Nginx / Apache"] --> P["PHP / Node Runtime"]
    P --> M["MySQL / PostgreSQL"]
    C["System Crontab"] --> P
    B["Manual Backup Scripts"] --> M
  end

  subgraph Press ["HEAV3NS-PRESS Architecture"]
    S["heav3ns-press serve (Single Rust Binary)"]
    S --> CAS["Built-in Sharded CAS + WAL"]
    S --> HTTP["Built-in Axum Web & API Engine"]
    S --> AUTO["Internal Autonomous Supervisor Loop"]
    S --> MCP["Built-in Stdio MCP Server"]
  end
```

---

## 2. Deployment Patterns

### Pattern A: Long-Running Dedicated Daemon (Recommended)

Run HEAV3NS-PRESS as a systemd service or Docker container:

```bash
heav3ns-press serve --port 8080 --dir /var/lib/heav3ns
```

The daemon automatically initiates an autonomous supervisor loop every 60 seconds (configurable via `config.json`), performing:
- Host disk and writeability inspections.
- Publishing of scheduled articles whose publish timestamp has arrived.
- Verification of content integrity (SHA-256 CAS audit).
- Automatic rollback of damaged articles to intact revisions.
- Atomic WAL journal compaction and backup rotation.

### Pattern B: Headless Serverless / Cron Mode (`heav3ns-press tick`)

For environments that spin up on demand (cron, AWS Lambda, edge containers), invoke single autonomous ticks:

```bash
# Execute a single autonomous cycle and exit
heav3ns-press tick --dir /var/lib/heav3ns
```

Exit code is `0` on success, `1` on unhandled degradation, returning full JSON diagnostics with `--json`.

---

## 3. Autonomous Agent Prompts & Instruction Blocks

Add this instruction snippet to coding agents (Claude, Cursor, Antigravity) to enable autonomous publishing operations:

```markdown
### HEAV3NS-PRESS Autonomous Operator Protocol
When interacting with the HEAV3NS-PRESS publishing repository:
1. Always run `./scripts/verify.sh` before submitting modifications.
2. Respect the 5 canonical zones (`DOMAIN`, `CORE`, `INFRASTRUCTURE`, `PLUMBING`, `UI`).
3. Domain purity is absolute: never import file system or network crates in `src/domain/`.
4. Use `heav3ns-press publish` or `heav3ns-press mcp` to create and update content.
5. In case of state discrepancy, invoke `heav3ns-press heal` to reconcile.
```

