<!-- [LAYER: CORE] -->
# Workflow 04 — Autonomous Endurance & Tick Supervision

## 1. The Autonomous Supervisor State Loop

The continuous supervisory tick loop runs periodically inside `heav3ns-press serve` (default: every 60 seconds) or discretely via `heav3ns-press tick`.

```mermaid
stateDiagram-v2
  [*] --> ValidateEnvironment
  ValidateEnvironment --> CheckScheduled: Storage Writeable & Disk OK
  ValidateEnvironment --> AlertDegraded: Free Space < 1GB
  ValidateEnvironment --> AlertCritical: Free Space < 100MB

  CheckScheduled --> PublishReady: Now >= PublishAt
  CheckScheduled --> AuditIntegrity: No Scheduled Items

  PublishReady --> AuditIntegrity: Transition Scheduled to Published

  AuditIntegrity --> CheckCAS: Audit SHA-256 Hashes
  CheckCAS --> ReconcileRollback: Bitrot Discovered
  CheckCAS --> CompactJournal: Hashes Valid

  ReconcileRollback --> CompactJournal
  CompactJournal --> RefreshMetrics: WAL Compaction if > 10MB
  RefreshMetrics --> [*]
```

---

## 2. Invariants for Continuous Operation

1. **Non-Blocking Execution**: Background supervisory tasks must never block incoming HTTP requests or MCP tool executions.
2. **Deterministic Ticks**: A tick must never execute a state mutation without writing to the WAL first.
3. **Idempotence**: Running `heav3ns-press tick` multiple times on identical state yields identical results.
