<!-- [LAYER: UI] -->
# Agent Harnesses, Skills, & Model Context Protocol (MCP)

<p align="center">
  <a href="README.md">Wiki Hub</a> ·
  <a href="../MCP_GUIDE.md">MCP Guide</a> ·
  <a href="../AGENT_STACK.md">Agent Stack</a> ·
  <a href="../adr/0003-agent-native-mcp-and-json-protocols.md">ADR-0003</a>
</p>

A guide for AI engineers and developers connecting autonomous coding agents (Claude Desktop, Cursor, Antigravity, Windsurf) to **HEAV3NS-PRESS**.

---

## 1. Overview of Agent Integration Options

| Integration Method | Transport | Best For | Security & Confinement |
| :--- | :--- | :--- | :--- |
| **Model Context Protocol (MCP)** | Stdio JSON-RPC 2.0 | Interactive AI agents (Claude Desktop, Cursor, Antigravity) | Sandboxed in-process tool dispatch; zero shell execution |
| **CLI `--json`** | Subprocess CLI stdout | Bash scripts, cron jobs, background runners | Standard OS process confinement |
| **HTTP REST & Discovery** | TCP / HTTP (`/llms.txt`, `/.well-known/agent.json`) | Web-based agents, remote LLM crawlers | Standard network firewalls & reverse proxy auth |

---

## 2. Setting Up Claude Desktop

Add HEAV3NS-PRESS to `claude_desktop_config.json`:

```json
{
  "mcpServers": {
    "heav3ns-press": {
      "command": "/usr/local/bin/heav3ns-press",
      "args": ["mcp", "--dir", "/var/lib/heav3ns"]
    }
  }
}
```

Once loaded, Claude Desktop displays:
- Tools: `publish_post`, `get_post`, `list_posts`, `search_posts`, `inspect_health`, `run_self_healing`, `create_backup`, `rollback_revision`.
- Resources: `posts://recent`, `health://system`.
- Prompts: `draft_article`, `diagnose_health`.

---

## 3. Cursor & Windsurf IDE Setup

In your project `.cursor/mcp.json` or `.windsurf/mcp.json`:

```json
{
  "mcpServers": {
    "heav3ns-press": {
      "command": "heav3ns-press",
      "args": ["mcp"]
    }
  }
}
```

---

## 4. LLM Context Optimization with `/llms.txt`

When an LLM agent queries `http://127.0.0.1:8080/llms.txt`, it receives an optimized, markdown-formatted directory of available documentation, endpoints, and CLI commands designed to stay within tight token context budgets:

```markdown
# HEAV3NS-PRESS Agent Context Manifest
> Rust-native, autonomous, deploy-and-abandon publishing infrastructure.

## Available Endpoints:
- GET /llms.txt : This context file
- GET /.well-known/agent.json : Machine-readable capability manifest
- GET /api/posts : Content listing and creation
- GET /healthz : Fast liveness probe
- GET /metrics : Prometheus operational metrics
```

