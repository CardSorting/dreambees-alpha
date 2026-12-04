<!-- [LAYER: UI] -->
# Codebase Standards & Joyzoning Discipline

<p align="center">
  <a href="README.md">Docs Hub</a> ·
  <a href="CONSTITUTION.md">Constitution</a> ·
  <a href="PROJECT_MAP.md">Project Map</a> ·
  <a href="wiki/rust-recipes.md">Rust Recipes</a>
</p>

This guide defines the architectural standards, spatial invariants, and AI-friendly coding rules enforced across **HEAV3NS-PRESS**.

---

## 1. The 5 Canonical Zones

Every module in HEAV3NS-PRESS belongs strictly to one of the five canonical architectural zones:

| Zone | Directory | Permitted Inward Dependencies | Strictly Forbidden Inward Dependencies |
| :--- | :--- | :--- | :--- |
| **`DOMAIN`** | `src/domain/` | Stateless plumbing primitives (`src/plumbing/`) | `CORE`, `INFRASTRUCTURE`, `UI`, `std::fs`, `std::net`, `axum`, external I/O crates |
| **`CORE`** | `src/core/` | `DOMAIN`, domain trait contracts (`src/domain/interfaces/`), `PLUMBING` | `INFRASTRUCTURE` concretions, `UI` |
| **`INFRASTRUCTURE`** | `src/infrastructure/` | `DOMAIN` (implements trait contracts), `PLUMBING` | `UI`, `CORE` |
| **`PLUMBING`** | `src/plumbing/` | Standard library pure functions only | `DOMAIN`, `CORE`, `INFRASTRUCTURE`, `UI` |
| **`UI`** | `src/ui/`, `src/main.rs` | `CORE`, `DOMAIN`, `PLUMBING` | Direct instantiation of `INFRASTRUCTURE` (except inside `src/main.rs` composition root) |

---

## 2. Invariants & Rules of Engagement

1. **Header Tags**: Every Rust file must declare its architectural zone on line 1:
   ```rust
   // [LAYER: DOMAIN]
   ```
   Every markdown and HTML file must declare:
   ```markdown
   <!-- [LAYER: UI] -->
   ```
   Every bash script must declare:
   ```bash
   #!/usr/bin/env bash
   # [LAYER: UI]
   ```
2. **Principle of Geographic Alignment (PGA)**: Physical directory location must match the declared zone tag (`src/domain/**` → `[LAYER: DOMAIN]`).
3. **0% I/O in `DOMAIN`**: Never import `std::fs`, `std::net`, `std::process`, `tokio::fs`, `tokio::net`, `axum`, or concrete network/disk crates in `src/domain/`.
4. **Contractual Sovereignty (`I<Name>`)**: `CORE` orchestrators depend on formal trait contracts in `src/domain/interfaces/` (`IContentStore`, `ICasStorage`, `IEnvironmentValidator`, `IBackupEngine`, `IStateReconciler`), never on concrete infrastructure structs.
5. **Leaf Plumbing Purity**: `src/plumbing/` contains stateless helpers. No mutable global variables, no side effects, zero upward imports.
6. **Maximum Import Traversal Depth**: Relative imports must never traverse more than 3 levels of parent hierarchy (`super::super::super`, enforced by `SPI-209`).

---

## 3. AI-Friendly Coding Standards

To ensure autonomous coding agents (Claude, Cursor, Antigravity, Windsurf) can read, modify, and verify modules without context truncation:

1. **Module Size Tiering**: Keep files under 800 lines wherever possible.
2. **Deterministic Formatting**: Run `cargo fmt --check` before committing.
3. **Zero Clippy Warnings**: Run `cargo clippy --all-targets -- -D warnings`.
4. **Explicit Types & Error Propagation**: Avoid bare `unwrap()` or `expect()` in production paths; use typed `Result<T, SystemError>`.
5. **Topological Articulation Bridges**: Modules identified as Tarjan bridges (`SPI-207`) should be treated as stable interfaces.

---

## 4. Verification

Run the sovereign validator to verify that all 5 zones maintain 100% compliance:

```bash
./scripts/verify.sh
```

