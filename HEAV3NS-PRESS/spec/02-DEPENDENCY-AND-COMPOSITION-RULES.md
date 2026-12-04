<!-- [LAYER: DOMAIN] -->
# 02 — Dependency & Composition Rules

## 1. Sovereign Dependency Matrix

Permitted cross-zone imports:

| Calling Layer \ Target Layer | `DOMAIN` | `CORE` | `INFRASTRUCTURE` | `PLUMBING` | `UI` |
| :--- | :---: | :---: | :---: | :---: | :---: |
| **`DOMAIN`** | :white_check_mark: | :x: | :x: | :white_check_mark: | :x: |
| **`CORE`** | :white_check_mark: | :white_check_mark: | :x: (Trait Only) | :white_check_mark: | :x: |
| **`INFRASTRUCTURE`** | :white_check_mark: (Implements) | :x: | :white_check_mark: | :white_check_mark: | :x: |
| **`PLUMBING`** | :x: | :x: | :x: | :white_check_mark: | :x: |
| **`UI`** | :white_check_mark: | :white_check_mark: | :x: | :white_check_mark: | :white_check_mark: |

---

## 2. Contractual Sovereignty (`I<Name>`)

`CORE` orchestrators must never import concrete infrastructure adapters. All communication crosses boundaries through formal trait contracts in `src/domain/interfaces/`:
- `IContentStore`: Content persistence and revisions.
- `ICasStorage`: Content-addressable storage operations.
- `IEnvironmentValidator`: Host disk space and writeability checks.
- `IBackupEngine`: Merkle-verified snapshots.
- `IStateReconciler`: Quarantine isolation and audit logging.

---

## 3. Composition Root Wiring

The application entrypoint (`src/main.rs`) is the single permitted composition root where concrete infrastructure adapters are instantiated and injected into core orchestrators.

