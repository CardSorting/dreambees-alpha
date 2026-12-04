<!-- [LAYER: UI] -->
# HEAV3NS-PRESS Operations Runbook

<p align="center">
  <a href="README.md">Docs Hub</a> ·
  <a href="playbooks/README.md">Playbooks</a> ·
  <a href="kb/symptom-diagnosis-matrix.md">Symptom Matrix</a> ·
  <a href="api/cli.md">CLI Reference</a>
</p>

Comprehensive operational guide for system administrators, site reliability engineers (SREs), and autonomous agents operating **HEAV3NS-PRESS** in production.

---

## 1. Systemd Service Configuration

Create `/etc/systemd/system/heav3ns-press.service`:

```ini
[Unit]
Description=HEAV3NS-PRESS Autonomous Publishing Infrastructure
After=network.target

[Service]
Type=simple
User=heav3ns
Group=heav3ns
WorkingDirectory=/var/lib/heav3ns
ExecStart=/usr/local/bin/heav3ns-press serve --port 8080 --dir /var/lib/heav3ns
Restart=always
RestartSec=5s
LimitNOFILE=65536

# Sandboxing & Hardening
ProtectSystem=full
ProtectHome=true
NoNewPrivileges=true
PrivateTmp=true

[Install]
WantedBy=multi-user.target
```

Enable and start:
```bash
sudo systemctl daemon-reload
sudo systemctl enable --now heav3ns-press
```

---

## 2. Directory Layout & Data Storage

Inside the root directory (e.g. `/var/lib/heav3ns` or `.heav3ns`):

```
.heav3ns/
├── config.json         # Engine configuration & autonomous parameters
├── storage/            # Live content storage
│   ├── items.json      # Primary content metadata & snapshot
│   ├── content.wal     # Append-only Write-Ahead Log
│   └── slugs.map       # Quick slug-to-ID lookup map
├── cas/                # Content-Addressable Storage (2-character hex sharded)
│   ├── 0a/
│   ├── 4f/
│   └── ...
├── backups/            # Verified atomic snapshots with Merkle roots
│   └── backup-2026-11-09T...json
└── quarantine/         # Isolated corrupted records with raw payloads
    ├── ledger.json
    └── payloads/
```

---

## 3. Operational Exit Codes

| Exit Code | Meaning | Operator Action |
| :---: | :--- | :--- |
| `0` | Success | Normal operation |
| `1` | General error / validation failure / CLI syntax | Inspect stderr or run with `--json` |
| `2` | Degraded health state or unrecoverable bitrot | Run `heav3ns-press doctor` and inspect quarantine |

---

## 4. Operational Inspection Commands

```bash
# Real-time status report
heav3ns-press status --dir /var/lib/heav3ns

# Full system diagnostics & environment inspection
heav3ns-press doctor --dir /var/lib/heav3ns

# Trigger immediate self-healing cycle
heav3ns-press heal --dir /var/lib/heav3ns

# Create an immediate cryptographic backup snapshot
heav3ns-press backup --dir /var/lib/heav3ns

# Inspect quarantined records
heav3ns-press quarantine list --dir /var/lib/heav3ns
```

---

## 5. Prometheus Metrics Reference

Endpoint: `GET /metrics`

| Metric | Type | Description |
| :--- | :--- | :--- |
| `heav3ns_press_uptime_seconds` | Gauge | Continuous daemon uptime in seconds |
| `heav3ns_press_content_total` | Gauge | Total number of content items in storage |
| `heav3ns_press_content_published` | Gauge | Total published content items |
| `heav3ns_press_content_draft` | Gauge | Total draft content items |
| `heav3ns_press_content_scheduled` | Gauge | Total scheduled content items |
| `heav3ns_press_quarantined_items` | Gauge | Number of isolated damaged records |
| `heav3ns_press_health_status` | Gauge | System health status (`0`=Healthy, `1`=Degraded, `2`=Critical) |
| `heav3ns_press_disk_free_bytes` | Gauge | Host available storage in bytes |

