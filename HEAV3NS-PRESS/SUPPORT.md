<!-- [LAYER: UI] -->
# Support & Triage Guide

Thank you for using **HEAV3NS-PRESS**.

---

## Where to Get Help

| Question / Problem | Recommended Resource |
| :--- | :--- |
| **Getting started & installation** | Read [docs/GETTING_STARTED.md](docs/GETTING_STARTED.md) |
| **System diagnostics & health checks** | Run `heav3ns-press doctor` or see [docs/OPERATIONS.md](docs/OPERATIONS.md) |
| **Operational errors & incidents** | Consult [docs/kb/symptom-diagnosis-matrix.md](docs/kb/symptom-diagnosis-matrix.md) and [docs/playbooks/](docs/playbooks/README.md) |
| **Model Context Protocol (MCP)** | See [docs/MCP_GUIDE.md](docs/MCP_GUIDE.md) |
| **Bug reports & feature discussions** | Open an issue on GitHub |
| **Security vulnerabilities** | Review [SECURITY.md](SECURITY.md) for private reporting |

---

## Triage Checklist Before Opening an Issue

Before filing a bug report:
1. Run `heav3ns-press doctor --dir <dir> --json` and inspect output.
2. Run `./scripts/verify.sh` to confirm the local environment and codebase pass all tests.
3. Check `docs/kb/symptom-diagnosis-matrix.md` to see if your symptom has a documented one-line resolution.
4. If an unrecoverable failure occurred, inspect quarantined items using `heav3ns-press quarantine list`.

