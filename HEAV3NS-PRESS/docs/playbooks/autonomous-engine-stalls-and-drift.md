<!-- [LAYER: UI] -->
# Playbook PB-03: Autonomous Engine Stalls & Drift

<p align="center">
  <a href="README.md">Playbooks Hub</a> ·
  <a href="../OPERATIONS.md">Operations</a> ·
  <a href="../postmortems/PM-004-scheduled-publishing-clock-skew-and-drift.md">PM-004</a> ·
  <a href="../adr/0001-autonomous-distillation-and-deploy-and-abandon.md">ADR-0001</a>
</p>

Operational runbook for diagnosing autonomous supervisor tick stalls, system resource degradation, and scheduled publishing delays.

---

## Triage at a glance

| Symptom | Probable Cause | Immediate Remediation Action |
| :--- | :--- | :--- |
| Health reports `Degraded` or `Critical` | Host disk storage under threshold (<1GB degraded, <100MB critical) | Free host disk space or prune old backups |
| Scheduled articles remain unpublished past target time | System clock skew, paused daemon, or lock contention | Run `heav3ns-press tick` and inspect logs |
| `heav3ns-press serve` exits immediately | Port 8080 already bound or directory unwriteable | Check permissions or launch on alternate port (`--port 8081`) |

---

## Remediation steps

### 1. Diagnosing Resource Degradation

Run system diagnostics to inspect host disk and writeability:

```bash
heav3ns-press doctor --dir .heav3ns --json
```

Check `system_diagnostics.disk_space_free_bytes`. If free disk space is below safety thresholds:
1. Prune ancient backups:
   ```bash
   heav3ns-press backup --prune --keep 5 --dir .heav3ns
   ```
2. Trigger WAL compaction:
   ```bash
   heav3ns-press heal --dir .heav3ns
   ```

### 2. Clearing Scheduled Publishing Stalls

If an article scheduled for past publication has not transitioned to `published`:
1. Check current system UTC time:
   ```bash
   date -u +"%Y-%m-%dT%H:%M:%SZ"
   ```
2. Execute an explicit supervisory tick:
   ```bash
   heav3ns-press tick --dir .heav3ns
   ```
3. Inspect post status:
   ```bash
   heav3ns-press get <slug> --dir .heav3ns
   ```

### 3. Restarting the Daemon

If running under systemd:

```bash
sudo systemctl restart heav3ns-press
sudo journalctl -u heav3ns-press -f --no-tail
```

---

## Verification

Query system health probe:

```bash
curl -f http://127.0.0.1:8080/healthz
curl -f http://127.0.0.1:8080/readyz
```

Expected HTTP Response:
```
HTTP/1.1 200 OK
{"status":"healthy","uptime_seconds":...}
```

