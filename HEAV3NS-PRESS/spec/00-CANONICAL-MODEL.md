<!-- [LAYER: DOMAIN] -->
# 00 — The Canonical Model of HEAV3NS-PRESS

## 1. Purpose & Core Philosophy

**HEAV3NS-PRESS** applies the **Joyzoning** architectural methodology to autonomous publishing infrastructure.

In traditional software systems, boundaries erode as features are added: database drivers leak into presentation layers, business logic acquires direct disk and network dependencies, and testing becomes impossible without elaborate mock suites.

HEAV3NS-PRESS eliminates this erosion through **three structural invariants**:
1. **Archetypal Primacy**: Every source file explicitly declares its architectural zone (`[LAYER: <ZONE>]`) at line 1.
2. **Geographic Alignment (PGA)**: Every file resides in a physical directory matching its declared layer.
3. **Sovereign Dependency Flow**: Dependencies flow strictly downward toward interfaces and leaf primitives.

---

## 2. The Five Canonical Zones

### 2.1 `DOMAIN` (`src/domain/`)
The pure mathematical foundation of publishing: content models (`ContentItem`, `ContentRevision`), lifecycle state machines (`ContentStatus`), publishing policies (`PublishingPolicy`), health models (`SystemDiagnostics`), and formal trait contracts (`src/domain/interfaces/I*.rs`).
- **Header**: `// [LAYER: DOMAIN]`
- **Hard Invariant**: **0% I/O**. Forbidden from importing `std::fs`, `std::net`, `axum`, or concrete infrastructure.

### 2.2 `CORE` (`src/core/`)
Application use cases and autonomous coordination:
- `AutonomousEngine`: The continuous background supervisor loop.
- `ContentService`: Content creation, updates, and revision management.
- `SelfHealingCoordinator`: Proof-Before-Mutation audit and recovery.
- `PreservationEngine`: Markdown export/import and backup creation.
- **Header**: `// [LAYER: CORE]`
- **Hard Invariant**: Coordinates domain logic and infrastructure ports via trait contracts. Never imports `UI`.

### 2.3 `INFRASTRUCTURE` (`src/infrastructure/`)
Concrete I/O adapters implementing `src/domain/interfaces/I*.rs`:
- `FileContentStore`: Append-only WAL (`content.wal`) + JSON snapshots.
- `CasStore`: Sharded SHA-256 Content-Addressable Storage.
- `SysInspector`: Host disk space and directory writeability probe.
- `BackupManager`: Atomic snapshots sealed with Merkle roots.
- `StateReconciler`: Quarantine ledger and forensic payload isolation.
- **Header**: `// [LAYER: INFRASTRUCTURE]`
- **Hard Invariant**: Implements domain interfaces. Never imports `UI`.

### 2.4 `PLUMBING` (`src/plumbing/`)
Stateless leaf primitives: SHA-256 hash/Merkle trees, slugification, time handling, ID generation, and Markdown parser.
- **Header**: `// [LAYER: PLUMBING]`
- **Hard Invariant**: Completely stateless leaf modules. Zero upward dependencies.

### 2.5 `UI` (`src/ui/` and `src/main.rs`)
CLI entrypoints, Axum HTTP routes, Model Context Protocol (MCP) server, terminal presenters, and HTML views.
- **Header**: `// [LAYER: UI]`
- **Hard Invariant**: Renders state and captures intent, routing actions through `CORE`.

