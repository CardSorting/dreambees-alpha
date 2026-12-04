<!-- [LAYER: CORE] -->
# 02 — Tactical Refactoring SOPs & Topological Sequencing

When static analysis or code review identifies structural violations, apply the **Canonical Tactical Standard Operating Procedures (SOPs)** in **Topological Producer-Before-Consumer Order**.

---

## 1. The Tactical Refactoring SOPs

### SOP 1: `ALIGN_TAGS` (`SPI-208`)
- **Trigger**: Missing or misaligned top-of-file `[LAYER: <ZONE>]` header tag.
- **Procedure**: Update header tag to match directory geography (`// [LAYER: <ZONE>]`).

### SOP 2: `MOVE` (`SPI-208`, `SPI-111`)
- **Trigger**: File resides in wrong physical directory.
- **Procedure**: Relocate to canonical zone directory, update tag, rewire imports.

### SOP 3: `DECOUPLE` / `INVERT_DEPENDENCY` (`SPI-201`, `SPI-206`)
- **Trigger**: Cross-zone coupling or cyclic dependency.
- **Procedure**: Extract trait into `src/domain/interfaces/I*.rs`, implement on adapter, inject into consumer.

### SOP 4: `EXTRACT` (`SPI-109`, `SPI-111`)
- **Trigger**: Context-free helpers embedded in higher layers or pure logic in adapters.
- **Procedure**: Extract stateless helpers into `src/plumbing/` or pure domain rules into `src/domain/`.

### SOP 5: `DECOMPOSE` (`SPI-203`)
- **Trigger**: Monolithic module (`> 800` lines) or dense domain entities.
- **Procedure**: Identify cohesive clusters, extract helper islands, split into submodules.

### SOP 6: `HEAL_STATELESSNESS` (`SPI-205`)
- **Trigger**: Mutable module-level state in `PLUMBING`.
- **Procedure**: Convert to pure functions and constants.

### SOP 7: `PRUNE` (`SPI-103`, `SPI-112`, `SPI-204`)
- **Trigger**: Dead imports, unused exports, orphaned internal modules.
- **Procedure**: Wire into caller or delete cleanly.

---

## 2. Topological Producer-Before-Consumer Batch Order

```
Step 1: PLUMBING       (Leaf utilities — zero project dependencies)
           ↓
Step 2: DOMAIN         (Interfaces I* first, then pure Domain entities/policies)
           ↓
Step 3: INFRASTRUCTURE (Adapters implementing the new Domain interfaces)
           ↓
Step 4: CORE           (Controllers/orchestrators wiring Domain & Infrastructure interfaces)
           ↓
Step 5: UI / CLI       (Views, gateways, endpoints, and test suites)
```

