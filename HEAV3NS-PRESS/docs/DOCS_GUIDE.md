<!-- [LAYER: UI] -->
# Documentation Guide

<p align="center">
  <a href="README.md">Docs Hub</a> ·
  <a href="adr/README.md">ADRs</a> ·
  <a href="playbooks/README.md">Playbooks</a> ·
  <a href="wiki/README.md">Wiki</a> ·
  <a href="postmortems/README.md">Postmortems</a> ·
  <a href="kb/README.md">Knowledge Base</a> ·
  <a href="MAINTAINER.md">Maintainer Guide</a>
</p>

Complete map of the **HEAV3NS-PRESS** documentation system, combining the **Diátaxis framework** (Tutorials, How-To Playbooks, Reference, Explanation/Wiki) with **Institutional Engineering Memory** (MADR Architecture Decision Records, Google SRE Blameless Postmortems, and a 3-Tier Knowledge Base), continuously verified by `node ./scripts/docs-check.mjs` ([ADR-0006](adr/0006-diataxis-documentation-and-knowledge-governance.md)).

---

## Principles

1. **1-to-1 with code** — Architecture, ADR, Playbook, Postmortem, Wiki, KB, and API pages mirror real paths under `src/domain/`, `src/core/`, `src/infrastructure/`, `src/plumbing/`, `src/ui/`, `tests/`, and `scripts/`.
2. **Every markdown file is Joyzoned** — Every `.md` file begins with a valid `<!-- [LAYER: <ZONE>] -->` header tag within the first 10KB and passes `node /Users/bozoegg/Desktop/HEAV3NS-JOY/bin/joy-check.mjs .`.
3. **Diátaxis + Institutional Memory separation** — Normative architecture rules live in `docs/CONSTITUTION.md` and `docs/CODEBASE_STANDARDS.md`; repository navigation, ADRs, operational playbooks, engineering wiki, blameless postmortems, knowledge base, executive/technical papers, and programmatic/CLI references live in dedicated subdirectories under `docs/`.
4. **Automated link, taxonomy, & metric verification** — `scripts/docs-check.mjs` verifies that all required docs exist, every hub indexes its children, mandatory ADR/Playbook/Postmortem sections are present, every relative link resolves on disk, and all quantitative claims match the live codebase.

---

## Documentation map

### 1. Navigation & Governance (`docs/`)

| Doc | Purpose |
|-----|---------|
| [README.md](README.md) | Central documentation hub, Diátaxis map, audience reading paths, and Mermaid diagram |
| [DOCS_GUIDE.md](DOCS_GUIDE.md) | Documentation principles and complete directory index |
| [AGENT_STACK.md](AGENT_STACK.md) | Three-surface map: Spatial Joyzoning + Autonomous Substrate + Agent Tooling |
| [PROJECT_MAP.md](PROJECT_MAP.md) | 1-to-1 directory and module map of the repository |
| [CODE_TO_DOC_MAP.md](CODE_TO_DOC_MAP.md) | Source file → documentation page lookup table |
| [CONSTITUTION.md](CONSTITUTION.md) | The 6 immutable laws of the HEAV3NS-PRESS substrate |
| [CODEBASE_STANDARDS.md](CODEBASE_STANDARDS.md) | Repository layout, zone discipline, and AI-friendly coding rules |
| [MAINTAINER.md](MAINTAINER.md) | Update checklist and documentation verification guardrails |
| [GETTING_STARTED.md](GETTING_STARTED.md) | 10-minute tutorial: build, bootstrap, publish, run autonomous daemon, and MCP |
| [GLOSSARY.md](GLOSSARY.md) | Definitions of every framework term, domain concept, and error code |
| [CI_INTEGRATION.md](CI_INTEGRATION.md) | CI pipelines, formatting, clippy, test suites, and Joyzoning enforcement |
| [PROPAGATION.md](PROPAGATION.md) | Autonomous deployment guide, agent prompts, pitches, and cheat sheet |
| [OPERATIONS.md](OPERATIONS.md) | Operator runbook: CLI commands, exit codes, config, systemd, and incidents |
| [SECURITY_BEST_PRACTICES.md](SECURITY_BEST_PRACTICES.md) | Security model, CAS integrity, path traversal defense, and safe MCP execution |
| [RELEASING.md](RELEASING.md) | Versioning rules, release procedure, and artifact validation |
| [MCP_GUIDE.md](MCP_GUIDE.md) | Full reference for Model Context Protocol (MCP 2024-11-05) stdio server |

### 2. Architecture Decision Records (`docs/adr/`)

| Doc | Purpose |
|-----|---------|
| [adr/README.md](adr/README.md) | ADR index, decision dependency graph, and MADR lifecycle rules |
| [adr/0000-adr-template.md](adr/0000-adr-template.md) | Canonical MADR template with mandatory `## Verification` section |
| [adr/0001-autonomous-distillation-and-deploy-and-abandon.md](adr/0001-autonomous-distillation-and-deploy-and-abandon.md) | Total Category Distillation, Elimination of Plugins, and Deploy-and-Abandon Autonomy |
| [adr/0002-zero-io-domain-and-joyzoning-architecture.md](adr/0002-zero-io-domain-and-joyzoning-architecture.md) | Zero-I/O Domain Purity, Contractual Identity (`I<Name>`), and Spatial Joyzoning |
| [adr/0003-agent-native-mcp-and-json-protocols.md](adr/0003-agent-native-mcp-and-json-protocols.md) | Agent-Native Model Context Protocol (MCP 2024-11-05), CLI `--json`, and Structured HTTP |
| [adr/0004-sha256-cas-merkle-backups-and-immutable-revisions.md](adr/0004-sha256-cas-merkle-backups-and-immutable-revisions.md) | Content-Addressable Storage (CAS), Deterministic Merkle Backups, and Event-Sourced Revisions |
| [adr/0005-self-healing-state-reconciliation-and-quarantine.md](adr/0005-self-healing-state-reconciliation-and-quarantine.md) | Proof-Before-Mutation State Reconciliation, Bitrot Rollback, and Zero-Data-Loss Quarantine |
| [adr/0006-diataxis-documentation-and-knowledge-governance.md](adr/0006-diataxis-documentation-and-knowledge-governance.md) | Diátaxis + Institutional Memory Documentation Architecture & Automated Guardrails |

### 3. Operational & Incident Playbooks (`docs/playbooks/`)

| Doc | Purpose |
|-----|---------|
| [playbooks/README.md](playbooks/README.md) | Playbook hub, `SEV-1..4` matrix, and Mermaid triage router |
| [playbooks/architectural-violation-remediation.md](playbooks/architectural-violation-remediation.md) | `PB-01`: Remediating Joyzoning violations (`SPI-201..209`, `SPI-401..403`, Domain I/O leaks) |
| [playbooks/corrupted-state-and-quarantine-recovery.md](playbooks/corrupted-state-and-quarantine-recovery.md) | `PB-02`: Resolving torn WAL writes, CAS bitrot detection, quarantine inspection, and rollback |
| [playbooks/autonomous-engine-stalls-and-drift.md](playbooks/autonomous-engine-stalls-and-drift.md) | `PB-03`: Resolving daemon ticks, host disk saturation (`DEGRADED`/`CRITICAL`), and publishing stalls |
| [playbooks/mcp-and-agent-troubleshooting.md](playbooks/mcp-and-agent-troubleshooting.md) | `PB-04`: Resolving MCP handshake failures, tool execution timeouts, and agent parameter drift |
| [playbooks/backup-and-disaster-recovery.md](playbooks/backup-and-disaster-recovery.md) | `PB-05`: Snapshot verification, cold state restoration, and portable Markdown export/import |

### 4. Engineering Wiki (`docs/wiki/`)

| Doc | Purpose |
|-----|---------|
| [wiki/README.md](wiki/README.md) | Engineering Wiki portal and visual system map |
| [wiki/mental-models.md](wiki/mental-models.md) | The 5 core mental models & analogies of HEAV3NS-PRESS |
| [wiki/rust-recipes.md](wiki/rust-recipes.md) | Rust Joyzoning cookbook: trait contracts, zero-I/O domain, and testing |
| [wiki/mcp-and-agent-harnesses.md](wiki/mcp-and-agent-harnesses.md) | Guide to coding agent integrations (Claude Desktop, Cursor, Antigravity) & `llms.txt` |
| [wiki/metrics-and-entropy-encyclopedia.md](wiki/metrics-and-entropy-encyclopedia.md) | Visual guide to Prometheus `/metrics`, Joyzoning entropy ($E_S$), $SI$, and Tarjan bridges |

### 5. Blameless SRE Postmortems (`docs/postmortems/`)

| Doc | Purpose |
|-----|---------|
| [postmortems/README.md](postmortems/README.md) | Postmortem registry and closed-loop incident learning pipeline |
| [postmortems/0000-postmortem-template.md](postmortems/0000-postmortem-template.md) | Canonical blameless postmortem template (Summary, Root cause, Action items, Lessons learned) |
| [postmortems/PM-001-corrupted-wal-mid-stream-torn-write.md](postmortems/PM-001-corrupted-wal-mid-stream-torn-write.md) | `PM-001`: Mid-stream torn write in WAL during sudden SIGKILL termination |
| [postmortems/PM-002-cas-bit-flip-and-silent-corruption-prevention.md](postmortems/PM-002-cas-bit-flip-and-silent-corruption-prevention.md) | `PM-002`: Disk bitrot detection, hash mismatch, and quarantine isolation |
| [postmortems/PM-003-multibyte-utf8-panic-in-slug-and-excerpt.md](postmortems/PM-003-multibyte-utf8-panic-in-slug-and-excerpt.md) | `PM-003`: Multibyte UTF-8 boundary slice panics in slugification and excerpt formatting |
| [postmortems/PM-004-scheduled-publishing-clock-skew-and-drift.md](postmortems/PM-004-scheduled-publishing-clock-skew-and-drift.md) | `PM-004`: NTP clock adjustments, UTC normalization, and monotonic interval tickers |
| [postmortems/PM-005-path-traversal-via-malicious-content-slugs.md](postmortems/PM-005-path-traversal-via-malicious-content-slugs.md) | `PM-005`: Directory escape attacks (`../../`) prevented via strict slug validation rules |

### 6. Knowledge Base & Knowledge-Based Handling (`docs/kb/`)

| Doc | Purpose |
|-----|---------|
| [kb/README.md](kb/README.md) | Knowledge Base hub and top-10 symptom router |
| [kb/knowledge-handling-architecture.md](kb/knowledge-handling-architecture.md) | Complete 3-Tier Knowledge-Based Handling architecture & diagnostic lifecycle |
| [kb/symptom-diagnosis-matrix.md](kb/symptom-diagnosis-matrix.md) | Master Symptom → Root Cause → Fix Command → Playbook/ADR resolution table |
| [kb/faq-and-edge-cases.md](kb/faq-and-edge-cases.md) | Technical FAQ, storage locations, air-gapped CI, CAS GC, and port configuration |

### 7. Architecture (`docs/architecture/`)

| Doc | Purpose |
|-----|---------|
| [architecture/current.md](architecture/current.md) | System architecture, 5-zone topology, state reconciliation, and persistence flows |

### 8. Papers (`docs/papers/`)

| Doc | Purpose |
|-----|---------|
| [papers/README.md](papers/README.md) | Reading order and verification commands |
| [papers/companion-brief.md](papers/companion-brief.md) | Executive summary with workspace-verified metrics |
| [papers/philosophy.md](papers/philosophy.md) | *A Philosophy of Autonomous Publishing* — category distillation & deploy-and-abandon |
| [papers/whitepaper.md](papers/whitepaper.md) | Full technical whitepaper (CAS Merkle storage, self-healing state reconciliation) |

### 9. Runtime & Programmatic API (`docs/api/`)

| Doc | Purpose |
|-----|---------|
| [api/README.md](api/README.md) | Programmatic API and CLI reference index |
| [api/public-api.md](api/public-api.md) | Public Rust API crate documentation (`heav3ns-press`) |
| [api/cli.md](api/cli.md) | Complete reference for all 16 CLI commands and `--json` schemas |
| [api/errors.md](api/errors.md) | Typed error catalog, diagnostic codes, and HTTP/MCP error formats |

### 10. Normative Specifications & Workflows (`../spec/` & `../workflows/`)

| Doc | Purpose |
|-----|---------|
| [`../spec/00-CANONICAL-MODEL.md`](../spec/00-CANONICAL-MODEL.md) | The 5 canonical zones (`DOMAIN`, `CORE`, `INFRASTRUCTURE`, `PLUMBING`, `UI`) |
| [`../spec/01-SYNTAX-AND-HEADERS.md`](../spec/01-SYNTAX-AND-HEADERS.md) | Multi-language `[LAYER: <ZONE>]` header syntax and placement rules |
| [`../spec/02-DEPENDENCY-AND-COMPOSITION-RULES.md`](../spec/02-DEPENDENCY-AND-COMPOSITION-RULES.md) | Sovereign Dependency Matrix and trait contracts (`I<Name>`) |
| [`../spec/03-METRICS-AND-FORENSICS.md`](../spec/03-METRICS-AND-FORENSICS.md) | Structural Entropy ($E_S$), Stability Index ($SI$), and `SPI-101..403` diagnostics |
| [`../spec/04-ENFORCEMENT-AND-LENIENCY.md`](../spec/04-ENFORCEMENT-AND-LENIENCY.md) | Enforcement themes (`strict`) and non-blocking advisories |
| [`../spec/05-PORTABLE-SUBSTRATE-TRINITY.md`](../spec/05-PORTABLE-SUBSTRATE-TRINITY.md) | Storage and verification triad (WAL, sharded CAS, autonomous supervisor) |
| [`../workflows/01-TRIAD-AUDIT-PLANNING.md`](../workflows/01-TRIAD-AUDIT-PLANNING.md) | Pre-implementation triad review (Architect, Critic, SRE) |
| [`../workflows/02-TACTICAL-REFACTORING-SOPS.md`](../workflows/02-TACTICAL-REFACTORING-SOPS.md) | Producer-Before-Consumer implementation order and refactoring SOPs |
| [`../workflows/03-ADOPTING-IN-EXISTING-PROJECTS.md`](../workflows/03-ADOPTING-IN-EXISTING-PROJECTS.md) | Incremental brownfield migration and adoption playbook |
| [`../workflows/04-AUTONOMOUS-ENDURANCE-AND-TICK-SUPERVISION.md`](../workflows/04-AUTONOMOUS-ENDURANCE-AND-TICK-SUPERVISION.md) | Autonomous supervisor state machine, ticks, and endurance rules |
| [`../workflows/05-CAS-AND-STATE-RECONCILIATION.md`](../workflows/05-CAS-AND-STATE-RECONCILIATION.md) | CAS storage layout, Merkle snapshots, and state reconciliation |

---

## Verification

```bash
./scripts/verify.sh
node ./scripts/docs-check.mjs .
```

