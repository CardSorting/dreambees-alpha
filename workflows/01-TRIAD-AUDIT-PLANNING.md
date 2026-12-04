<!-- [LAYER: CORE] -->
# 01 — The Triad Audit & Strategic Planning Workflow

Before executing non-trivial multi-file changes, architectural migrations, or edits to high-gravity modules, perform a **Triad Audit**.

The Triad Audit evaluates every proposed change through three independent engineering personas—**The Architect**, **The Critic**, and **The SRE**—preventing structural violations before a single line of code is written.

---

## 1. When to Run a Triad Audit

1. Creating one or more new modules across zones.
2. Modifying a file with high afferent coupling ($C_a > 5$) or high blast radius.
3. Decomposing a large module or breaking a circular dependency (`SPI-201`).
4. Introducing a new external provider adapter or storage driver.

---

## 2. The Three Lenses of the Triad Audit

### Lens 1: The Architect (Zone Sovereignty & Graph Topology)
- **Zone Ownership**: Which of the 5 zones (`DOMAIN`, `CORE`, `INFRASTRUCTURE`, `PLUMBING`, `UI`) owns each file?
- **Geographic Alignment**: Does every target file path match its `[LAYER: <ZONE>]` header tag?
- **Dependency Direction**: Do all new imports point inward toward `DOMAIN` contracts and `PLUMBING` utilities?
- **Contractual Sovereignty**: If `CORE` needs a new capability from `INFRASTRUCTURE`, is `I<ServiceName>` defined in `src/domain/interfaces/` first?
- **Cycle & Depth Check**: No cycles (`SPI-201`) or relative depths $> 3$.

### Lens 2: The Critic (Edge Cases, Scale, & Security)
- **Boundary & Empty Inputs**: Test empty inputs, invalid model names, expired evidence, revoked tokens.
- **Malformed & Adversarial Data**: Handle corrupted JSON manifests, tampered ciphertexts, cross-tenant key mismatches.
- **Concurrency & Poison Resilience**: Verify `SharedState<T>` poison recovery under simulated panics.

### Lens 3: The SRE (Resilience, Observability, & Rollback)
- **Failure Modes & Error Propagation**: Surface typed `FabricError` variants; avoid panics in production paths.
- **Unknown Execution Safety**: Ambiguous in-flight runs transition to `RunStatus::Unknown` without double-dispatch.
- **Verification**: Run `cargo test` and `node bin/joy-check.mjs .` before concluding.

