<!-- [LAYER: UI] -->
# Programmatic API & CLI Reference

<p align="center">
  <a href="../README.md">Docs Hub</a> ·
  <a href="public-api.md">Public Rust API</a> ·
  <a href="cli.md">CLI Reference</a> ·
  <a href="errors.md">Error Catalog</a> ·
  <a href="../MCP_GUIDE.md">MCP Guide</a>
</p>

Comprehensive technical reference documentation for the Rust crate API, command-line interface, Model Context Protocol server, and error diagnostics of **HEAV3NS-PRESS**.

---

## API & CLI navigation

```mermaid
flowchart TD
  API["Public Rust API (heav3ns-press crate)"]
  CLI["Unified CLI (16 Commands)"]
  MCP["Stdio MCP Server (8 Tools)"]
  HTTP["Axum HTTP Routes (20 Endpoints)"]
  ERR["Error Catalog (Diagnostic Codes)"]

  API --> CLI
  API --> MCP
  API --> HTTP
  CLI --> ERR
  MCP --> ERR
  HTTP --> ERR
```

| Reference Doc | Scope | Audience |
| :--- | :--- | :--- |
| **[Public Rust API](public-api.md)** | Rust crate structs, domain models, traits (`I*`), and core services | Rust library consumers & contributors |
| **[CLI Reference](cli.md)** | All 16 subcommands, global flags, and machine-readable `--json` schemas | System administrators & shell script authors |
| **[Error Catalog & Diagnostics](errors.md)** | Complete listing of diagnostic codes, HTTP status codes, and recovery procedures | On-call engineers & AI coding agents |
| **[MCP Reference Guide](../MCP_GUIDE.md)** | Native Model Context Protocol (MCP 2024-11-05) tool and resource schemas | AI engineers & agent harness integrators |

---

## Verification

Test the programmatic API and CLI suites:

```bash
cargo test --all-targets
heav3ns-press --help
```

