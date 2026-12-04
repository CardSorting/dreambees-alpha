<!-- [LAYER: UI] -->
# HEAV3NS-PRESS Engineering Wiki

<p align="center">
  <a href="../README.md">Docs Hub</a> ·
  <a href="../adr/README.md">ADRs</a> ·
  <a href="../playbooks/README.md">Playbooks</a> ·
  <a href="../postmortems/README.md">Postmortems</a> ·
  <a href="../kb/README.md">Knowledge Base</a> ·
  <a href="../GETTING_STARTED.md">Getting Started</a> ·
  <a href="../GLOSSARY.md">Glossary</a>
</p>

Welcome to the **HEAV3NS-PRESS Engineering Wiki** — the visual, concept-first encyclopedia for Rust developers, platform architects, and autonomous coding agents.

While [`docs/CONSTITUTION.md`](../CONSTITUTION.md) sets immutable laws and [`docs/api/`](../api/README.md) details API signatures, this Wiki explains **how the system behaves conceptually** through mental models, Rust design patterns, MCP harnesses, and metrics math.

---

## Visual system map

```mermaid
flowchart LR
  subgraph S1 ["1. Spatial Purity (Joyzoning)"]
    Z["5 Canonical Zones<br/>DOMAIN · CORE · INFRA · PLUMBING · UI"]
    I["Trait Contracts (I*.rs)<br/>Dependency Inversion"]
    Z0["0% I/O Invariant in Domain"]
  end

  subgraph S2 ["2. Autonomous Core Substrate"]
    ENG["AutonomousEngine<br/>Supervisor Tick Loop"]
    HEAL["SelfHealingCoordinator<br/>Proof-Before-Mutation"]
    CAS["Sharded CAS + WAL<br/>SHA-256 Reality Shield"]
  end

  subgraph S3 ["3. Agent-Native Tooling"]
    MCP["Stdio MCP Server<br/>2024-11-05 Specification"]
    CLI["16 Subcommands<br/>Full --json Parity"]
    DISC["Structured Discovery<br/>/llms.txt · /agent.json"]
  end

  S1 --> S2 --> S3
```

---

## Wiki encyclopedia chapters

| Chapter | What You Will Learn | Best For |
| :--- | :--- | :--- |
| **[Mental Models & Visual Analogies](mental-models.md)** | The 5 core mental models: *The Deploy-and-Abandon Citadel*, *The 0% I/O Sanctuary*, *The Merkle Reality Shield*, *The Quarantine Isolation Ward*, and *The Autonomous Wavefront*. | Every human & agent onboarding to HEAV3NS-PRESS |
| **[Rust Joyzoning Cookbook](rust-recipes.md)** | Side-by-side Rust patterns for trait interfaces (`I<Name>`), zero-I/O domain validation, atomic WAL recovery, mock testing, and dependency injection in Rust. | Rust developers & systems architects |
| **[Agent Harnesses, Skills, & MCP](mcp-and-agent-harnesses.md)** | How Claude Desktop, Cursor, Antigravity, and Windsurf connect via stdio MCP; how `/llms.txt` optimizes context budgets; and machine-readable CLI `--json` integration. | AI engineers & automation authors |
| **[Metrics, Entropy Math, & Diagnostics](metrics-and-entropy-encyclopedia.md)** | Visual guide to Prometheus metrics, Joyzoning structural entropy ($E_S$), Stability Index ($SI$), and Tarjan articulation bridges. | SREs, performance engineers, & reviewers |

---

## Quick navigation by question ("How do I...?")

| Question | Answer |
| :--- | :--- |
| *Why can't I call `std::fs` inside `src/domain/`?* | Read [Mental Models §2](mental-models.md) and [ADR-0002](../adr/0002-zero-io-domain-and-joyzoning-architecture.md) |
| *How do I write an infrastructure adapter in Rust?* | Read [Rust Joyzoning Cookbook](rust-recipes.md) |
| *How do I configure Claude Desktop or Cursor to talk to HEAV3NS-PRESS?* | Read [Agent Harnesses, Skills, & MCP](mcp-and-agent-harnesses.md) |
| *What happens when a storage file suffers bitrot or corrupt bytes?* | Open [Playbook PB-02](../playbooks/corrupted-state-and-quarantine-recovery.md) |
| *What do Prometheus metrics at `/metrics` represent?* | Read [Metrics & Entropy Encyclopedia](metrics-and-entropy-encyclopedia.md) |
| *How do I run the full test and architecture verification?* | Run `./scripts/verify.sh` |

