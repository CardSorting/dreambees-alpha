<!-- [LAYER: UI] -->
# HEAV3NS-PRESS Project Map

<p align="center">
  <a href="README.md">Docs Hub</a> ·
  <a href="CODE_TO_DOC_MAP.md">Code-to-Doc Map</a> ·
  <a href="architecture/current.md">Architecture</a> ·
  <a href="CONSTITUTION.md">Constitution</a> ·
  <a href="CODEBASE_STANDARDS.md">Codebase Standards</a>
</p>

A complete 1-to-1 architectural directory and module map for **HEAV3NS-PRESS**.

```
                           +--------------------------+
                           |        src/main.rs       |
                           |    (Composition Root)    |
                           +------------+-------------+
                                        |
                  +---------------------+---------------------+
                  |                                           |
                  v                                           v
       +----------------------+                   +----------------------+
       |       src/ui/        |                   | src/infrastructure/  |
       |  - cli.rs            |                   |  - cas_store.rs      |
       |  - http.rs           |                   |  - file_store.rs     |
       |  - mcp.rs            |                   |  - sys_inspector.rs  |
       |  - formatter.rs      |                   |  - backup_manager.rs |
       |  - views.rs          |                   |  - state_reconciler  |
       +----------+-----------+                   +----------+-----------+
                  |                                          |
                  |                                          | (implements)
                  v                                          |
       +----------------------+                              |
       |      src/core/       |                              |
       |  - engine.rs         |                              |
       |  - content_service   |                              |
       |  - self_healing.rs   |                              |
       |  - preservation.rs   |                              |
       +----------+-----------+                              |
                  |                                          v
                  |          +-------------------------------------------+
                  +--------> |               src/domain/                 |
                             |  - content.rs    - policy.rs   - health.rs|
                             |  - quarantine.rs - audit.rs    - backup.rs|
                             |  - interfaces/ (IContentStore, etc.)      |
                             +---------------------+---------------------+
                                                   |
                                                   v
                                     +---------------------------+
                                     |       src/plumbing/       |
                                     |  - hash.rs     - slug.rs  |
                                     |  - markdown.rs - id.rs    |
                                     |  - time.rs                |
                                     +---------------------------+
```

---

## 1. Domain Layer (`src/domain/`) — Zone: `DOMAIN`

Pure business logic, lifecycle states, domain entities, policies, and formal interface contracts. **Invariant: 0% I/O**.

| Path | Primary Exports / Responsibilities |
| :--- | :--- |
| `src/domain/mod.rs` | Module exports and domain zone declaration |
| `src/domain/content.rs` | `ContentItem`, `ContentRevision`, `ContentStatus`, `PublishSchedule`, checksum computation, bitrot detection |
| `src/domain/policy.rs` | `PublishingPolicy`, `RetentionPolicy`, `ResourceLimits`, reserved slugs, validation rules |
| `src/domain/health.rs` | `SystemDiagnostics`, `ComponentHealth`, `HealthState` (`Healthy`, `Degraded`, `Critical`), disk thresholds |
| `src/domain/quarantine.rs` | `QuarantineRecord`, `QuarantineLedger`, `QuarantineReason`, bitrot isolation records |
| `src/domain/audit.rs` | `AuditEntry`, `AuditEventType`, `AuditLog`, provenance tracking |
| `src/domain/backup.rs` | `BackupManifest`, `BackupItemMetadata`, Merkle root validation contracts |
| `src/domain/joyride.rs` | `JoyRideKind`, `JoyRideEntry`, `JoyRideStats`, `AdmissionPolicy`, `CacheKeyBuilder` (Bounded execution cache models) |
| `src/domain/queue.rs` | `JobRecord`, `JobState`, `QueueStats`, `QueueOptions` (BroccoliQueue background job models & state machine) |
| `src/domain/interfaces/mod.rs` | Domain trait interfaces for dependency inversion |
| `src/domain/interfaces/IContentStore.rs` | Formal trait contract for persistent content storage and revision lookup |
| `src/domain/interfaces/ICasStorage.rs` | Formal trait contract for Content-Addressable Storage (CAS) |
| `src/domain/interfaces/IEnvironmentValidator.rs` | Formal trait contract for disk space, writeability, and resource monitoring |
| `src/domain/interfaces/IBackupEngine.rs` | Formal trait contract for creating, listing, and restoring backups |
| `src/domain/interfaces/IStateReconciler.rs` | Formal trait contract for quarantine isolation and state reconciliation |
| `src/domain/interfaces/joyride_cache.rs` | Formal trait contract for `IJoyRideCache` bounded execution caching |
| `src/domain/interfaces/job_queue.rs` | Formal trait contract for `IJobQueue` background job processing |

---

## 2. Core Orchestration Layer (`src/core/`) — Zone: `CORE`

Application use-case orchestrators, supervisor state machine, and self-healing coordinator.

| Path | Primary Exports / Responsibilities |
| :--- | :--- |
| `src/core/mod.rs` | Core module aggregation |
| `src/core/engine.rs` | `AutonomousEngine`, supervisor tick loop, background task orchestration, shutdown signal handling |
| `src/core/content_service.rs` | `ContentService`: Content creation, updating, retrieval, listing, slug resolution, revision history |
| `src/core/self_healing.rs` | `SelfHealingCoordinator`: Proof-Before-Mutation audit, bitrot rollback, quarantine routing |
| `src/core/preservation.rs` | `PreservationEngine`: Markdown export/import with frontmatter, atomic backup snapshotting |
| `src/core/joyride.rs` | `JoyRideCache`: Bounded in-memory execution cache with hierarchical priority eviction and secret filtering |
| `src/core/queue.rs` | `BroccoliQueueEngine`: Embedded background job processor with fencing tokens, backoff retries, and lease recovery |

---

## 3. Infrastructure Adapters (`src/infrastructure/`) — Zone: `INFRASTRUCTURE`

Concrete I/O implementations satisfying `src/domain/interfaces/I*.rs`.

| Path | Primary Exports / Responsibilities |
| :--- | :--- |
| `src/infrastructure/mod.rs` | Infrastructure module aggregation |
| `src/infrastructure/file_store.rs` | `FileContentStore`: Crash-resilient append-only WAL (`content.wal`) + JSON snapshot store |
| `src/infrastructure/cas_store.rs` | `CasStore`: Sharded SHA-256 CAS blob storage with integrity verification |
| `src/infrastructure/sys_inspector.rs` | `SysInspector`: Host disk space probe, directory writeability check, environment validator |
| `src/infrastructure/backup_manager.rs` | `BackupManager`: Atomic snapshot archiver with SHA-256 Merkle root verification |
| `src/infrastructure/state_reconciler.rs` | `StateReconciler`: Quarantine ledger persistence, corrupted payload isolation, audit log writer |

---

## 4. Plumbing Primitives (`src/plumbing/`) — Zone: `PLUMBING`

Stateless, context-free leaf primitives. Zero upward dependencies.

| Path | Primary Exports / Responsibilities |
| :--- | :--- |
| `src/plumbing/mod.rs` | Plumbing module aggregation |
| `src/plumbing/hash.rs` | `sha256_digest`, `compute_merkle_root`, `verify_hash`: Cryptographic hashing primitives |
| `src/plumbing/slug.rs` | `slugify`, `is_valid_slug`: URL slug generation and regex sanitization |
| `src/plumbing/markdown.rs` | `markdown_to_html`, `extract_frontmatter`, `estimate_reading_time`, safe multibyte excerpts |
| `src/plumbing/time.rs` | `now_iso8601`, `parse_iso8601`, `format_relative_time`: UTC timestamp utilities |
| `src/plumbing/id.rs` | `generate_id`, `generate_token`: High-entropy unique identifier generators |

---

## 5. UI & Presentation Layer (`src/ui/`, `src/main.rs`) — Zone: `UI`

Presentation, CLI interface, Model Context Protocol server, and Axum HTTP engine.

| Path | Primary Exports / Responsibilities |
| :--- | :--- |
| `src/main.rs` | Application entrypoint & composition root wiring infrastructure into autonomous engine |
| `src/lib.rs` | Library crate root exposing domain, core, infrastructure, plumbing, and ui modules |
| `src/ui/mod.rs` | UI module aggregation |
| `src/ui/cli.rs` | `run_cli`: 18 CLI subcommands with full `--json` support |
| `src/ui/http.rs` | `run_http_server`: Axum router with 25 routes (HTML, REST, Feeds, Sitemaps, Health, Cache, Queue) |
| `src/ui/mcp.rs` | `run_mcp_server`: Model Context Protocol (MCP 2024-11-05) stdio JSON-RPC server with 14 tools |
| `src/ui/formatter.rs` | Terminal output formatting, colorized tables, byte size formatting, UTF-8 truncation |
| `src/ui/views.rs` | Clean HTML views for home, post detail, search, and RSS/Atom feed rendering |

---

## 6. Tests & Scripts

| Path | Zone | Purpose |
| :--- | :---: | :--- |
| `tests/autonomous_endurance.rs` | Test | 9 integration tests: multi-threaded stress, path traversal, WAL corruption recovery, endurance |
| `tests/http_integration.rs` | Test | 5 integration tests: Axum routes, feeds, REST CRUD, health probes, cache and queue APIs |
| `tests/mcp_test.rs` | Test | 1 integration test: MCP stdio handshake, tool invocation, and resource queries |
| `tests/joyride_and_broccoliqueue.rs` | Test | 6 integration tests: secret filtering, memory pressure, generational invalidation, fencing tokens, lease recovery, idempotency & priority |
| `scripts/verify.sh` | `UI` | Comprehensive verification script (`cargo fmt`, `clippy`, `test`, `joy-check`, `docs-check`) |
| `scripts/docs-check.mjs` | `UI` | Zero-dependency documentation guardrails verifier |
