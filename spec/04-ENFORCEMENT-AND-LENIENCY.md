<!-- [LAYER: DOMAIN] -->
# 04 — Progressive Enforcement, Themes, and Leniency Protocols

A critical failure mode of rigid static analysis tools in agentic software development is **the enforcement deadlock**: an agent tries to refactor a multi-file violation, gets blocked on step 1 because intermediate files are temporarily orphaned or unaligned, and enters an infinite repair spiral.

Joyzoning prevents this through **Progressive Enforcement**, **Physical Build Primacy**, and **Structured Leniency Protocols**.

---

## 1. Enforcement Themes (`strict`, `relaxed`, `safety`)

Projects configure their enforcement posture in `stability.config.json` (or via CLI flags `--theme strict|relaxed|safety`):

| Rule / Check | `strict` (Default for CI & Domain) | `relaxed` (Active Refactoring / Brownfield) | `safety` (Emergency Hotfix) |
| :--- | :--- | :--- | :--- |
| **Missing `[LAYER: ...]` Header (`SPI-208`)** | ❌ Block (Exit 1) | ⚠️ Warning (Auto-healable) | ⚠️ Warning |
| **Geographic Misalignment (`SPI-208`)** | ❌ Block (Exit 1) | ⚠️ Warning | ⚠️ Warning |
| **Cross-Layer Leak (`SPI-206`)** | ❌ Block (Exit 1) | ❌ Block on `DOMAIN`, ⚠️ Warn others | ⚠️ Warning |
| **Runtime Circular Dependency (`SPI-201`)** | ❌ Block (Exit 1) | ❌ Block (Exit 1) | ⚠️ Warning |
| **Domain I/O Impurity (`SPI-206`)** | ❌ Block (Exit 1) | ❌ Block (Exit 1) | ❌ Block (Exit 1) |
| **Import Depth `> 3` (`SPI-209`)** | ❌ Block (Exit 1) | ⚠️ Warning | ⚠️ Warning |
| **Security Anti-Patterns (`SPI-401..403`)** | ❌ Block (Exit 1) | ❌ Block (Exit 1) | ❌ Block (Exit 1) |
| **Orphan / Fat Module (`SPI-203`, `SPI-204`)** | ⚠️ Warning (Advisory) | ⚠️ Warning (Advisory) | 🔇 Silent |
| **Series 100 TIA (`SPI-101..112`)** | ℹ️ Advisory | ℹ️ Advisory | 🔇 Silent |

---

## 2. Anti-Deadlock & Progressive Strike Protocol

1. **Strike 1 (Hard Architectural Pause)**: Exact violation line and remediation SOP are surfaced.
2. **Wave-Front Leniency**: Intermediate states during multi-file refactoring never deadlock on temporary orphan modules (`SPI-204`).
3. **Terminal Leaf Agility**: Leaf nodes ($C_a = 0$) bypass heavy ripple locks.

---

## 3. Physical Build Truth Over Heuristic Ghosts

- **The Golden Rule of Verification**: **Compiler and test suite truth supersedes heuristic advisories.**
- If `cargo test` passes cleanly with `0` errors, heuristic symbol warnings are non-blocking informational advisories.

---

## 4. Auditable Escape Hatches (`@joyzoning-bypass`)

1. **Composition Root Exemption**: Entrypoint bootstrapper files (`src/lib.rs`, `src/main.rs`, `tests/acceptance.rs`) act as Composition Roots.
2. **Inline Bypass Directives**: `@joyzoning-bypass <reason>` or `@sovereign-ignore <CODE>` record reviewable exemptions in the forensic report.

