<!-- [LAYER: UI] -->
# Code-to-Doc Map

<p align="center">
  <a href="README.md">Docs Hub</a> ·
  <a href="PROJECT_MAP.md">Project Map</a> ·
  <a href="architecture/current.md">Architecture</a> ·
  <a href="MAINTAINER.md">Maintainer Guide</a>
</p>

This lookup table maps every Rust source file, test, and script in **HEAV3NS-PRESS** directly to its corresponding documentation pages, architectural decisions (ADRs), and operational playbooks.

---

## 1. Domain Layer (`src/domain/`)

| Source File | Primary Documentation | Architectural Decision (ADR) | Playbook / Postmortem |
| :--- | :--- | :--- | :--- |
| `src/domain/mod.rs` | [Project Map](PROJECT_MAP.md) | [ADR-0002](adr/0002-zero-io-domain-and-joyzoning-architecture.md) | [PB-01](playbooks/architectural-violation-remediation.md) |
| `src/domain/content.rs` | [API: Public API](api/public-api.md) | [ADR-0004](adr/0004-sha256-cas-merkle-backups-and-immutable-revisions.md) | [PM-002](postmortems/PM-002-cas-bit-flip-and-silent-corruption-prevention.md) |
| `src/domain/policy.rs` | [Constitution](CONSTITUTION.md) | [ADR-0001](adr/0001-autonomous-distillation-and-deploy-and-abandon.md) | [PM-005](postmortems/PM-005-path-traversal-via-malicious-content-slugs.md) |
| `src/domain/health.rs` | [Operations Runbook](OPERATIONS.md) | [ADR-0005](adr/0005-self-healing-state-reconciliation-and-quarantine.md) | [PB-03](playbooks/autonomous-engine-stalls-and-drift.md) |
| `src/domain/quarantine.rs` | [Architecture](architecture/current.md) | [ADR-0005](adr/0005-self-healing-state-reconciliation-and-quarantine.md) | [PB-02](playbooks/corrupted-state-and-quarantine-recovery.md) |
| `src/domain/audit.rs` | [Security Practices](SECURITY_BEST_PRACTICES.md) | [ADR-0004](adr/0004-sha256-cas-merkle-backups-and-immutable-revisions.md) | [PB-02](playbooks/corrupted-state-and-quarantine-recovery.md) |
| `src/domain/backup.rs` | [Operations Runbook](OPERATIONS.md) | [ADR-0004](adr/0004-sha256-cas-merkle-backups-and-immutable-revisions.md) | [PB-05](playbooks/backup-and-disaster-recovery.md) |
| `src/domain/joyride.rs` | [API: Public API](api/public-api.md) | [ADR-0001](adr/0001-autonomous-distillation-and-deploy-and-abandon.md) | [PB-01](playbooks/architectural-violation-remediation.md) |
| `src/domain/queue.rs` | [Operations Runbook](OPERATIONS.md) | [ADR-0001](adr/0001-autonomous-distillation-and-deploy-and-abandon.md) | [PB-03](playbooks/autonomous-engine-stalls-and-drift.md) |
| `src/domain/interfaces/mod.rs` | [Rust Recipes](wiki/rust-recipes.md) | [ADR-0002](adr/0002-zero-io-domain-and-joyzoning-architecture.md) | [PB-01](playbooks/architectural-violation-remediation.md) |
| `src/domain/interfaces/IContentStore.rs` | [API: Public API](api/public-api.md) | [ADR-0002](adr/0002-zero-io-domain-and-joyzoning-architecture.md) | [PB-01](playbooks/architectural-violation-remediation.md) |
| `src/domain/interfaces/ICasStorage.rs` | [API: Public API](api/public-api.md) | [ADR-0004](adr/0004-sha256-cas-merkle-backups-and-immutable-revisions.md) | [PM-002](postmortems/PM-002-cas-bit-flip-and-silent-corruption-prevention.md) |
| `src/domain/interfaces/IEnvironmentValidator.rs` | [Operations Runbook](OPERATIONS.md) | [ADR-0001](adr/0001-autonomous-distillation-and-deploy-and-abandon.md) | [PB-03](playbooks/autonomous-engine-stalls-and-drift.md) |
| `src/domain/interfaces/IBackupEngine.rs` | [Operations Runbook](OPERATIONS.md) | [ADR-0004](adr/0004-sha256-cas-merkle-backups-and-immutable-revisions.md) | [PB-05](playbooks/backup-and-disaster-recovery.md) |
| `src/domain/interfaces/IStateReconciler.rs` | [Architecture](architecture/current.md) | [ADR-0005](adr/0005-self-healing-state-reconciliation-and-quarantine.md) | [PB-02](playbooks/corrupted-state-and-quarantine-recovery.md) |
| `src/domain/interfaces/joyride_cache.rs` | [API: Public API](api/public-api.md) | [ADR-0001](adr/0001-autonomous-distillation-and-deploy-and-abandon.md) | [PB-01](playbooks/architectural-violation-remediation.md) |
| `src/domain/interfaces/job_queue.rs` | [Operations Runbook](OPERATIONS.md) | [ADR-0001](adr/0001-autonomous-distillation-and-deploy-and-abandon.md) | [PB-03](playbooks/autonomous-engine-stalls-and-drift.md) |

---

## 2. Core Layer (`src/core/`)

| Source File | Primary Documentation | Architectural Decision (ADR) | Playbook / Postmortem |
| :--- | :--- | :--- | :--- |
| `src/core/mod.rs` | [Project Map](PROJECT_MAP.md) | [ADR-0002](adr/0002-zero-io-domain-and-joyzoning-architecture.md) | [PB-01](playbooks/architectural-violation-remediation.md) |
| `src/core/engine.rs` | [Operations Runbook](OPERATIONS.md) | [ADR-0001](adr/0001-autonomous-distillation-and-deploy-and-abandon.md) | [PB-03](playbooks/autonomous-engine-stalls-and-drift.md) |
| `src/core/content_service.rs` | [API: Public API](api/public-api.md) | [ADR-0004](adr/0004-sha256-cas-merkle-backups-and-immutable-revisions.md) | [PM-005](postmortems/PM-005-path-traversal-via-malicious-content-slugs.md) |
| `src/core/self_healing.rs` | [Architecture](architecture/current.md) | [ADR-0005](adr/0005-self-healing-state-reconciliation-and-quarantine.md) | [PB-02](playbooks/corrupted-state-and-quarantine-recovery.md) |
| `src/core/preservation.rs` | [Operations Runbook](OPERATIONS.md) | [ADR-0004](adr/0004-sha256-cas-merkle-backups-and-immutable-revisions.md) | [PB-05](playbooks/backup-and-disaster-recovery.md) |
| `src/core/joyride.rs` | [API: Public API](api/public-api.md) | [ADR-0001](adr/0001-autonomous-distillation-and-deploy-and-abandon.md) | [PB-01](playbooks/architectural-violation-remediation.md) |
| `src/core/queue.rs` | [Operations Runbook](OPERATIONS.md) | [ADR-0001](adr/0001-autonomous-distillation-and-deploy-and-abandon.md) | [PB-03](playbooks/autonomous-engine-stalls-and-drift.md) |

---

## 3. Infrastructure Layer (`src/infrastructure/`)

| Source File | Primary Documentation | Architectural Decision (ADR) | Playbook / Postmortem |
| :--- | :--- | :--- | :--- |
| `src/infrastructure/mod.rs` | [Project Map](PROJECT_MAP.md) | [ADR-0002](adr/0002-zero-io-domain-and-joyzoning-architecture.md) | [PB-01](playbooks/architectural-violation-remediation.md) |
| `src/infrastructure/file_store.rs` | [Architecture](architecture/current.md) | [ADR-0004](adr/0004-sha256-cas-merkle-backups-and-immutable-revisions.md) | [PM-001](postmortems/PM-001-corrupted-wal-mid-stream-torn-write.md) |
| `src/infrastructure/cas_store.rs` | [Whitepaper](papers/whitepaper.md) | [ADR-0004](adr/0004-sha256-cas-merkle-backups-and-immutable-revisions.md) | [PM-002](postmortems/PM-002-cas-bit-flip-and-silent-corruption-prevention.md) |
| `src/infrastructure/sys_inspector.rs` | [Operations Runbook](OPERATIONS.md) | [ADR-0001](adr/0001-autonomous-distillation-and-deploy-and-abandon.md) | [PB-03](playbooks/autonomous-engine-stalls-and-drift.md) |
| `src/infrastructure/backup_manager.rs` | [Operations Runbook](OPERATIONS.md) | [ADR-0004](adr/0004-sha256-cas-merkle-backups-and-immutable-revisions.md) | [PB-05](playbooks/backup-and-disaster-recovery.md) |
| `src/infrastructure/state_reconciler.rs` | [Architecture](architecture/current.md) | [ADR-0005](adr/0005-self-healing-state-reconciliation-and-quarantine.md) | [PB-02](playbooks/corrupted-state-and-quarantine-recovery.md) |

---

## 4. Plumbing Layer (`src/plumbing/`)

| Source File | Primary Documentation | Architectural Decision (ADR) | Playbook / Postmortem |
| :--- | :--- | :--- | :--- |
| `src/plumbing/mod.rs` | [Project Map](PROJECT_MAP.md) | [ADR-0002](adr/0002-zero-io-domain-and-joyzoning-architecture.md) | [PB-01](playbooks/architectural-violation-remediation.md) |
| `src/plumbing/hash.rs` | [Whitepaper](papers/whitepaper.md) | [ADR-0004](adr/0004-sha256-cas-merkle-backups-and-immutable-revisions.md) | [PM-002](postmortems/PM-002-cas-bit-flip-and-silent-corruption-prevention.md) |
| `src/plumbing/slug.rs` | [Security Practices](SECURITY_BEST_PRACTICES.md) | [ADR-0001](adr/0001-autonomous-distillation-and-deploy-and-abandon.md) | [PM-005](postmortems/PM-005-path-traversal-via-malicious-content-slugs.md) |
| `src/plumbing/markdown.rs` | [API: Public API](api/public-api.md) | [ADR-0001](adr/0001-autonomous-distillation-and-deploy-and-abandon.md) | [PM-003](postmortems/PM-003-multibyte-utf8-panic-in-slug-and-excerpt.md) |
| `src/plumbing/time.rs` | [API: Public API](api/public-api.md) | [ADR-0001](adr/0001-autonomous-distillation-and-deploy-and-abandon.md) | [PM-004](postmortems/PM-004-scheduled-publishing-clock-skew-and-drift.md) |
| `src/plumbing/id.rs` | [API: Public API](api/public-api.md) | [ADR-0001](adr/0001-autonomous-distillation-and-deploy-and-abandon.md) | [PB-01](playbooks/architectural-violation-remediation.md) |

---

## 5. UI Layer (`src/ui/`, `src/main.rs`)

| Source File | Primary Documentation | Architectural Decision (ADR) | Playbook / Postmortem |
| :--- | :--- | :--- | :--- |
| `src/main.rs` | [Architecture](architecture/current.md) | [ADR-0001](adr/0001-autonomous-distillation-and-deploy-and-abandon.md) | [PB-01](playbooks/architectural-violation-remediation.md) |
| `src/lib.rs` | [API: Public API](api/public-api.md) | [ADR-0002](adr/0002-zero-io-domain-and-joyzoning-architecture.md) | [PB-01](playbooks/architectural-violation-remediation.md) |
| `src/ui/mod.rs` | [Project Map](PROJECT_MAP.md) | [ADR-0002](adr/0002-zero-io-domain-and-joyzoning-architecture.md) | [PB-01](playbooks/architectural-violation-remediation.md) |
| `src/ui/cli.rs` | [API: CLI Reference](api/cli.md) | [ADR-0003](adr/0003-agent-native-mcp-and-json-protocols.md) | [PB-04](playbooks/mcp-and-agent-troubleshooting.md) |
| `src/ui/http.rs` | [Operations Runbook](OPERATIONS.md) | [ADR-0003](adr/0003-agent-native-mcp-and-json-protocols.md) | [PB-03](playbooks/autonomous-engine-stalls-and-drift.md) |
| `src/ui/mcp.rs` | [MCP Guide](MCP_GUIDE.md) | [ADR-0003](adr/0003-agent-native-mcp-and-json-protocols.md) | [PB-04](playbooks/mcp-and-agent-troubleshooting.md) |
| `src/ui/formatter.rs` | [API: CLI Reference](api/cli.md) | [ADR-0003](adr/0003-agent-native-mcp-and-json-protocols.md) | [PM-003](postmortems/PM-003-multibyte-utf8-panic-in-slug-and-excerpt.md) |
| `src/ui/views.rs` | [Operations Runbook](OPERATIONS.md) | [ADR-0001](adr/0001-autonomous-distillation-and-deploy-and-abandon.md) | [PB-01](playbooks/architectural-violation-remediation.md) |

