<!-- [LAYER: UI] -->
# ADR-0003: Agent-Native Model Context Protocol (MCP 2024-11-05), CLI `--json`, and Structured HTTP

- **Status**: Accepted
- **Date**: 2026-11-09
- **Deciders**: HEAV3NS-PRESS Core Architecture Team
- **Technical Story**: [`docs/MCP_GUIDE.md`](../MCP_GUIDE.md) · [`docs/AGENT_STACK.md`](../AGENT_STACK.md)

---

## Status

Accepted — Enforced by [`tests/mcp_test.rs`](../../tests/mcp_test.rs) and integration test suites.

## Context

Publishing systems are increasingly operated, updated, and diagnosed by autonomous AI coding agents (Claude Desktop, Cursor, Antigravity, Windsurf) rather than humans pointing and clicking through web dashboards. Legacy systems either lack programmatic agent interfaces entirely or expose brittle, undocumented REST APIs designed solely for single-page web applications.

### Decision drivers

- **Agent-Native First**: Built-in support for the standard Model Context Protocol (MCP) specification (`2024-11-05`).
- **Complete CLI `--json` Parity**: Every CLI command must produce deterministic, machine-readable JSON on stdout when `--json` is supplied.
- **LLM Context Budget Optimization**: Fast machine discovery via `/llms.txt` and `/.well-known/agent.json`.

### Considered options

1. **Third-Party External MCP Gateway**: Requires running a separate Node.js or Python proxy process between the agent and HEAV3NS-PRESS.
2. **Native Stdio MCP Server Inside the Rust Binary**: Built-in `heav3ns-press mcp` subcommand implementing JSON-RPC 2.0 stdio framing directly in Rust.

## Decision

We chose **Option 2**:
1. Implement a native stdio MCP server inside `src/ui/mcp.rs`.
2. Expose 8 core publishing tools (`publish_post`, `get_post`, `list_posts`, `search_posts`, `inspect_health`, `run_self_healing`, `create_backup`, `rollback_revision`).
3. Provide full `--json` flag coverage across all 16 CLI subcommands.
4. Expose structured discovery endpoints: `GET /llms.txt` and `GET /.well-known/agent.json`.

## Consequences

### Positive

- Zero external bridge software needed; agents configure a single command `heav3ns-press mcp`.
- Deterministic automated scriptability across both CLI and stdio MCP channels.
- Fully compatible with Claude Desktop, Cursor, Windsurf, and Antigravity.

### Negative / trade-offs

- The MCP stdio server must handle concurrent JSON-RPC requests while coordinating with file storage locks.

## Verification

```bash
cargo test --test mcp_test
heav3ns-press status --json
```

- **Code**: [`src/ui/mcp.rs`](../../src/ui/mcp.rs) · [`src/ui/cli.rs`](../../src/ui/cli.rs)
- **Suite**: [`tests/mcp_test.rs`](../../tests/mcp_test.rs)

