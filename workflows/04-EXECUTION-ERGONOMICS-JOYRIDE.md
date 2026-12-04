<!-- [LAYER: CORE] -->
# 04 — Execution Ergonomics: JoyRide Bounded Caching Principles

JoyRide provides a discipline for **bounded, invalidation-aware execution caching** during agentic software development and runtime inference workflows.

Just as Joyzoning prevents *structural entropy* in the codebase, JoyRide prevents *execution entropy* (redundant operations, repeated token deserialization, and stale context hallucinations).

---

## 1. Execution Cache vs. Durable Memory

1. **Execution Cache (JoyRide — Ephemeral & Acceleration-Only)**:
   - Exists to avoid redundant work within a bounded task window.
   - Self-invalidating, never authoritative over physical state.
   - Enforces hard caps on entry count, byte size, and memory pressure.
2. **Durable Memory (Ledger & R2 Storage — Authoritative)**:
   - System of record: D1 ledger, R2 immutable event segments, SHA-256 result manifests.

---

## 2. Invalidation & Admission Invariants

1. **Never Cache Side-Effecting Mutations**: Write operations, ledger commits, and non-deterministic commands are never served from cache.
2. **Deterministic Fingerprints**: Cache keys use SHA-256 digests (`create_run_hot_cache_key`).
3. **Bounded Memory Pressure**: Head/tail output windowing preserves token budgets without unbounded allocation (`JoyRideBudgetConfig`).

