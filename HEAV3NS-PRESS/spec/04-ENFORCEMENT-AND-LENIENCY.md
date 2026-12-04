<!-- [LAYER: DOMAIN] -->
# 04 — Enforcement Themes & Leniency Policies

## 1. Enforcement Themes

HEAV3NS-PRESS is audited under the `strict` Joyzoning theme:

| Violation Category | Strict Theme Behavior |
| :--- | :--- |
| **Domain I/O Leak (`SPI-206`)** | **Blocking Error** (Build fails, exit 1) |
| **Circular Dependency (`SPI-201`)** | **Blocking Error** (Build fails, exit 1) |
| **Missing/Misaligned Header (`SPI-208`)**| **Blocking Error** (Build fails, exit 1) |
| **Import Depth > 3 (`SPI-209`)** | **Blocking Error** (Build fails, exit 1) |
| **Tarjan Articulation Bridge (`SPI-207`)**| **Advisory Warning** (Non-blocking) |
| **Symbol Resonance (`SPI-106`)** | **Advisory Warning** (Non-blocking) |

---

## 2. The Strike-1 vs. Advisory Philosophy

Only structural and topological corruptions (circular imports, layer leaks, domain I/O) are blocking errors. Informational advisories (articulation bridges, symbol resonance) emit warnings without halting CI, preventing autonomous agents and developers from entering infinite repair loops.

