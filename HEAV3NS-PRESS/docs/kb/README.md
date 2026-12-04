<!-- [LAYER: UI] -->
# HEAV3NS-PRESS Knowledge Base & Knowledge-Based Handling

<p align="center">
  <a href="../README.md">Docs Hub</a> ·
  <a href="../adr/README.md">ADRs</a> ·
  <a href="../playbooks/README.md">Playbooks</a> ·
  <a href="../wiki/README.md">Wiki</a> ·
  <a href="../postmortems/README.md">Postmortems</a> ·
  <a href="../api/errors.md">Error Catalog</a> ·
  <a href="../GLOSSARY.md">Glossary</a>
</p>

Welcome to the **HEAV3NS-PRESS Knowledge Base (`docs/kb/`)** — the repository hub for **Knowledge-Based Handling**, symptom-first troubleshooting, diagnostic code lookups, and technical FAQs.

In **HEAV3NS-PRESS**, knowledge is not static prose: it operates across a **3-Tier Knowledge Lifecycle** connecting runtime state telemetry, operational health diagnostics, and Git-versioned institutional repository documentation.

---

## 3-Tier Knowledge Lifecycle

```mermaid
flowchart LR
  subgraph T1 ["Tier 1: Runtime Memory & WAL"]
    WAL["Append-Only WAL (content.wal)"]
    SNAP["Atomic Snapshots (items.json)"]
    CAS["SHA-256 CAS Blobs (.heav3ns/cas/)"]
  end

  subgraph T2 ["Tier 2: System Diagnostics & Health Telemetry"]
    HLTH["SystemDiagnostics (GET /diagnostics)"]
    PROBE["Health Probes (/healthz, /readyz)"]
    PROM["Prometheus Metrics (GET /metrics)"]
  end

  subgraph T3 ["Tier 3: Institutional Knowledge (Git-Versioned)"]
    KB["docs/kb/ (Symptom Matrix & FAQ)"]
    PB["docs/playbooks/ (Incident Runbooks)"]
    ADR["docs/adr/ (Architecture Decisions)"]
    PM["docs/postmortems/ (Reliability Lessons)"]
  end

  T1 -->|"Telemetry & State Audit"| T2
  T2 -->|"Observed Incident / Pattern"| T3
  T3 -->|"Guides AI Agents via MCP & AGENTS.md"| T1
```

---

## Knowledge Base index

| Article | Purpose | Primary Audience |
| :--- | :--- | :--- |
| **[Knowledge-Based Handling Architecture](knowledge-handling-architecture.md)** | Complete specification of the 3-Tier Knowledge System across runtime state, diagnostics telemetry, and version-controlled institutional documentation. | Engineers, platform architects, & autonomous agents |
| **[Symptom & Diagnostic Code Resolution Matrix](symptom-diagnosis-matrix.md)** | Instant Symptom → Root Cause → Fix Command → Playbook / ADR lookup table covering error codes, HTTP statuses, and recovery actions. | On-call operators, sysadmins, & coding agents |
| **[Deep Technical FAQ & Edge Cases](faq-and-edge-cases.md)** | Technical answers: filesystem layouts, air-gapped operations, CAS garbage collection, multi-process locks, and port rebinding. | Sysadmins, developers, & reviewers |

---

## Quick symptom router (top common questions)

| What you see | Immediate command | Deep dive |
| :--- | :--- | :--- |
| `SPI-206` Domain I/O leak | `node /Users/bozoegg/Desktop/HEAV3NS-JOY/bin/joy-check.mjs .` | [Playbook PB-01](../playbooks/architectural-violation-remediation.md) |
| Health reports `Degraded` or `Critical` | `heav3ns-press doctor --json` | [Playbook PB-03](../playbooks/autonomous-engine-stalls-and-drift.md) |
| Items appear in quarantine | `heav3ns-press quarantine list` | [Playbook PB-02](../playbooks/corrupted-state-and-quarantine-recovery.md) |
| Port 8080 already in use | `heav3ns-press serve --port 8081` | [Operations Runbook](../OPERATIONS.md) |
| Claude Desktop / Cursor MCP fails | `echo '{"jsonrpc":"2.0",...}' \| heav3ns-press mcp` | [Playbook PB-04](../playbooks/mcp-and-agent-troubleshooting.md) |
| Restoring state after server crash | `heav3ns-press heal` | [Playbook PB-02](../playbooks/corrupted-state-and-quarantine-recovery.md) |

