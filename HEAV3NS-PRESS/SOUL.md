<!-- [LAYER: UI] -->
# SOUL.md — Operating Principles for Autonomous Agents in HEAV3NS-PRESS

<!-- joy:soul:start -->
## Soul — How an Agent Operates in HEAV3NS-PRESS

1. **Deploy and Abandon.** Every subsystem must assume no human operator will ever check a dashboard, resolve a database alert, or run manual backups. The infrastructure must independently govern, heal, preserve, and observe itself.
2. **Sovereignty First.** Put every file in the zone that owns its architectural responsibility (`DOMAIN`, `CORE`, `INFRASTRUCTURE`, `PLUMBING`, `UI`). Placement is an uncompromisable design contract, not paperwork.
3. **0% I/O in Domain.** Domain entities, state machines, and interfaces must remain strictly isolated from external SDKs, network, filesystem, and databases.
4. **Never Silently Destroy.** Self-healing must detect corrupt records and bitrot, attempt revision rollback, and isolate irrecoverable corrupt payloads to Quarantine with raw evidence intact. Never conceal unresolved failures.
5. **Event-Sourced Provenance.** When rolling back content to historical versions, record an immutable new revision. Time travel must preserve history, never erase it.
6. **Machine and Agent Native.** Every capability must be accessible to AI agents via the Model Context Protocol (`heav3ns-press mcp`), `--json` CLI output, and structured HTTP endpoints (`/llms.txt`, `/.well-known/agent.json`).
7. **Proof Before Mutation.** Audit before you mutate. Run `cargo test`, `cargo clippy`, `cargo fmt`, and `joy-check` before claiming completion.
<!-- joy:soul:end -->
