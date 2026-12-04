<!-- [LAYER: UI] -->
# HEAV3NS-PRESS: Technical Whitepaper

<p align="center">
  <a href="README.md">Papers Hub</a> ·
  <a href="companion-brief.md">Companion Brief</a> ·
  <a href="philosophy.md">Philosophy</a> ·
  <a href="../architecture/current.md">Architecture</a>
</p>

A formal technical specification of the Content-Addressable Storage engine, self-healing state reconciliation state machine, and autonomous supervisor loop of **HEAV3NS-PRESS**.

---

## 1. Introduction

HEAV3NS-PRESS is a single-binary, Rust-native publishing system designed for long-term unattended operation. This paper describes the algorithms, data structures, and state transitions that guarantee crash resilience, bitrot recovery, and zero data loss.

---

## 2. Storage Subsystem & Cryptographic Foundations

```mermaid
flowchart TD
  ITEM["ContentItem (Title, Slug, Status, Revision N)"]
  WAL["Write-Ahead Log (content.wal)"]
  SNAP["Storage Snapshot (items.json)"]
  CAS["Sharded CAS (.heav3ns/cas/ab/cdef...)"]
  MERKLE["Merkle Tree Root"]

  ITEM -->|In-Flight Mutation| WAL
  WAL -->|Periodic Compaction| SNAP
  ITEM -->|Body & Binary Assets| CAS
  SNAP -->|Sealed Backup| MERKLE
```

### 2.1 Content-Addressable Storage (CAS)
Every content body $B$ is identified by its cryptographic SHA-256 hash:

$$H(B) = \text{SHA256}(B)$$

Blobs are partitioned into 256 two-character hexadecimal directory shards:

$$\text{Path}(B) = \text{root} \,/\, \text{cas} \,/\, H(B)[0..2] \,/\, H(B)[2..64]$$

This partitioning ensures directories contain bounded file counts, preventing inode search degradation across large content volumes.

### 2.2 Merkle Tree Verification
When creating a backup snapshot $S$, the system constructs a balanced binary Merkle tree over the ordered leaf hashes of all active items and revisions:

$$M = \text{MerkleRoot}(H(I_1), H(I_2), \dots, H(I_N))$$

Restoration verifies $M$ against physical disk reality in $O(N \log N)$ time before applying state transitions.

---

## 3. Self-Healing State Reconciliation Engine

The self-healing coordinator operates under the **Proof-Before-Mutation** algorithm:

```mermaid
stateDiagram-v2
  [*] --> AuditState
  AuditState --> Healthy: SHA256(Disk) == Hash(Manifest)
  AuditState --> DetectedBitrot: SHA256(Disk) != Hash(Manifest)
  
  DetectedBitrot --> EvaluateHistory: Scan Revision Log
  EvaluateHistory --> Restored: Valid Prior Revision Found
  EvaluateHistory --> Quarantined: No Intact Revision Found

  Restored --> PostVerification
  Quarantined --> PostVerification
  PostVerification --> [*]
```

### 3.1 Bitrot Rollback
If an item $I$ with active revision $R_k$ suffers disk decay such that $\text{SHA256}(\text{DiskBlob}) \ne R_k.\text{hash}$:
1. The engine queries the revision history in reverse: $R_{k-1}, R_{k-2}, \dots, R_1$.
2. For each historical revision, the engine asserts $\text{ICasStorage::verify\_blob\_integrity}(R_j.\text{hash})$.
3. Upon discovering the first valid revision $R_j$, the engine creates an event-sourced revision $R_{k+1}$ restoring $R_j$'s content, preserving historical audit provenance.

### 3.2 Zero-Data-Loss Quarantine
If all revisions $R_j$ are corrupted:
1. The item is withdrawn from active publication.
2. The corrupt bytes are moved to `.heav3ns/quarantine/payloads/<uuid>.bin`.
3. An entry is appended to `QuarantineLedger` logging the slug, timestamp, error reason, and payload hash.
4. **Zero bytes are deleted**.

---

## 4. The Autonomous Supervisor Daemon

The `AutonomousEngine` runs an infinite supervisory event loop over interval $T_{tick} = 60\text{s}$:

1. **Host Inspection**: Query disk availability ($D_{free}$). If $D_{free} < 100\text{MB}$, transition health state to `Critical`.
2. **Scheduled Publishing**: Query items where $I.\text{status} = \text{Scheduled}$ and $I.\text{publish\_at} \le T_{now}$. Transition to `Published`.
3. **Integrity Audit**: Execute self-healing audit pass.
4. **WAL Compaction**: If WAL size exceeds threshold $S_{wal} > 10\text{MB}$, write atomic snapshot to `items.json.tmp`, rename to `items.json`, and truncate `content.wal`.
5. **Telemetry Refresh**: Update Prometheus counters and gauges.

