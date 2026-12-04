<!-- [LAYER: UI] -->
# System Architecture (Current State)

<p align="center">
  <a href="../README.md">Docs Hub</a> ·
  <a href="../PROJECT_MAP.md">Project Map</a> ·
  <a href="../CONSTITUTION.md">Constitution</a> ·
  <a href="../papers/whitepaper.md">Whitepaper</a>
</p>

This document details the concrete runtime architecture, data flows, persistence engines, and supervisory state machine of **HEAV3NS-PRESS**.

---

## 1. Five-Zone Architecture & Data Flow

```mermaid
flowchart TD
  subgraph UI ["UI Layer (src/ui/ & src/main.rs)"]
    CLI["CLI Dispatcher (src/ui/cli.rs)"]
    HTTP["Axum Router (src/ui/http.rs)"]
    MCP["Stdio MCP Server (src/ui/mcp.rs)"]
    PRES["Presenters & HTML Views"]
  end

  subgraph CORE ["Core Layer (src/core/)"]
    ENG["AutonomousEngine (Supervisor Daemon)"]
    CS["ContentService (CRUD & Revisions)"]
    HEAL["SelfHealingCoordinator (Reconciliation)"]
    PRES_ENG["PreservationEngine (Backups & Portability)"]
  end

  subgraph DOMAIN ["Domain Layer (src/domain/ — 0% I/O)"]
    MODELS["ContentItem & ContentRevision"]
    POL["PublishingPolicy & ResourceLimits"]
    HLTH["SystemDiagnostics & HealthState"]
    QUAR["QuarantineRecord & Ledger"]
    IFACES["Trait Contracts (IContentStore, ICasStorage, ...)"]
  end

  subgraph INFRA ["Infrastructure Layer (src/infrastructure/)"]
    FILE["FileContentStore (WAL + items.json)"]
    CAS["CasStore (Sharded SHA-256 Blobs)"]
    INSP["SysInspector (Host Storage & Resources)"]
    BKUP["BackupManager (Merkle Snapshots)"]
    RECON["StateReconciler (Quarantine Ledger)"]
  end

  subgraph PLUMB ["Plumbing Layer (src/plumbing/)"]
    HASH["SHA-256 & Merkle Tree"]
    SLUG["Slugify & Regex Validator"]
    TIME["ISO-8601 UTC Handling"]
    MD["Markdown to HTML Parser"]
    ID["UUID / Token Generator"]
  end

  CLI --> CS
  CLI --> ENG
  HTTP --> CS
  HTTP --> ENG
  MCP --> CS
  MCP --> ENG

  ENG --> HEAL
  ENG --> INSP
  CS --> IFACES
  HEAL --> IFACES
  PRES_ENG --> IFACES

  FILE -.->|implements| IFACES
  CAS -.->|implements| IFACES
  INSP -.->|implements| IFACES
  BKUP -.->|implements| IFACES
  RECON -.->|implements| IFACES

  FILE --> HASH
  CAS --> HASH
  BKUP --> HASH
  CS --> SLUG
  CS --> TIME
  HTTP --> MD
```

---

## 2. Autonomous Supervisory Execution Cycle (`tick`)

The core autonomous engine operates as a single non-blocking tick executed continuously in `heav3ns-press serve` or discretely via `heav3ns-press tick`:

```mermaid
sequenceDiagram
  autonumber
  participant Engine as AutonomousEngine
  participant Inspector as SysInspector
  participant Store as FileContentStore
  participant Healer as SelfHealingCoordinator
  participant CAS as CasStore

  Engine->>Inspector: validate_environment()
  Inspector-->>Engine: EnvironmentReport (disk free, writeable)
  
  Engine->>Store: list_scheduled(now_utc)
  Store-->>Engine: [items ready to publish]
  loop For each scheduled item
    Engine->>Store: publish_item(slug)
  end

  Engine->>Healer: audit_and_reconcile()
  Healer->>Store: get_all_active_items()
  loop For each item
    Healer->>CAS: verify_blob_integrity(hash)
    alt Hash Matches
      Note over Healer: Item Healthy
    else Bitrot / Corruption Detected
      Healer->>Store: rollback_to_latest_intact_revision(slug)
      alt Rollback Succeeded
        Note over Healer: Reverted to revision N-1
      else No Intact Revision
        Healer->>Store: isolate_to_quarantine(slug)
      end
    end
  end

  Engine->>Store: compact_wal_if_needed()
  Engine->>Engine: update_diagnostics_and_metrics()
```

---

## 3. Storage Subsystems

1. **Content Metadata & Snapshot (`storage/items.json`)**: An atomic JSON snapshot containing current active items, metadata, status, and revision numbers.
2. **Write-Ahead Log (`storage/content.wal`)**: Append-only log of every state mutation. On startup, the engine verifies WAL integrity, replaying valid transactions and trimming torn writes.
3. **Sharded CAS (`cas/`)**: Filesystem storage for large payloads, markdown bodies, and binary assets, structured as `.heav3ns/cas/<first-2-hex>/<remaining-hash>`.
4. **Quarantine (`quarantine/`)**: Isolated directory for corrupted records, preserving original disk bytes, timestamps, and error diagnostics for forensic review.

