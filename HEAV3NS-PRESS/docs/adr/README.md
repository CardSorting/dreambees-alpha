<!-- [LAYER: UI] -->
# Architecture Decision Records (ADRs)

<p align="center">
  <a href="../README.md">Docs Hub</a> ·
  <a href="../wiki/README.md">Wiki</a> ·
  <a href="../playbooks/README.md">Playbooks</a> ·
  <a href="../postmortems/README.md">Postmortems</a> ·
  <a href="../kb/README.md">Knowledge Base</a> ·
  <a href="../architecture/current.md">Architecture</a> ·
  <a href="../CONSTITUTION.md">Constitution</a>
</p>

An **Architecture Decision Record (ADR)** captures a critical architectural choice in **HEAV3NS-PRESS**, its context, evaluated alternatives, consequences, and the **executable verification commands** that guarantee continuous conformance.

Our ADRs follow **MADR (Markdown Any Decision Records)** standards, extended with a mandatory `## Verification` section.

---

## Decision dependency graph

```mermaid
flowchart TD
  ADR1["ADR-0001: Category Distillation & Deploy-and-Abandon"]
  ADR2["ADR-0002: Zero-I/O Domain & Spatial Joyzoning"]
  ADR3["ADR-0003: Agent-Native MCP & JSON Protocols"]
  ADR4["ADR-0004: SHA-256 CAS & Merkle Backups"]
  ADR5["ADR-0005: Self-Healing & Quarantine Isolation"]
  ADR6["ADR-0006: Diátaxis Docs & Automated Guardrails"]

  ADR1 --> ADR2
  ADR1 --> ADR3
  ADR2 --> ADR4
  ADR4 --> ADR5
  ADR2 --> ADR5
  ADR1 --> ADR6
  ADR2 --> ADR6
```

---

## Canonical ADR index

| ADR | Title | Status | Surface | Enforced By |
| :--- | :--- | :---: | :--- | :--- |
| [Template](0000-adr-template.md) | Canonical MADR Template for HEAV3NS-PRESS | Template | Governance | [`scripts/docs-check.mjs`](../../scripts/docs-check.mjs) |
| [ADR-0001](0001-autonomous-distillation-and-deploy-and-abandon.md) | Total Category Distillation, Elimination of Plugins, and Deploy-and-Abandon Autonomy | **Accepted** | Core Philosophy | [`src/core/engine.rs`](../../src/core/engine.rs) |
| [ADR-0002](0002-zero-io-domain-and-joyzoning-architecture.md) | Zero-I/O Domain Purity, Contractual Identity (`I<Name>`), and Spatial Joyzoning | **Accepted** | Spatial Architecture | `joy-check` & [`src/domain/`](../../src/domain/mod.rs) |
| [ADR-0003](0003-agent-native-mcp-and-json-protocols.md) | Agent-Native Model Context Protocol (MCP 2024-11-05), CLI `--json`, and Structured HTTP | **Accepted** | Agent Tooling | [`src/ui/mcp.rs`](../../src/ui/mcp.rs), [`tests/mcp_test.rs`](../../tests/mcp_test.rs) |
| [ADR-0004](0004-sha256-cas-merkle-backups-and-immutable-revisions.md) | Content-Addressable Storage (CAS), Deterministic Merkle Backups, and Event-Sourced Revisions | **Accepted** | Persistence & Audit | [`src/infrastructure/cas_store.rs`](../../src/infrastructure/cas_store.rs) |
| [ADR-0005](0005-self-healing-state-reconciliation-and-quarantine.md) | Proof-Before-Mutation State Reconciliation, Bitrot Rollback, and Zero-Data-Loss Quarantine | **Accepted** | Self-Healing | [`src/core/self_healing.rs`](../../src/core/self_healing.rs) |
| [ADR-0006](0006-diataxis-documentation-and-knowledge-governance.md) | Diátaxis + Institutional Memory Documentation Architecture & Automated Guardrails | **Accepted** | Documentation | [`scripts/docs-check.mjs`](../../scripts/docs-check.mjs) |

---

## ADR lifecycle & governance rules

1. **Immutability after acceptance**: Once marked **Accepted**, an ADR represents an indelible design record. If requirements evolve, propose a new ADR marking the prior one `Superseded by [ADR-XXXX](...)`.
2. **Mandatory structural sections**: Every ADR must include:
   - `## Status`
   - `## Context`
   - `## Decision`
   - `## Consequences`
   - `## Verification`
3. **Automated guardrail**: `scripts/docs-check.mjs` verifies that all ADRs start with `<!-- [LAYER: UI] -->`, contain all mandatory sections, are indexed in this README, and have zero broken links.

