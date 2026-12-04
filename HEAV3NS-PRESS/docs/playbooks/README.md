<!-- [LAYER: UI] -->
# Operational & Incident Playbooks

<p align="center">
  <a href="../README.md">Docs Hub</a> ·
  <a href="../adr/README.md">ADRs</a> ·
  <a href="../wiki/README.md">Wiki</a> ·
  <a href="../postmortems/README.md">Postmortems</a> ·
  <a href="../kb/README.md">Knowledge Base</a> ·
  <a href="../OPERATIONS.md">Operations Runbook</a>
</p>

Step-by-step incident response and troubleshooting playbooks for **HEAV3NS-PRESS**, modeled on **Google SRE** and **PagerDuty** incident runbooks.

---

## Triage router (pick the right playbook in 10 seconds)

```mermaid
flowchart TD
  START["What incident or failure occurred?"]
  START -->|"joy-check fails, SPI-201..209, domain I/O leaks"| PB1["PB-01: Architectural Violation Remediation"]
  START -->|"Bitrot detected, WAL torn write, corrupted items in quarantine"| PB2["PB-02: Corrupted State & Quarantine Recovery"]
  START -->|"Autonomous tick fails, daemon stuck, disk space full, schedule stall"| PB3["PB-03: Autonomous Engine Stalls & Drift"]
  START -->|"MCP connection fails, tool execution error, JSON parsing error"| PB4["PB-04: MCP & Agent Troubleshooting"]
  START -->|"Cold disaster recovery, snapshot restoration, portable export/import"| PB5["PB-05: Backup & Disaster Recovery"]
```

---

## Playbook catalog & severity matrix

| ID | Playbook | Severity | Trigger Symptoms / Error Codes | First Command to Run |
| :--- | :--- | :---: | :--- | :--- |
| **[PB-01](architectural-violation-remediation.md)** | [Architectural Violation Remediation](architectural-violation-remediation.md) | `SEV-2` (CI Block) | `SPI-206` (Domain I/O), `SPI-208` (Header), `SPI-209` (Depth) | `node /Users/bozoegg/Desktop/HEAV3NS-JOY/bin/joy-check.mjs .` |
| **[PB-02](corrupted-state-and-quarantine-recovery.md)** | [Corrupted State & Quarantine Recovery](corrupted-state-and-quarantine-recovery.md) | `SEV-1` (Data Integrity) | `HashMismatch`, `BitrotDetected`, WAL torn write, Quarantined records | `heav3ns-press quarantine list` |
| **[PB-03](autonomous-engine-stalls-and-drift.md)** | [Autonomous Engine Stalls & Drift](autonomous-engine-stalls-and-drift.md) | `SEV-1` (Daemon Stall) | `DiskFull`, `HealthCritical`, scheduled items not publishing | `heav3ns-press doctor` |
| **[PB-04](mcp-and-agent-troubleshooting.md)** | [MCP & Agent Troubleshooting](mcp-and-agent-troubleshooting.md) | `SEV-3` (Agent Tooling) | MCP handshake timeout, tool argument validation errors | `heav3ns-press status --json` |
| **[PB-05](backup-and-disaster-recovery.md)** | [Backup & Disaster Recovery](backup-and-disaster-recovery.md) | `SEV-1` (Catastrophic) | Complete storage loss, host migration, cold restore | `heav3ns-press backup --list` |

---

## Standard operating discipline for responders & agents

1. **Diagnose before mutating**: Always inspect current state with non-destructive commands (`heav3ns-press status --json`, `heav3ns-press doctor`, `heav3ns-press quarantine list`) before triggering writes.
2. **Never silently delete**: If an item payload is corrupt, ensure it is safely preserved in quarantine with raw forensic bytes intact.
3. **Verify post-remediation**: Always run `./scripts/verify.sh` to confirm that repairs left zero lingering regressions.
4. **Promote new incidents**: When resolving a novel incident, file a blameless postmortem in [`docs/postmortems/`](../postmortems/README.md) and update [`docs/kb/symptom-diagnosis-matrix.md`](../kb/symptom-diagnosis-matrix.md).

