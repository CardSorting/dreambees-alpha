<!-- [LAYER: DOMAIN] -->
# 02 — Dependency, Composition, and Decomposition Rules

## 1. The Sovereign Dependency Matrix

Dependencies in a Joyzoned architecture flow inward toward stable abstractions (`DOMAIN` interfaces and `PLUMBING` primitives). Upward or outward back-edges create structural entropy and are forbidden.

### 1.1 Zone-to-Zone Import Matrix

| Source Zone (Importer) ↓ \ Target Zone (Imported) → | `PLUMBING` | `DOMAIN` (Interfaces / Types) | `DOMAIN` (Concrete Entities) | `CORE` | `INFRASTRUCTURE` | `UI` |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: |
| **`PLUMBING`** | ✅ Allowed | ❌ Forbidden | ❌ Forbidden | ❌ Forbidden | ❌ Forbidden | ❌ Forbidden |
| **`DOMAIN`** | ✅ Allowed | ✅ Allowed | ✅ Allowed | ❌ Forbidden* | ❌ Forbidden | ❌ Forbidden |
| **`CORE`** | ✅ Allowed | ✅ Allowed | ✅ Allowed | ✅ Allowed | ⚠️ Interfaces Only* | ❌ Forbidden |
| **`INFRASTRUCTURE`** | ✅ Allowed | ✅ Allowed | ❌ Forbidden (`SPI-206`) | ❌ Forbidden* | ✅ Allowed | ❌ Forbidden |
| **`UI`** | ✅ Allowed | ✅ Allowed | ✅ Allowed | ✅ Allowed | ❌ Forbidden | ✅ Allowed |

---

## 2. Import Depth & Directory Depth Discipline

- **Maximum Relative Parent Traversal (`<= 3`)**: No import statement may contain more than **3** parent directory traversals (`../`).
- **Maximum Directory Nesting Depth (`<= 4`)**: Directory nesting should not exceed 4 levels relative to the root.

---

## 3. Contractual Sovereignty (`I<ClassName>`)

To prevent rigid coupling between `CORE` orchestrators and `INFRASTRUCTURE` implementations:
1. Formal contracts live in `src/domain/interfaces/` (`ID1Ledger`, `IR2ObjectStore`, `ICredentialVault`, `IProviderAdapterRegistry`).
2. Concrete adapters implement these traits.
3. Consumers accept traits via injection or generic bounds.

---

## 4. Barrel Sovereignty & Encapsulation

When a directory contains a barrel file (`mod.rs`, `index.ts`), external modules import through the barrel, preserving internal encapsulation.

---

## 5. Acyclic Graph Invariant (`SPI-201`)

- **Hard Invariant**: The module dependency graph must be a **Directed Acyclic Graph (DAG)**. Runtime cyclic dependencies are strictly prohibited.

---

## 6. Module Size & Decomposition Thresholds

| Tier | Line Count | Designation | Enforcement Action |
| :--- | :--- | :--- | :--- |
| **Tier 1** | `1 – 800` lines (`<= 1000` max) | **Small & Sharp** | Optimal zone. |
| **Tier 2** | `1001 – 1500` lines | **Warning Zone** | Emits `SPI-203` structural load warning. |
| **Tier 3** | `> 1500` lines (`> 2500` hard cap) | **Monolith** | Triggers `DECOMPOSE` SOP or explicit audit bypass. |

