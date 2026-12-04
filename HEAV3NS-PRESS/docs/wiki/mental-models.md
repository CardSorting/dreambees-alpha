<!-- [LAYER: UI] -->
# Mental Models & Visual Analogies

<p align="center">
  <a href="README.md">Wiki Hub</a> ·
  <a href="../CONSTITUTION.md">Constitution</a> ·
  <a href="../papers/philosophy.md">Philosophy</a> ·
  <a href="../adr/0001-autonomous-distillation-and-deploy-and-abandon.md">ADR-0001</a>
</p>

To understand **HEAV3NS-PRESS** deeply, internalize these five core mental models.

---

## 1. The Deploy-and-Abandon Citadel

Traditional web software is a pet: it requires constant feeding (updates, security patches, plugin renewals, database vacuuming). If left alone for six months, it breaks.

**HEAV3NS-PRESS is a citadel**:
- Built to be deployed on an inexpensive VPS or container and abandoned.
- It anticipates power failures, sudden SIGKILL restarts, and disk bitrot.
- It independently inspects its disk space, prunes old journals, verifies backups, and schedules content.
- If an unrecoverable disk error occurs, it isolates the failure and keeps serving untouched content.

---

## 2. The 0% I/O Sanctuary (`src/domain/`)

The `DOMAIN` layer is a pure mathematical sanctuary.
- Inside the sanctuary, there is no disk, no network, no HTTP, and no time-of-day clock.
- Logic is pure functional transformation: `(State, Event) -> (NewState, Result)`.
- Because there is zero I/O, domain logic can never suffer flaky socket timeouts, filesystem permission crashes, or race conditions.
- Every rule can be tested in sub-millisecond unit tests without spinning up a mock server.

---

## 3. The Merkle Reality Shield

How do you know what is stored on disk has not been altered by cosmic rays, drive degradation, or unauthorized edits?

- Every article revision has a SHA-256 hash.
- Every backup has a Merkle tree root hash computed from its components.
- During every self-healing cycle, the engine compares reality on disk against the cryptographic expectations in the revision log.
- Discrepancies are flagged immediately before corrupted data can spread.

---

## 4. The Quarantine Isolation Ward

When data corrupts, bad systems do one of two things:
1. They crash in an infinite bootloop.
2. They delete the corrupted files ("self-healing by amnesia").

HEAV3NS-PRESS uses an **Isolation Ward**:
- Corrupted payloads are copied to `.heav3ns/quarantine/payloads/`.
- A metadata entry is logged in `QuarantineLedger`.
- The damaged item is marked degraded or rolled back, but **the raw bytes are never deleted**.
- Human operators or agents can inspect the quarantined payload later and recover lost text.

---

## 5. The Autonomous Wavefront

Execution moves forward in disciplined waves:

```
[Inspect Environment] -> [Publish Scheduled] -> [Audit Integrity] -> [Reconcile / Heal] -> [Compact WAL]
```

Each step produces causal evidence. If a step fails, the failure is recorded in diagnostics and subsequent steps execute safe defaults. The system never leaves half-mutated state on disk.

