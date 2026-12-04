<!-- [LAYER: UI] -->
# Playbook PB-01: Architectural Violation Remediation

<p align="center">
  <a href="README.md">Playbooks Hub</a> ·
  <a href="../CONSTITUTION.md">Constitution</a> ·
  <a href="../CODEBASE_STANDARDS.md">Codebase Standards</a> ·
  <a href="../adr/0002-zero-io-domain-and-joyzoning-architecture.md">ADR-0002</a>
</p>

Operational runbook for diagnosing and remediating Joyzoning and spatial boundary violations reported by `joy-check` or `cargo clippy`.

---

## Triage at a glance

| Symptom / Diagnostic Code | Root Cause | Immediate Remediation Action |
| :--- | :--- | :--- |
| `SPI-206`: Domain I/O or layer leak | File in `src/domain/` imports `std::fs`, `std::net`, `axum`, or concrete infrastructure | Move concrete I/O to `src/infrastructure/` and declare a formal trait in `src/domain/interfaces/` |
| `SPI-208`: Missing or misaligned header | File lacks `// [LAYER: <ZONE>]` or declared zone doesn't match physical directory | Correct top line to match path: `src/domain/**` → `[LAYER: DOMAIN]`, `docs/**` → `[LAYER: UI]` |
| `SPI-209`: Import traversal depth | Relative import exceeds 3 parent levels (`super::super::super::super`) | Use crate root imports (`crate::domain::...`) or restructure modules |
| `SPI-205`: Mutable state in Plumbing | Module in `src/plumbing/` defines mutable global state | Refactor state to be passed explicitly as pure function arguments |

---

## Remediation steps

### 1. Remediating Domain I/O Leaks (`SPI-206`)

1. Identify the violating import in `src/domain/` (e.g. `use std::fs::File;`).
2. Extract the required capability into a formal trait in `src/domain/interfaces/`:
   ```rust
   // [LAYER: DOMAIN]
   pub trait IMyStoragePort: Send + Sync {
       fn read_payload(&self, id: &str) -> Result<Vec<u8>, DomainError>;
   }
   ```
3. Implement the trait in an infrastructure adapter under `src/infrastructure/`.
4. Inject the trait implementation into `CORE` or composition root (`src/main.rs`).

### 2. Healing Missing or Misaligned Headers (`SPI-208`)

Ensure line 1 contains the appropriate comment tag:
- Rust files (`.rs`): `// [LAYER: <ZONE>]`
- Markdown (`.md`): `<!-- [LAYER: UI] -->`
- Shell scripts (`.sh`): `# [LAYER: UI]`

### 3. Reconciling Circular Dependencies (`SPI-201`)

If two modules in `CORE` or `INFRASTRUCTURE` depend cyclically on each other:
1. Extract shared models or types into `src/domain/`.
2. Extract stateless helpers into `src/plumbing/`.
3. Invert the dependency by introducing an interface contract in `src/domain/interfaces/`.

---

## Verification

Run the sovereign Joyzoning validator:

```bash
node /Users/bozoegg/Desktop/HEAV3NS-JOY/bin/joy-check.mjs .
```

Expected output:
```
HEAV3NS-JOY SOVEREIGN AUDIT REPORT — PASS (SOVEREIGN)
Blocking Violations (0): None. 100% Joyzoning Conformance.
```

