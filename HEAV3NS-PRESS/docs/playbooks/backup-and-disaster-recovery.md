<!-- [LAYER: UI] -->
# Playbook PB-05: Backup & Disaster Recovery

<p align="center">
  <a href="README.md">Playbooks Hub</a> ·
  <a href="../OPERATIONS.md">Operations</a> ·
  <a href="../adr/0004-sha256-cas-merkle-backups-and-immutable-revisions.md">ADR-0004</a> ·
  <a href="../papers/whitepaper.md">Whitepaper</a>
</p>

Operational runbook for taking cryptographically verified Merkle backups, performing cold disaster recovery, and migrating state via portable Markdown exports.

---

## Triage at a glance

| Scenario | Objective | Primary Command |
| :--- | :--- | :--- |
| **Scheduled Backup Verification** | Confirm all backup snapshots have valid Merkle roots | `heav3ns-press backup --list --verify` |
| **Accidental Deletion / Mass Tampering** | Roll back entire publishing root to a known intact backup snapshot | `heav3ns-press backup --restore <backup-id>` |
| **Cold Disaster Recovery** | Restore state onto a fresh empty host from backup archives | `heav3ns-press init && heav3ns-press backup --restore <id>` |
| **Inter-System Migration** | Export articles to portable Markdown frontmatter files | `heav3ns-press export ./export-dir` |

---

## Remediation steps

### 1. Creating a Cryptographically Verified Snapshot

Trigger a new backup snapshot:

```bash
heav3ns-press backup --dir .heav3ns
```

Output:
```
--> Backup created successfully!
    Backup ID:   backup-2026-11-09T15-04-12Z
    Items:       42
    Merkle Root: 7f83b1657ff1fc53b92dc18148a1d65dfc2d4b1fa3d677284addd200126d9069
```

### 2. Restoring from a Snapshot

1. Stop the running daemon if active:
   ```bash
   sudo systemctl stop heav3ns-press
   ```
2. Verify available backups:
   ```bash
   heav3ns-press backup --list --dir .heav3ns
   ```
3. Execute atomic restoration:
   ```bash
   heav3ns-press backup --restore backup-2026-11-09T15-04-12Z --dir .heav3ns
   ```
4. Restart daemon:
   ```bash
   sudo systemctl start heav3ns-press
   ```

### 3. Portable Markdown Migration

If restoring across major architectural upgrades or to an external platform:

Export all articles to standard markdown with YAML frontmatter:
```bash
heav3ns-press export ./portable-export --dir .heav3ns
```

Import into a fresh HEAV3NS-PRESS instance:
```bash
heav3ns-press import ./portable-export --dir .heav3ns-new
```

---

## Verification

Test the roundtrip integrity of backups and preservation engines:

```bash
cargo test --package heav3ns-press --lib core::preservation
cargo test test_snapshot_corrupted_json_autonomous_recovery
```

Expected result:
```
test core::preservation::tests::test_portable_export_and_import ... ok
test test_snapshot_corrupted_json_autonomous_recovery ... ok
```

