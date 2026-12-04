<!-- [LAYER: UI] -->
# Changelog

All notable changes to **HEAV3NS-PRESS** (`heav3ns-press`) are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

---

## [Unreleased]

### Added
- **Full Diátaxis + Institutional Memory Documentation Architecture**:
  - Central documentation hub [`docs/README.md`](docs/README.md), reading paths by audience, and visual architecture diagram.
  - Complete Documentation Guide [`docs/DOCS_GUIDE.md`](docs/DOCS_GUIDE.md) and Code-to-Doc Map [`docs/CODE_TO_DOC_MAP.md`](docs/CODE_TO_DOC_MAP.md).
  - 6 Architecture Decision Records (`docs/adr/ADR-0001..0006`) + template.
  - 5 Operational & Incident Playbooks (`docs/playbooks/PB-01..05`).
  - 5 Blameless SRE Postmortems (`docs/postmortems/PM-001..005`) + template.
  - 3-Tier Knowledge Base (`docs/kb/`) with Symptom Diagnosis Matrix and Technical FAQ.
  - Engineering Wiki (`docs/wiki/`) covering Mental Models, Rust Recipes, Agent Harnesses, and Metrics Math.
  - Research Papers (`docs/papers/`) with Companion Brief, Philosophy, and Technical Whitepaper.
  - Public API (`docs/api/public-api.md`), CLI reference (`docs/api/cli.md`), and Error Catalog (`docs/api/errors.md`).
  - Zero-dependency Node documentation guardrail script `scripts/docs-check.mjs`.

---

## [0.1.0] - 2026-11-09

### Added
- **Total Category Distillation & Rust-Native Foundation**:
  - Dismantled traditional CMS stack: zero dynamic plugins, zero external SQL daemons.
  - 5-zone spatial Joyzoning architecture (`DOMAIN`, `CORE`, `INFRASTRUCTURE`, `PLUMBING`, `UI`) with 0% I/O in domain logic.
  - Autonomous supervisory engine daemon (`AutonomousEngine`) running periodic background health checks, scheduled publishing, self-healing audits, and journal compaction.
  - Crash-resilient append-only Write-Ahead Log (`FileContentStore`) with automatic torn-write truncation and recovery.
  - Sharded Content-Addressable Storage (CAS) with SHA-256 integrity verification.
  - Event-sourced content revisions and deterministic Merkle tree sealed backup snapshots (`BackupManager`).
  - Self-healing state reconciler with automatic bitrot rollback and zero-data-loss quarantine ledger (`StateReconciler`).
  - Native Model Context Protocol (MCP 2024-11-05) stdio server with 8 tools, 2 resources, and 2 prompts.
  - Axum HTTP engine exposing 20 routes (HTML homepage, article views, search, Atom/RSS syndication, XML sitemaps, `/llms.txt`, `/.well-known/agent.json`, and Prometheus `/metrics`).
  - Unified CLI with 16 subcommands and 100% `--json` output parity.
  - Comprehensive unit, integration, and endurance test suites (48 tests passing cleanly).

