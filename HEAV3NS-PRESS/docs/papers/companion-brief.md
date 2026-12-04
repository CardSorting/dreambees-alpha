<!-- [LAYER: UI] -->
# HEAV3NS-PRESS Companion Brief

<p align="center">
  <a href="README.md">Papers Hub</a> ·
  <a href="../README.md">Docs Hub</a> ·
  <a href="philosophy.md">Philosophy</a> ·
  <a href="whitepaper.md">Whitepaper</a>
</p>

An executive summary and workspace-verified metrics brief for **HEAV3NS-PRESS**.

---

## Executive Summary

**HEAV3NS-PRESS** permanently dismantles the traditional Content Management System (CMS) category. In place of bloated PHP runtimes, fragile plugin marketplaces, separate database servers, and perpetual human administrative toil, HEAV3NS-PRESS delivers a single, aggressively compact, Rust-native binary that assumes total responsibility for its own continuous operation.

Deploy it. Entrust it with your content. Walk away.

---

## By The Numbers (Workspace-Verified Metrics)

| Metric | Measured Value | Verification Source |
| :--- | :--- | :--- |
| **Release Version** | `0.1.0` | [`Cargo.toml`](../../Cargo.toml) |
| **External Database Daemons** | `0` (Zero SQL/NoSQL services required) | Architectural design |
| **Plugin Infrastructure** | `0%` (Completely eliminated) | [ADR-0001](../adr/0001-autonomous-distillation-and-deploy-and-abandon.md) |
| **Canonical Architectural Zones** | `5` (`DOMAIN`, `CORE`, `INFRASTRUCTURE`, `PLUMBING`, `UI`) | [`stability.config.json`](../../stability.config.json) |
| **Domain I/O Percentage** | `0.0%` (Mathematical domain purity) | `joy-check` |
| **Unit & Integration Tests** | `48` tests passing cleanly (`0` failures) | `cargo test --all-targets` |
| **Model Context Protocol (MCP)** | `2024-11-05` Stdio (`8` tools · `2` resources · `2` prompts) | [`src/ui/mcp.rs`](../../src/ui/mcp.rs) |
| **CLI Subcommands** | `16` subcommands with 100% `--json` parity | [`src/ui/cli.rs`](../../src/ui/cli.rs) |
| **HTTP Engine Endpoints** | `20` routes (HTML, REST, Feeds, Sitemaps, Health) | [`src/ui/http.rs`](../../src/ui/http.rs) |
| **Joyzoning Stability Index ($SI$)** | `100%` (Entropy Score: `0.0019` — SOVEREIGN) | `joy-check` |
| **Self-Healing Recovery Modes** | `4` (WAL torn write, CAS bitrot rollback, quarantine, compaction) | [`src/core/self_healing.rs`](../../src/core/self_healing.rs) |

---

## Strategic Capabilities

1. **Deploy-and-Abandon Autonomy**: Background supervisor loop executes continuous health checks, scheduled publishing, self-healing audits, and journal compaction.
2. **Cryptographic CAS & Merkle Backups**: Tamper-evident storage addressed by SHA-256 with binary Merkle tree snapshots.
3. **Agent-Native Architecture**: Direct stdio MCP server for Claude Desktop, Cursor, Antigravity, and Windsurf, paired with optimized token context indexing via `/llms.txt`.

