<!-- [LAYER: CORE] -->
# Workflow 02 — Tactical Refactoring Standard Operating Procedures (SOPs)

## 1. Producer-Before-Consumer Implementation Order

When implementing features across multiple zones, always proceed in dependency order:

```
1. PLUMBING (Pure helpers) -> 2. DOMAIN (Models & Traits) -> 3. INFRASTRUCTURE (Adapters) -> 4. CORE (Orchestration) -> 5. UI (CLI/HTTP/MCP)
```

Never author UI routes before the underlying domain trait and core service are tested and compiled.

---

## 2. Standard Refactoring SOPs

### SOP-1: Extracting Traits from Concrete Adapters
1. Inspect the public methods of the infrastructure struct.
2. Define the trait in `src/domain/interfaces/I<Name>.rs`.
3. Implement the trait on the struct in `src/infrastructure/`.
4. Update `CORE` to take `Arc<dyn I<Name>>`.

### SOP-2: Resolving Circular Dependencies
1. Identify the cycle between two modules.
2. Move common structs to `src/domain/`.
3. Move pure functions to `src/plumbing/`.
4. Use trait injection to decouple the remaining types.

### SOP-3: Adding a New MCP Tool
1. Define the capability in `ContentService` or `AutonomousEngine`.
2. Add the tool definition to `tools/list` schema in `src/ui/mcp.rs`.
3. Add tool execution logic to `tools/call` handler in `src/ui/mcp.rs`.
4. Add integration test in `tests/mcp_test.rs`.
5. Update `docs/MCP_GUIDE.md`.

