<!-- [LAYER: UI] -->
# Playbook PB-04: MCP & Agent Troubleshooting

<p align="center">
  <a href="README.md">Playbooks Hub</a> ·
  <a href="../MCP_GUIDE.md">MCP Guide</a> ·
  <a href="../wiki/mcp-and-agent-harnesses.md">Agent Harnesses</a> ·
  <a href="../adr/0003-agent-native-mcp-and-json-protocols.md">ADR-0003</a>
</p>

Operational runbook for diagnosing Model Context Protocol (MCP 2024-11-05) connection timeouts, agent parameter drift, and tool execution failures.

---

## Triage at a glance

| Symptom | Root Cause | Immediate Action |
| :--- | :--- | :--- |
| Claude Desktop / Cursor fails to connect to MCP | Incorrect binary path or working directory in config | Verify absolute path in `claude_desktop_config.json` |
| MCP tool returns `InvalidParams` error | Agent provided missing or malformed slug, body, or status | Review parameter types against schema in [MCP Guide](../MCP_GUIDE.md) |
| Stdio pipe deadlocks or hangs | Agent sent non-JSON-RPC text on stdin | Ensure client library strictly formats JSON-RPC 2.0 with newlines |

---

## Remediation steps

### 1. Verifying MCP Server Stdio Manually

Test the MCP stdio handshake using a direct JSON-RPC payload:

```bash
echo '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"test-client","version":"1.0.0"}}}' | heav3ns-press mcp --dir .heav3ns
```

Expected Response:
```json
{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2024-11-05","capabilities":{"tools":{},"resources":{},"prompts":{}},"serverInfo":{"name":"heav3ns-press","version":"0.1.0"}}}
```

### 2. Testing Tool Execution over Stdio

Test listing tools:
```bash
echo '{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}' | heav3ns-press mcp --dir .heav3ns
```

Execute `inspect_health` tool:
```bash
echo '{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"inspect_health","arguments":{}}}' | heav3ns-press mcp --dir .heav3ns
```

### 3. Agent Configuration Correction

If Claude Desktop fails to launch the tool, check `~/Library/Application Support/Claude/claude_desktop_config.json`:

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

Restart Claude Desktop and check `mcp.log`.

---

## Verification

Run the integration test suite:

```bash
cargo test --test mcp_test
```

Expected result:
```
test test_mcp_lifecycle_and_tool_execution ... ok
```

