<!-- [LAYER: UI] -->
# Knowledge-Based Handling Architecture

<p align="center">
  <a href="README.md">KB Hub</a> ·
  <a href="../AGENT_STACK.md">Agent Stack</a> ·
  <a href="../OPERATIONS.md">Operations</a> ·
  <a href="../CONSTITUTION.md">Constitution</a>
</p>

This document defines the 3-Tier Knowledge-Based Handling architecture of **HEAV3NS-PRESS**, connecting ephemeral in-memory operations, live system health diagnostics, and permanent Git-versioned institutional memory.

---

## 1. The Three Tiers of Knowledge

```mermaid
flowchart TD
  subgraph Tier1 ["Tier 1: Ephemeral Runtime Memory & State"]
    A["Active Content Cache"]
    B["Append-Only WAL (content.wal)"]
    C["Sharded CAS (.heav3ns/cas/)"]
  end

  subgraph Tier2 ["Tier 2: Health & Diagnostic Telemetry"]
    D["SystemDiagnostics (HealthState)"]
    E["Prometheus Exporter (/metrics)"]
    F["QuarantineLedger (.heav3ns/quarantine/)"]
  end

  subgraph Tier3 ["Tier 3: Institutional Engineering Memory"]
    G["docs/kb/ (Symptom Matrix & FAQ)"]
    H["docs/playbooks/ (PB-01..05 Runbooks)"]
    I["docs/adr/ (ADR-0001..0006)"]
    J["docs/postmortems/ (PM-001..005)"]
  end

  Tier1 -->|"Telemetry & Heartbeats"| Tier2
  Tier2 -->|"Failure Modes & Patterns"| Tier3
  Tier3 -->|"Briefs Agents & Operators"| Tier1
```

---

## 2. Knowledge Flow & Promotion Lifecycle

1. **Discovery**: When an anomaly occurs (e.g. disk bitrot, torn WAL write, clock skew), Tier 1 logs the failure and Tier 2 records diagnostic metrics (`SystemDiagnostics`).
2. **Mitigation**: The autonomous supervisor daemon applies safe remediation (rollback or quarantine isolation).
3. **Institutionalization**:
   - If the failure reveals an edge case, a blameless postmortem is authored in `docs/postmortems/PM-*.md`.
   - The preventative invariant is codified in an Architecture Decision Record in `docs/adr/0*.md`.
   - The diagnostic symptom is added to `docs/kb/symptom-diagnosis-matrix.md`.
   - An operational runbook is added or updated in `docs/playbooks/PB-*.md`.

---

## 3. Machine Accessibility for AI Agents

Autonomous agents interacting with HEAV3NS-PRESS access knowledge through three channels:

1. **Model Context Protocol (MCP)**: Directly querying `inspect_health` or `get_post` to inspect live state.
2. **LLM Context Root (`/llms.txt`)**: Fast HTTP reading of repository structure and available tools.
3. **Repository Operational Protocol (`AGENTS.md`)**: Top-level guidance on architectural invariants, rules of engagement, and self-checks.

