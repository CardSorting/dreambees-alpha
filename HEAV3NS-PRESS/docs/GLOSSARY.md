<!-- [LAYER: UI] -->
# HEAV3NS-PRESS Glossary

<p align="center">
  <a href="README.md">Docs Hub</a> ·
  <a href="CONSTITUTION.md">Constitution</a> ·
  <a href="PROJECT_MAP.md">Project Map</a> ·
  <a href="api/errors.md">Error Catalog</a>
</p>

Definitions of architectural terms, core concepts, error codes, and domain structures used throughout **HEAV3NS-PRESS**.

---

## Architectural & Spatial Terms

### Joyzoning
The structural methodology that divides a software repository into exactly five spatial zones (`DOMAIN`, `CORE`, `INFRASTRUCTURE`, `PLUMBING`, `UI`) with unidirectional dependency constraints.

### Principle of Geographic Alignment (PGA)
The hard invariant that a source file's physical directory path on disk must match its declared architectural layer tag (e.g. `src/domain/policy.rs` must have `// [LAYER: DOMAIN]`).

### Zero-I/O Invariant
The strict architectural mandate that `src/domain/` must contain 0% I/O code—no network sockets, no file system calls, no database drivers, and no external runtime frameworks.

### Tarjan Articulation Bridge
A graph node whose removal increases the number of connected components in the dependency graph. In HEAV3NS-PRESS, facade interfaces like `src/domain/interfaces/mod.rs` serve as deliberate articulation bridges.

---

## Substrate & Storage Terms

### Content-Addressable Storage (CAS)
A storage mechanism where data is addressed exclusively by its cryptographic hash (SHA-256 in HEAV3NS-PRESS). Files are sharded into two-character hex directories (`.heav3ns/cas/ab/cdef...`) to prevent filesystem performance degradation.

### Write-Ahead Log (WAL)
An append-only log file (`content.wal`) that records every mutation before it is applied to memory or atomic snapshot files. Torn or incomplete writes caused by system crashes are safely identified and truncated during restart.

### Merkle Root
A single root cryptographic hash summarizing a binary tree of hashes representing every content item and revision in a backup manifest. Used to guarantee mathematical proof of backup integrity.

### Bitrot
Silent physical degradation or unauthorized external modification of data at rest. Detected automatically in HEAV3NS-PRESS by comparing computed SHA-256 hashes against stored content manifests.

### Quarantine Ledger
An isolated ledger and directory (`.heav3ns/quarantine/`) where irrecoverably damaged or tampered records are quarantined with raw forensic evidence preserved intact, preventing silent data destruction.

---

## Domain Concepts

### ContentItem
The primary domain entity representing a publishing article, page, or document, containing metadata, title, slug, content body, tag list, current revision number, and cryptographic hash.

### ContentRevision
An immutable, event-sourced record of a specific version of a `ContentItem`, storing the author, timestamp, change summary, body content, and revision hash.

### Deploy-and-Abandon
The operating philosophy whereby software is engineered to assume complete, permanent responsibility for its own bootstrap, health monitoring, self-healing, garbage collection, and backup maintenance without requiring ongoing human administration.

### Self-Healing Coordinator
The core orchestrator that executes the Proof-Before-Mutation loop: auditing content integrity, diagnosing discrepancies, rolling back to intact revisions, or routing irrecoverable failures to quarantine.

### Autonomous Engine Tick
A single atomic supervisory iteration executed periodically by the autonomous daemon (or on-demand via `heav3ns-press tick`). Executes environment checks, scheduled publishing, self-healing audits, journal compaction, and diagnostic emission.

