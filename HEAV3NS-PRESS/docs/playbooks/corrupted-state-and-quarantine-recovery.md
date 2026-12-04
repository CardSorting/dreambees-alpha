<!-- [LAYER: UI] -->
# Playbook PB-02: Corrupted State & Quarantine Recovery

<p align="center">
  <a href="README.md">Playbooks Hub</a> ·
  <a href="../CONSTITUTION.md">Constitution</a> ·
  <a href="../postmortems/PM-001-corrupted-wal-mid-stream-torn-write.md">PM-001</a> ·
  <a href="../adr/0005-self-healing-state-reconciliation-and-quarantine.md">ADR-0005</a>
</p>

Operational runbook for resolving Write-Ahead Log (WAL) torn writes, CAS bitrot discrepancies, and records isolated in the quarantine ledger.

---

## Triage at a glance

| Symptom / Event | Root Cause | Immediate Action |
| :--- | :--- | :--- |
| `heav3ns-press status` reports quarantined records | SHA-256 CAS hash discrepancy or irrecoverable corrupted record | Run `heav3ns-press quarantine list` |
| Daemon startup warns of torn WAL write | Unclean shutdown (SIGKILL / power loss) during write | Automatic WAL recovery replays valid entries; verify with `heav3ns-press doctor` |
| `ICasStorage::verify_blob_integrity` fails | Physical bitrot or disk corruption | Self-healing triggers rollback to intact revision; check `heav3ns-press revisions <slug>` |

---

## Remediation steps

### 1. Inspecting Quarantined Items

List all quarantined records and inspect reasons:

```bash
heav3ns-press quarantine list --dir .heav3ns
```

Inspect details and raw forensic evidence of a specific item:

```bash
heav3ns-press quarantine inspect <quarantine-id> --dir .heav3ns
```

Raw corrupted payloads are preserved in `.heav3ns/quarantine/payloads/<quarantine-id>.bin`.

### 2. Resolving Quarantined Records

#### Scenario A: Authoritative Source Exists in Backups
Restore the intact item from a verified snapshot:
```bash
heav3ns-press backup --restore <backup-id> --dir .heav3ns
```

#### Scenario B: Quarantined Record is Obsolete / Abandoned
Acknowledge and resolve the quarantine entry:
```bash
heav3ns-press quarantine resolve <quarantine-id> --dir .heav3ns
```

### 3. Triggering State Reconciliation & Self-Healing

Force immediate state reconciliation across all content and storage blobs:

```bash
heav3ns-press heal --dir .heav3ns
```

The engine will:
1. Re-verify SHA-256 hashes of all active articles.
2. Check for missing CAS blobs.
3. Automatically roll back damaged items to the latest intact revision.
4. Compact the append-only WAL if fragmented.

---

## Verification

Confirm that system health reports `Healthy` with zero unresolved quarantine items:

```bash
heav3ns-press doctor --dir .heav3ns
```

Expected JSON snippet:
```json
{
  "health": "Healthy",
  "quarantined_count": 0,
  "corrupted_items": 0
}
```

