<!-- [LAYER: CORE] -->
# Workflow 01 — Triad Audit & Planning

## 1. Overview

Before performing significant architectural modifications or adding new capabilities to **HEAV3NS-PRESS**, autonomous agents and human developers should review designs across three perspectives:
1. **The Architect**: Evaluates zone placement, 0% I/O in domain, and trait interfaces.
2. **The Critic**: Identifies potential edge cases, path traversal risks, and resource exhaustion.
3. **The SRE**: Assesses crash resilience, WAL recovery, disk exhaustion, and self-healing safety.

---

## 2. Planning Checklist

- [ ] Does every new module belong to a single canonical zone?
- [ ] Are trait interfaces declared in `src/domain/interfaces/` before implementing infrastructure?
- [ ] Is `src/domain/` completely free of filesystem and network crates?
- [ ] Will this change cause circular dependencies (`SPI-201`)?
- [ ] Does `./scripts/verify.sh` pass cleanly after the modification?

