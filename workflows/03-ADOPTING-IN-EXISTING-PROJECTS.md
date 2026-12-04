<!-- [LAYER: CORE] -->
# 03 — Adopting Joyzoning in Existing Projects

You do not need to rewrite an existing codebase from scratch to adopt Joyzoning. This playbook provides an incremental adoption path for any repository.

---

## Phase 1: Baseline Forensic Scan (Read-Only)

Run the reference validator to establish a baseline Structural Entropy Score and Stability Index:

```bash
node /path/to/HEAV3NS-JOY/bin/joy-check.mjs . --theme relaxed
```

---

## Phase 2: Map Existing Directories (`spider.spec.json` / `stability.config.json`)

Map repository paths to the 5 canonical Joyzoning zones (`domain`, `core`, `infrastructure`, `plumbing`, `ui`).

---

## Phase 3: Automated Header Tag Stamping (`--heal`)

Stamp `[LAYER: <ZONE>]` header tags across all files:

```bash
node /path/to/HEAV3NS-JOY/bin/joy-check.mjs . --heal
```

---

## Phase 4: Surgical Decoupling

1. **Purify Domain**: Extract I/O out of Domain into Infrastructure; define `I*` contracts in `src/domain/interfaces/`.
2. **Break Runtime Cycles**: Extract shared contracts to Domain or stateless utilities to Plumbing.
3. **Sever Direct UI -> Infrastructure Shortcuts**: Route through Core.

---

## Phase 5: Lock In Conformance (`strict` Mode)

1. Keep `AGENTS.md` and `SOUL.md` at repo root.
2. Enforce `node /path/to/HEAV3NS-JOY/bin/joy-check.mjs .` in CI in `strict` mode.

