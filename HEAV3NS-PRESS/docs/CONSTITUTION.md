<!-- [LAYER: UI] -->
# The Sovereign Constitution of HEAV3NS-PRESS

This document defines the immutable laws of structural integrity, spatial sovereignty, and autonomous publishing execution for **HEAV3NS-PRESS**.

## I. The Law of Category Dismantling (Prime Directive)
Traditional CMS architecture—with plugin ecosystems, arbitrary extension execution, legacy administrative dashboards, and permanent human maintenance obligations—is permanently abolished.
- **Rule**: HEAV3NS-PRESS is built as an aggressively compact, single-binary Rust-native publishing infrastructure.
- **Enforcement**: Zero plugin infrastructure, zero external database daemon requirements, zero manual maintenance obligations.

## II. The Law of Purity (Domain & Plumbing Sovereignty)
The **`DOMAIN`** layer is the holy of holies; the **`PLUMBING`** layer is its stateless foundation.
- **Rule**: Direct imports of concrete I/O modules (`std::fs`, `std::net`, `std::process`, `tokio::fs`, `tokio::net`, `reqwest`, `sqlx`) or UI in the `DOMAIN` layer are strictly forbidden (0% I/O invariant). `PLUMBING` modules have zero upward imports and zero mutable module-scope state (`SPI-205`).
- **Enforcement**: Automated blocking (`SPI-206`, `SPI-205`) via `joy-check`.

## III. The Law of Contractual Identity (Dependency Inversion)
Modules shall depend upon abstractions, not concretions.
- **Rule**: When `CORE` orchestrators depend on `INFRASTRUCTURE` capabilities (content store, CAS storage, environment inspection, backup engine, state reconciler), they bind exclusively to formal `I<ClassName>` contracts in `src/domain/interfaces/` (`IContentStore`, `ICasStorage`, `IEnvironmentValidator`, `IBackupEngine`, `IStateReconciler`).
- **Enforcement**: Conformance verified by `joy-check` (`SPI-107`, `SPI-206`).

## IV. The Law of Cryptographic Truth (Reality Parity & CAS)
The publishing state must mirror physical reality with mathematical fidelity.
- **Rule**: Every content item, versioned revision, and media asset is bound to a canonical SHA-256 hash. Backups are sealed with deterministic Merkle roots.
- **Enforcement**: Automated bitrot detection and CAS verification (`ICasStorage::verify_blob_integrity`) detect disk decay or unauthorized modification immediately.

## V. The Law of Proof-Before-Mutation & Zero Data Loss
High-velocity autonomous actions must be governed by causal proof and reversible safety.
- **Rule**: Self-healing operates under strict proof: Audit -> MutationPlan -> Execute -> Post-Verification. If an item suffers bitrot, the engine rolls back to the most recent intact revision. If no intact revision exists, the engine **never** silently deletes or conceals data—it isolates the raw payload into an auditable `QuarantineLedger`.
- **Enforcement**: `AutonomousEngine::tick()` and `SelfHealingCoordinator` enforce safety invariants on every cycle.

## VI. The Law of Autonomous Endurance (Deploy-and-Abandon)
The infrastructure assumes complete responsibility for its continued operational health.
- **Rule**: The system must independently bootstrap itself, validate host resources, publish scheduled material, reconcile state, execute verified journal compaction, prune expired backups, and expose self-observing diagnostics.
- **Enforcement**: Continuous autonomous supervisor daemon (`heav3ns-press serve`) or headless single-shot cycles (`heav3ns-press tick`).

