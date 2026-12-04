<!-- [LAYER: UI] -->
# Symptom & Diagnostic Code Resolution Matrix

<p align="center">
  <a href="README.md">KB Hub</a> ·
  <a href="../playbooks/README.md">Playbooks</a> ·
  <a href="../api/errors.md">Error Catalog</a> ·
  <a href="../OPERATIONS.md">Operations</a>
</p>

Master lookup table mapping operational symptoms, diagnostic codes, and error responses to root causes, one-line resolution commands, and associated playbooks/ADRs.

---

## Symptom Resolution Table

| Symptom / Code | Probable Root Cause | One-Line Fix Command | Reference Playbook / ADR |
| :--- | :--- | :--- | :--- |
| `SPI-206` (Domain I/O Leak) | Concrete I/O crate imported in `src/domain/` | Extract trait into `src/domain/interfaces/` | [PB-01](../playbooks/architectural-violation-remediation.md) · [ADR-0002](../adr/0002-zero-io-domain-and-joyzoning-architecture.md) |
| `SPI-208` (Missing Header Tag) | File missing `// [LAYER: <ZONE>]` header | Add appropriate layer comment on line 1 | [PB-01](../playbooks/architectural-violation-remediation.md) · [ADR-0002](../adr/0002-zero-io-domain-and-joyzoning-architecture.md) |
| `SPI-209` (Import Depth Exceeded) | Relative import traverses >3 parent levels | Use crate-root import (`crate::...`) | [PB-01](../playbooks/architectural-violation-remediation.md) · [ADR-0002](../adr/0002-zero-io-domain-and-joyzoning-architecture.md) |
| `HealthState::Degraded` | Free disk space < 1GB or isolated quarantine records | `heav3ns-press doctor` | [PB-03](../playbooks/autonomous-engine-stalls-and-drift.md) |
| `HealthState::Critical` | Free disk space < 100MB or unwriteable directory | `heav3ns-press backup --prune` | [PB-03](../playbooks/autonomous-engine-stalls-and-drift.md) |
| `QuarantinedRecordsDetected` | Cryptographic hash mismatch on CAS payload | `heav3ns-press quarantine list` | [PB-02](../playbooks/corrupted-state-and-quarantine-recovery.md) · [ADR-0005](../adr/0005-self-healing-state-reconciliation-and-quarantine.md) |
| `WAL_TORN_WRITE_RECOVERED` | Unclean shutdown during disk write | Automatic on boot; check `heav3ns-press doctor` | [PM-001](../postmortems/PM-001-corrupted-wal-mid-stream-torn-write.md) |
| `ScheduledPostUnpublished` | Clock drift or daemon process halted | `heav3ns-press tick` | [PM-004](../postmortems/PM-004-scheduled-publishing-clock-skew-and-drift.md) |
| `MCPHandshakeTimeout` | Client sent malformed JSON or invalid path | Verify command path in agent config | [PB-04](../playbooks/mcp-and-agent-troubleshooting.md) · [ADR-0003](../adr/0003-agent-native-mcp-and-json-protocols.md) |
| `InvalidSlugFormat` | Slug contains invalid characters or path traversal | Use lowercase alphanumeric with single hyphens | [PM-005](../postmortems/PM-005-path-traversal-via-malicious-content-slugs.md) |
| `PortAlreadyBound` (8080) | Another process running on port 8080 | `heav3ns-press serve --port 8081` | [Operations Runbook](../OPERATIONS.md) |
| `MerkleRootMismatch` | Backup snapshot file tampered or incomplete | Re-create backup: `heav3ns-press backup` | [PB-05](../playbooks/backup-and-disaster-recovery.md) · [ADR-0004](../adr/0004-sha256-cas-merkle-backups-and-immutable-revisions.md) |

