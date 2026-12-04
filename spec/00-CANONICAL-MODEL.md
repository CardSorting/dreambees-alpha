<!-- [LAYER: DOMAIN] -->
# 00 — The Canonical Joyzoning Model

## 1. Purpose & Philosophy

**Joyzoning** (also referred to in source literature as **Architectural Sovereignty** or **The Sovereign Graph**) is a deterministic software architecture convention designed to make structural intent explicit, machine-verifiable, and resilient against multi-turn agentic or human code drift.

In conventional repositories, architectural boundaries are implicit: an unfamiliar developer or coding agent must infer whether a file is pure business logic, a stateful orchestrator, an I/O adapter, or a stateless helper by reading its entire implementation and tracing its transitive imports. Over dozens of edits, boundaries blur—business rules leak into UI views, database calls creep into domain models, circular dependencies form, and "god modules" accumulate.

Joyzoning solves this by establishing **three invariants**:
1. **Archetypal Primacy**: Every source file explicitly declares its architectural zone (`[LAYER: <ZONE>]`) at the top of the file.
2. **Geographic Alignment**: Every source file resides in a physical directory path that matches its declared zone.
3. **Sovereign Graph Physics**: Cross-zone imports, relative path depths, I/O operations, and module sizes are governed by strict, quantifiable thresholds.

---

## 2. The Five Canonical Zones

Every source file in a Joyzoned system belongs to exactly one of five canonical zones.

### 2.1 `DOMAIN` (`src/domain/`)
The heart of the software's business rules, domain models, value objects, domain policies, and formal architectural contracts (`src/domain/interfaces/I*.rs`).

- **Canonical Tag**: `[LAYER: DOMAIN]`
- **Canonical Geography**: `src/domain/`
- **Quantitative Thresholds**:
  - `optimalLogicDensity`: `0.15` (high concentration of pure conditional/domain reasoning)
  - `maxIOEntropy`: `0.00` (**0% I/O allowed**)
  - `maxComplexity`: `5000`
- **Hard Invariants**:
  - **Zero I/O**: Must never import or invoke filesystem, network, process, or database APIs (`std::fs`, `tokio::fs`, `tokio::net`, `reqwest`, SQL/NoSQL drivers).
  - **Zero Upward/Outward Leakage**: Must never import from `INFRASTRUCTURE`, `UI`, or concrete `CORE` orchestrators.
  - **Single-Responsibility Entity Focus**: Keep entities focused; multi-struct files should be grouped into submodules or explicitly audited.
  - **Contractual Sovereignty Host**: Houses the formal `I<ClassName>` interfaces in `src/domain/interfaces/` that decouple `CORE` and `INFRASTRUCTURE`.

### 2.2 `CORE` (`src/core/`, `src/execution.rs`, `src/federation.rs`)
The application orchestration layer: use-case controllers, workflow state machines, federation routers, JoyRide cache, and task runners.

- **Canonical Tag**: `[LAYER: CORE]`
- **Canonical Geography**: `src/core/`, `src/execution.rs`, `src/federation.rs`
- **Quantitative Thresholds**:
  - `optimalLogicDensity`: `0.05`
  - `maxIOEntropy`: `0.00` (delegates concrete I/O to `INFRASTRUCTURE` adapters via `DOMAIN` interfaces)
  - `maxComplexity`: `3000`
- **Hard Invariants**:
  - **UI Decoupling**: Must never import from `UI`. Communication with presentation layers happens via return values, domain events, callbacks, or reactive streams.
  - **I/O Delegation**: Orchestrates `DOMAIN` entities and invokes `INFRASTRUCTURE` capabilities through interfaces (`I*`). Avoid direct low-level I/O primitives inside `CORE`.

### 2.3 `INFRASTRUCTURE` (`src/infrastructure/`, `src/crypto.rs`, `src/ledger.rs`, `src/providers.rs`, `src/storage.rs`)
The concrete boundary with external substrates: Cloudflare D1 ledger, R2 object store, tenant AES-256-GCM vault, and provider HTTP/streaming adapters.

- **Canonical Tag**: `[LAYER: INFRASTRUCTURE]`
- **Canonical Geography**: `src/infrastructure/`, concrete storage/adapter files
- **Quantitative Thresholds**:
  - `optimalLogicDensity`: `0.05`
  - `maxIOEntropy`: `1.00` (100% I/O permitted)
  - `maxComplexity`: `10000`
- **Hard Invariants**:
  - **UI Decoupling**: Must never import from `UI`.
  - **No Embedded Domain Logic**: If an `INFRASTRUCTURE` module exhibits high pure logic density (`> 0.30`) with zero external I/O (`ioEntropy === 0`), extract it to `DOMAIN`.
  - **Contractual Implementation**: Implements `I<ClassName>` interfaces declared in `src/domain/interfaces/`.

### 2.4 `UI` (`src/ui/`, `src/api.rs`, `src/main.rs`, `tests/`)
The presentation and interaction boundary: Axum HTTP Gateway, SSE streaming endpoints, CLI runner, and end-to-end acceptance tests.

- **Canonical Tag**: `[LAYER: UI]`
- **Canonical Geography**: `src/ui/`, `src/api.rs`, `src/main.rs`, `tests/`
- **Quantitative Thresholds**:
  - `optimalLogicDensity`: `0.00`
  - `maxIOEntropy`: `1.00`
  - `maxComplexity`: `15000`
- **Hard Invariants**:
  - **No Direct Infrastructure Access**: `UI` must **never** directly import concrete modules from `INFRASTRUCTURE` (except in designated composition roots like `main.rs` and `acceptance.rs`). All user actions route through `CORE` controllers or `DOMAIN` contracts.

### 2.5 `PLUMBING` (`src/plumbing/`)
The foundational leaf layer: stateless, context-free helper functions, AES-256-GCM / SHA-256 primitives, poison-resilient synchronization (`SharedState<T>`), and architectural linters (`joy_zoning.rs`).

- **Canonical Tag**: `[LAYER: PLUMBING]`
- **Canonical Geography**: `src/plumbing/`
- **Quantitative Thresholds**:
  - `optimalLogicDensity`: `0.00`
  - `maxIOEntropy`: `0.00`
  - `maxComplexity`: `500`
- **Hard Invariants**:
  - **Complete Upward Isolation**: `PLUMBING` is a pure leaf zone. It must **never** import from `DOMAIN`, `CORE`, `INFRASTRUCTURE`, or `UI`.
  - **Strict Statelessness**: Must not hold mutable module-level state.

