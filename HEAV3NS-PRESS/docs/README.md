<!-- [LAYER: UI] -->
# HEAV3NS-PRESS Documentation Hub

Documentation for **HEAV3NS-PRESS** — an aggressively compact, self-governing publishing infrastructure written in Rust (`src/domain/`, `src/core/`, `src/infrastructure/`, `src/plumbing/`, `src/ui/`). Organized using the **Diátaxis + Institutional Memory** architecture ([ADR-0006](adr/0006-diataxis-documentation-and-knowledge-governance.md)): Tutorials, Operational Playbooks, Rust API & CLI Reference, Concept Wiki & Papers, Architecture Decision Records (ADRs), Blameless Postmortems, and a 3-Tier Knowledge Base.

<p align="center">
  <a href="GETTING_STARTED.md">Getting Started</a> ·
  <a href="wiki/README.md">Wiki</a> ·
  <a href="adr/README.md">ADRs</a> ·
  <a href="playbooks/README.md">Playbooks</a> ·
  <a href="postmortems/README.md">Postmortems</a> ·
  <a href="kb/README.md">Knowledge Base</a> ·
  <a href="api/README.md">API & CLI</a> ·
  <a href="papers/companion-brief.md">Papers</a> ·
  <a href="../README.md">Repository README</a>
</p>

---

## Table of contents

- [At a glance](#at-a-glance)
- [Documentation architecture (Diátaxis + Institutional Memory)](#documentation-architecture-diataxis--institutional-memory)
- [How HEAV3NS-PRESS differs](#how-heav3ns-press-differs)
- [Project configuration](#project-configuration)
- [Start here](#start-here)
- [Reading paths by audience](#reading-paths-by-audience)
- [ADRs, Playbooks, Wiki, Postmortems, & Knowledge Base](#adrs-playbooks-wiki-postmortems--knowledge-base)
- [Where to document what](#where-to-document-what)
- [Release & policy](#release--policy)
- [Specifications & workflows](#specifications--workflows)
- [Architecture & internals](#architecture--internals)
- [Papers](#papers)
- [Runtime & Programmatic API](#runtime--programmatic-api)
- [Local development](#local-development)
- [Principles](#principles)

---

## At a glance

Workspace-verified figures from [papers/companion-brief.md](papers/companion-brief.md) (`v0.1.0`):

| Metric | Value | Source |
|--------|-------|--------|
| Package version | **0.1.0** | [`Cargo.toml`](../Cargo.toml) |
| Architecture Zones | **5** (`DOMAIN`, `CORE`, `INFRA`, `PLUMBING`, `UI`) | [`stability.config.json`](../stability.config.json) |
| Rust Source Files | **20** | [`src/`](../src/lib.rs) |
| Unit & Integration Tests | **48** (`34` unit + `14` integration/endurance) | [`tests/`](../tests/autonomous_endurance.rs) |
| Zero-I/O Domain Purity | **100%** (0 I/O imports) | [`src/domain/`](../src/domain/mod.rs) |
| Model Context Protocol (MCP) | **2024-11-05 Stdio** (`8` tools · `2` resources · `2` prompts) | [`src/ui/mcp.rs`](../src/ui/mcp.rs) |
| HTTP & API Endpoints | **20** routes (HTML, REST, Feeds, Sitemaps, Health) | [`src/ui/http.rs`](../src/ui/http.rs) |
| CLI Commands | **16** commands (all with `--json` parity) | [`src/ui/cli.rs`](../src/ui/cli.rs) |
| Self-Healing Capabilities | **4** (Bitrot rollback, Quarantine isolation, WAL recovery, Compaction) | [`src/core/self_healing.rs`](../src/core/self_healing.rs) |
| Content-Addressable Storage | **SHA-256 Sharded CAS** | [`src/infrastructure/cas_store.rs`](../src/infrastructure/cas_store.rs) |
| Architecture Decision Records (ADRs) | **6** + template | [`docs/adr/README.md`](adr/README.md) |
| Operational Playbooks | **5** playbooks (`PB-01..05`) | [`docs/playbooks/README.md`](playbooks/README.md) |
| Blameless SRE Postmortems | **5** + template (`PM-001..005`) | [`docs/postmortems/README.md`](postmortems/README.md) |
| Knowledge Base Articles | **3** articles + hub | [`docs/kb/README.md`](kb/README.md) |
| Joyzoning Stability Index | **100%** (Entropy Score: 0.0019 — SOVEREIGN) | [`scripts/verify.sh`](../scripts/verify.sh) |

---

## Documentation architecture (Diátaxis + Institutional Memory)

Modeled on the gold standard for engineering portals (**Stripe Docs**, **Backstage TechDocs**, **Google SRE Runbooks**, and **MADR**):

| Quadrant / Pillar | Purpose | Entry Hub |
| :--- | :--- | :--- |
| **1. Tutorials (Learning)** | Hands-on 10-minute onboarding from bootstrap to scheduled autonomous publishing | [Getting Started](GETTING_STARTED.md) |
| **2. Playbooks & Runbooks (Task / Incident)** | Step-by-step incident triage (`PB-01..05`) & operational runbooks | [Playbooks Hub](playbooks/README.md) · [Operations Runbook](OPERATIONS.md) |
| **3. Reference (Information)** | Rust crate documentation, CLI reference, MCP tools, HTTP routes, error catalog | [API & CLI Hub](api/README.md) · [MCP Guide](MCP_GUIDE.md) |
| **4. Wiki & Papers (Explanation)** | Mental models, Rust Joyzoning cookbook, agent harness guide, whitepaper | [Engineering Wiki](wiki/README.md) · [Papers Hub](papers/README.md) |
| **5. ADRs (Decision Provenance)** | Immutable MADR records (`ADR-0001..0006`) explaining *why* alternatives were rejected | [ADR Registry](adr/README.md) |
| **6. Postmortems (Reliability Memory)** | Blameless SRE postmortems (`PM-001..005`) linking real failure modes to tests & code guards | [Postmortems Hub](postmortems/README.md) |
| **7. Knowledge Base (Symptom Memory)** | Symptom-to-fix matrix, technical FAQ, & 3-tier runtime/diagnostic knowledge handling | [Knowledge Base Hub](kb/README.md) |

---

## How HEAV3NS-PRESS differs

| Traditional Publishing / CMS (e.g. WordPress, Ghost) | HEAV3NS-PRESS |
|-----------------------------------------------------|---------------|
| Fragile plugin ecosystems and arbitrary runtime evaluation | Aggressively distilled, single-binary Rust engine with **zero plugin execution** ([ADR-0001](adr/0001-autonomous-distillation-and-deploy-and-abandon.md)) |
| Requires permanent human admin login, dashboard updates, and manual backups | **Autonomous deploy-and-abandon**: self-healing, self-administering, and self-preserving ([CONSTITUTION.md](CONSTITUTION.md)) |
| Monolithic database daemons (MySQL, PostgreSQL) prone to drift and lockouts | Sharded Content-Addressable Storage (CAS) + append-only crash-resilient WAL + Merkle backups ([ADR-0004](adr/0004-sha256-cas-merkle-backups-and-immutable-revisions.md)) |
| Silent data loss or crash loops when database records corrupt | **Proof-Before-Mutation**: Bitrot detection, automated rollback to intact revisions, zero-data-loss quarantine ([ADR-0005](adr/0005-self-healing-state-reconciliation-and-quarantine.md)) |
| Webhooks and REST only designed for human browser sessions | **Agent-Native First**: Native Model Context Protocol (MCP 2024-11-05), CLI `--json` parity, `/llms.txt`, and `/.well-known/agent.json` ([ADR-0003](adr/0003-agent-native-mcp-and-json-protocols.md)) |
| Tightly coupled presentation, business logic, and SQL database queries | Strict 5-zone Joyzoning: **0% I/O Domain**, trait-contracted Core, and pure Plumbing ([ADR-0002](adr/0002-zero-io-domain-and-joyzoning-architecture.md)) |

```mermaid
flowchart TB
  subgraph docs ["docs/ — Diátaxis & Institutional Memory Hub"]
    README["docs/README.md (Central Hub)"]
    WIKI["wiki/ (Mental Models · Rust Cookbook · Harnesses · Metrics)"]
    MEM["adr/ (0001..0006) · playbooks/ (PB-01..05) · postmortems/ (PM-001..005) · kb/"]
    STACK["AGENT_STACK.md & MCP_GUIDE.md"]
    MAP["PROJECT_MAP.md & CODE_TO_DOC_MAP.md"]
    PAP["papers/ (Companion Brief · Philosophy · Whitepaper)"]
    API["api/ (Public Rust API · CLI & MCP · Error Catalog)"]
  end

  subgraph code ["src/ — Rust Sovereign Joyzoned Architecture"]
    DOM["src/domain/ (0% I/O: Content · Policy · Health · Quarantine · Interfaces)"]
    CORE["src/core/ (AutonomousEngine · ContentService · SelfHealing · Preservation)"]
    INFRA["src/infrastructure/ (FileContentStore · CasStore · BackupManager · Reconciler · Inspector)"]
    PLUMB["src/plumbing/ (Hash · Slug · Markdown · Time · Id)"]
    UI["src/ui/ & src/main.rs (CLI · Axum HTTP · Stdio MCP · Formatter)"]
  end

  README --> WIKI
  README --> MEM
  README --> STACK
  README --> PAP
  README --> API
  STACK --> UI
  MAP -.->|1-to-1 lookup| code
  MEM -.->|governs & repairs| code
  API -.->|documents| code
```

---

## Project configuration

| File / directory | Doc |
|------------------|-----|
| `AGENTS.md` | [Operational Protocol for Autonomous Coding Agents](../AGENTS.md) |
| `SOUL.md` | [Autonomous Publishing Constitution & Soul](../SOUL.md) |
| `Cargo.toml` | [Rust Package Manifest](../Cargo.toml) |
| `stability.config.json` | [Joyzoning Enforcement & Boundary Config](../stability.config.json) |
| `.joyignore` | [Sovereign Scanner Exclusion Rules](../.joyignore) |
| `commission.md` | [The Prime Directive Commission](../commission.md) |
| `llms.txt` | [Machine-Readable LLM Context Index](../llms.txt) |

---

## Start here

New to the project? Follow the [Getting Started tutorial](GETTING_STARTED.md) or explore the [Engineering Wiki](wiki/README.md); need a term defined? See the [Glossary](GLOSSARY.md). Hitting an error code or incident? Open the [Knowledge Base & Symptom Matrix](kb/README.md) or [Operational Playbooks](playbooks/README.md). Curious *why* an architectural choice was made? Review the [Architecture Decision Records (ADRs)](adr/README.md) and [Blameless Postmortems](postmortems/README.md). To automate verification in CI, see [CI & Tooling Integration](CI_INTEGRATION.md); to cut a release, see [Releasing](RELEASING.md). For continuous server operations, use the [Operations Runbook](OPERATIONS.md).

| Doc | Description |
|-----|-------------|
| [Repository README](../README.md) | Operational entrypoint, quickstart, and quick reference card |
| [Agent Protocol](../AGENTS.md) | 3-Phase operational acquisition protocol for AI coding agents |
| [Engineering Wiki](wiki/README.md) | Visual mental models, Rust recipes, MCP harnesses, & entropy math |
| [ADR Registry](adr/README.md) | MADR Architecture Decision Records (`ADR-0001..0006`) |
| [Operational Playbooks](playbooks/README.md) | Incident & operational runbooks (`PB-01..05`) with triage decision trees |
| [Blameless Postmortems](postmortems/README.md) | Incident postmortems (`PM-001..005`) linked to regression tests |
| [Knowledge Base Hub](kb/README.md) | 3-Tier Knowledge-Based Handling, symptom matrix, & FAQ |
| [Companion brief](papers/companion-brief.md) | Executive summary & workspace-verified metrics |
| [Agent stack](AGENT_STACK.md) | Three-surface map: Spatial Joyzoning + Autonomous Engine + Agent Tooling |
| [Project map](PROJECT_MAP.md) | 1-to-1 map of `src/`, `tests/`, `scripts/`, and `docs/` |
| [Code ↔ docs](CODE_TO_DOC_MAP.md) | Source path → documentation page lookup table |
| [Maintainer guide](MAINTAINER.md) | Doc update checklist and automated CI guardrails |

---

## Reading paths by audience

| Audience | Recommended path | Time |
|----------|------------------|------|
| **Coding agent (immediate task)** | [`AGENTS.md`](../AGENTS.md) → [`SOUL.md`](../SOUL.md) → [Symptom Matrix](kb/symptom-diagnosis-matrix.md) → [Playbook PB-01](playbooks/architectural-violation-remediation.md) | ~5 min |
| **New operator / Sysadmin** | [Getting Started](GETTING_STARTED.md) → [Operations Runbook](OPERATIONS.md) → [Playbook PB-02](playbooks/corrupted-state-and-quarantine-recovery.md) | ~15 min |
| **Rust engineer / Contributor** | [Constitution](CONSTITUTION.md) → [Codebase Standards](CODEBASE_STANDARDS.md) → [Rust Cookbook](wiki/rust-recipes.md) → [Project Map](PROJECT_MAP.md) | ~15 min |
| **AI agent harness developer** | [MCP Guide](MCP_GUIDE.md) → [Agent Stack](AGENT_STACK.md) → [Agent Harnesses Wiki](wiki/mcp-and-agent-harnesses.md) | ~15 min |
| **Architect / Evaluator** | [Companion brief](papers/companion-brief.md) → [Philosophy](papers/philosophy.md) → [ADR Registry](adr/README.md) → [Whitepaper](papers/whitepaper.md) | ~30 min |
| **Doc maintainer** | [MAINTAINER](MAINTAINER.md) → [DOCS_GUIDE](DOCS_GUIDE.md) → [CODE_TO_DOC_MAP](CODE_TO_DOC_MAP.md) | ~10 min |

---

## ADRs, Playbooks, Wiki, Postmortems, & Knowledge Base

### 1. Architecture Decision Records ([`docs/adr/`](adr/README.md))

| ADR | Decision |
| :--- | :--- |
| [ADR-0001](adr/0001-autonomous-distillation-and-deploy-and-abandon.md) | Total Category Distillation, Elimination of Plugins, and Deploy-and-Abandon Autonomy |
| [ADR-0002](adr/0002-zero-io-domain-and-joyzoning-architecture.md) | Zero-I/O Domain Purity, Contractual Identity (`I<Name>`), and Spatial Joyzoning |
| [ADR-0003](adr/0003-agent-native-mcp-and-json-protocols.md) | Agent-Native Model Context Protocol (MCP 2024-11-05), CLI `--json`, and Structured HTTP |
| [ADR-0004](adr/0004-sha256-cas-merkle-backups-and-immutable-revisions.md) | Content-Addressable Storage (CAS), Deterministic Merkle Backups, and Event-Sourced Revisions |
| [ADR-0005](adr/0005-self-healing-state-reconciliation-and-quarantine.md) | Proof-Before-Mutation State Reconciliation, Bitrot Rollback, and Zero-Data-Loss Quarantine |
| [ADR-0006](adr/0006-diataxis-documentation-and-knowledge-governance.md) | Diátaxis + Institutional Memory Documentation Architecture & Automated Guardrails |

### 2. Operational & Incident Playbooks ([`docs/playbooks/`](playbooks/README.md))

| Playbook | Scenario |
| :--- | :--- |
| [PB-01: Architectural Violation Remediation](playbooks/architectural-violation-remediation.md) | Resolving Joyzoning violations (`SPI-201..209`, `SPI-401..403`, Domain I/O leaks) |
| [PB-02: Corrupted State & Quarantine Recovery](playbooks/corrupted-state-and-quarantine-recovery.md) | Resolving torn WAL writes, CAS bitrot detection, quarantine inspection, and revision rollback |
| [PB-03: Autonomous Engine Stalls & Drift](playbooks/autonomous-engine-stalls-and-drift.md) | Resolving daemon ticks, host disk saturation (`DEGRADED`/`CRITICAL`), and publishing stalls |
| [PB-04: MCP & Agent Troubleshooting](playbooks/mcp-and-agent-troubleshooting.md) | Resolving MCP handshake failures, tool execution timeouts, and agent parameter drift |
| [PB-05: Backup & Disaster Recovery](playbooks/backup-and-disaster-recovery.md) | Snapshot verification, cold state restoration, and portable Markdown export/import |

### 3. Engineering Wiki ([`docs/wiki/`](wiki/README.md))

| Wiki Page | Topic |
| :--- | :--- |
| [Mental Models & Visual Analogies](wiki/mental-models.md) | *The Deploy-and-Abandon Citadel*, *The 0% I/O Sanctuary*, *The Merkle Reality Shield*, *The Quarantine Isolation Ward*, and *The Autonomous Wavefront* |
| [Rust Joyzoning Cookbook](wiki/rust-recipes.md) | Rust traits (`IContentStore`, `ICasStorage`), dependency inversion, mock testing, and zero-I/O validation |
| [Agent Harnesses, Skills, & MCP](wiki/mcp-and-agent-harnesses.md) | Integrating Claude Desktop, Cursor, Antigravity, and Windsurf via stdio MCP; `/llms.txt` context budgeting |
| [Metrics, Entropy Math, & Diagnostics](wiki/metrics-and-entropy-encyclopedia.md) | Prometheus metrics, Joyzoning structural entropy ($E_S$), Stability Index ($SI$), and Tarjan bridges |

### 4. Blameless Engineering Postmortems ([`docs/postmortems/`](postmortems/README.md))

| Postmortem | Incident & Architectural Lesson |
| :--- | :--- |
| [PM-001: Corrupted WAL Mid-Stream Torn Write](postmortems/PM-001-corrupted-wal-mid-stream-torn-write.md) | How unexpected SIGKILL or power outage recovery triggered atomic journal trimming |
| [PM-002: CAS Bit-Flip & Silent Corruption Prevention](postmortems/PM-002-cas-bit-flip-and-silent-corruption-prevention.md) | How cryptographic SHA-256 verification detected disk bitrot and triggered automated rollback |
| [PM-003: Multibyte UTF-8 Panic in Slug & Excerpt](postmortems/PM-003-multibyte-utf8-panic-in-slug-and-excerpt.md) | Why naive string slicing on emoji or non-ASCII causes panics; safe UTF-8 character boundaries |
| [PM-004: Scheduled Publishing Clock Skew & Drift](postmortems/PM-004-scheduled-publishing-clock-skew-and-drift.md) | NTP adjustments, ISO-8601 UTC timestamp normalization, and monotonic interval tickers |
| [PM-005: Path Traversal via Malicious Content Slugs](postmortems/PM-005-path-traversal-via-malicious-content-slugs.md) | Preventing directory escape attacks (`../../`) via strict slug regex and reserved route policies |

### 5. Knowledge Base & Knowledge-Based Handling ([`docs/kb/`](kb/README.md))

| KB Article | Focus |
| :--- | :--- |
| [Knowledge-Based Handling Architecture](kb/knowledge-handling-architecture.md) | 3-Tier Knowledge Lifecycle: runtime state → health diagnostics → Git-versioned documentation |
| [Symptom & Diagnostic Code Matrix](kb/symptom-diagnosis-matrix.md) | Master Symptom → Root Cause → Fix Command → Playbook / ADR lookup table |
| [Deep Technical FAQ & Edge Cases](kb/faq-and-edge-cases.md) | Storage paths, lockfiles, air-gapped deployments, CAS garbage collection, and custom ports |

---

## Where to document what

| Change | Update in `docs/` | Update at Repository Root |
|--------|-------------------|--------------------------|
| New architectural decision or trade-off | `adr/NNNN-*.md`, `adr/README.md`, `DOCS_GUIDE.md` | — |
| New operational failure mode or incident | `postmortems/PM-*.md`, `playbooks/PB-*.md`, `kb/symptom-diagnosis-matrix.md` | — |
| New domain model, trait contract, or core service | `api/public-api.md`, `PROJECT_MAP.md`, `CODE_TO_DOC_MAP.md` | `CHANGELOG.md` |
| New CLI flag, subcommand, or MCP tool | `api/cli.md`, `MCP_GUIDE.md`, `papers/companion-brief.md`, `kb/symptom-diagnosis-matrix.md` | `README.md`, `llms.txt` |
| New HTTP route or health metric | `api/public-api.md`, `OPERATIONS.md`, `wiki/metrics-and-entropy-encyclopedia.md` | `README.md` |
| Code restructuring or module reorganization | `PROJECT_MAP.md`, `CODE_TO_DOC_MAP.md`, `architecture/current.md` | `AGENTS.md` |

---

## Release & policy

| Doc | Purpose |
|-----|---------|
| [MAINTAINER.md](MAINTAINER.md) | When to update docs, CI guardrails (`scripts/docs-check.mjs`), link and metric checks |
| [DOCS_GUIDE.md](DOCS_GUIDE.md) | Documentation principles and complete structural taxonomy |
| [CONSTITUTION.md](CONSTITUTION.md) | The 6 immutable laws of HEAV3NS-PRESS |
| [CODEBASE_STANDARDS.md](CODEBASE_STANDARDS.md) | Repository layout, 5-zone discipline, and AI-friendly coding guidelines |
| [SECURITY_BEST_PRACTICES.md](SECURITY_BEST_PRACTICES.md) | Threat model, cryptographic CAS guarantees, path traversal defense, and safe MCP execution |
| [RELEASING.md](RELEASING.md) | Versioning rules, release procedure, and artifact verification |
| [VALIDATION_REPORT.md](../VALIDATION_REPORT.md) | Full test suite results, endurance benchmarks, and Joyzoning audit |

---

## Specifications & workflows

| Topic | Doc |
|-------|-----|
| Canonical 5-Zone Model | [`../spec/00-CANONICAL-MODEL.md`](../spec/00-CANONICAL-MODEL.md) |
| Syntax & Header Placement | [`../spec/01-SYNTAX-AND-HEADERS.md`](../spec/01-SYNTAX-AND-HEADERS.md) |
| Dependency & Composition Rules | [`../spec/02-DEPENDENCY-AND-COMPOSITION-RULES.md`](../spec/02-DEPENDENCY-AND-COMPOSITION-RULES.md) |
| Metrics & Forensic Auditing | [`../spec/03-METRICS-AND-FORENSICS.md`](../spec/03-METRICS-AND-FORENSICS.md) |
| Enforcement Themes & Leniency | [`../spec/04-ENFORCEMENT-AND-LENIENCY.md`](../spec/04-ENFORCEMENT-AND-LENIENCY.md) |
| Portable Operational Substrate | [`../spec/05-PORTABLE-SUBSTRATE-TRINITY.md`](../spec/05-PORTABLE-SUBSTRATE-TRINITY.md) |
| Triad Audit & Planning | [`../workflows/01-TRIAD-AUDIT-PLANNING.md`](../workflows/01-TRIAD-AUDIT-PLANNING.md) |
| Tactical Refactoring SOPs | [`../workflows/02-TACTICAL-REFACTORING-SOPS.md`](../workflows/02-TACTICAL-REFACTORING-SOPS.md) |
| Adopting in Existing Systems | [`../workflows/03-ADOPTING-IN-EXISTING-PROJECTS.md`](../workflows/03-ADOPTING-IN-EXISTING-PROJECTS.md) |
| Autonomous Tick Supervision | [`../workflows/04-AUTONOMOUS-ENDURANCE-AND-TICK-SUPERVISION.md`](../workflows/04-AUTONOMOUS-ENDURANCE-AND-TICK-SUPERVISION.md) |
| CAS Storage & State Reconciliation | [`../workflows/05-CAS-AND-STATE-RECONCILIATION.md`](../workflows/05-CAS-AND-STATE-RECONCILIATION.md) |

---

## Architecture & internals

| Doc | Description |
|-----|-------------|
| [Agent stack](AGENT_STACK.md) | Three-surface map: Spatial Joyzoning + Autonomous Substrate + Agent Tooling |
| [Architecture (current)](architecture/current.md) | 5-zone module structure, execution flow, and storage engine pipeline |
| [ADR Registry](adr/README.md) | Architectural decisions (`ADR-0001..0006`) with considered options and verification |
| [Project map](PROJECT_MAP.md) | 1-to-1 directory and file guide across all zones |
| [Code-to-doc map](CODE_TO_DOC_MAP.md) | Source file → documentation page lookup table |
| [Constitution](CONSTITUTION.md) | Sovereign laws of Category Dismantling, Domain Purity, and Proof-Before-Mutation |
| [MCP Guide](MCP_GUIDE.md) | Model Context Protocol stdio tools, resource schemas, and prompts |

---

## Papers

| Doc | Audience | Purpose |
|-----|----------|---------|
| [Index](papers/README.md) | All | Reading order and verification commands |
| [Companion brief](papers/companion-brief.md) | Leads, evaluators | Executive summary · workspace-verified metrics |
| [Philosophy](papers/philosophy.md) | Architects, builders | *A Philosophy of Autonomous Publishing* — category distillation & deploy-and-abandon |
| [Whitepaper](papers/whitepaper.md) | Engineers | Full technical treatment of CAS, self-healing state reconciliation, and supervisor loops |

---

## Runtime & Programmatic API

| Doc | Topic |
|-----|-------|
| [api/README.md](api/README.md) | API & CLI documentation index |
| [api/public-api.md](api/public-api.md) | Public Rust API crate documentation (`heav3ns-press`) |
| [api/cli.md](api/cli.md) | Complete CLI reference for all 16 commands and `--json` format |
| [api/errors.md](api/errors.md) | Complete error catalog, diagnostic codes, and HTTP/MCP error schemas |
| [MCP Guide](MCP_GUIDE.md) | Native Model Context Protocol (MCP 2024-11-05) tool, prompt, and resource reference |

---

## Local development

**Run full repository verification & documentation guardrails:**

```bash
# Complete repository verification suite
./scripts/verify.sh

# Individual Rust verification commands
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test --all-targets

# Joyzoning sovereign architecture validator
node /Users/bozoegg/Desktop/HEAV3NS-JOY/bin/joy-check.mjs .

# Documentation guardrails verifier
node ./scripts/docs-check.mjs .
```

---

## Principles

1. **1-to-1 with code** — Every architectural diagram, ADR, Playbook, Postmortem, and API page mirrors real Rust source files in `src/`, `tests/`, and `scripts/`.
2. **Zero external database daemons** — The entire storage engine, CAS, WAL, Merkle verification, and HTTP/MCP interfaces run out of a single compact binary with zero external service dependencies.
3. **Diátaxis + Institutional Memory clarity** — Normative architecture (`docs/CONSTITUTION.md`), operational playbooks (`docs/playbooks/`), decision records (`docs/adr/`), blameless postmortems (`docs/postmortems/`), concept wiki (`docs/wiki/`), and symptom KB (`docs/kb/`) each have a dedicated home without duplication.
4. **Measured claims** — All figures, metrics, required sections, hub links, and relative cross-references across every `.md` file are verified by automated tooling.

