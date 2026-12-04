<!-- [LAYER: UI] -->
# Contributing to HEAV3NS-PRESS

Thank you for contributing to **HEAV3NS-PRESS** — an aggressively compact, self-governing publishing infrastructure written in Rust based on the **Joyzoning** architectural methodology and the **Deploy-and-Abandon** doctrine.

Please read our [Code of Conduct](CODE_OF_CONDUCT.md) and [Architectural Constitution](docs/CONSTITUTION.md) before participating.

---

## Quick links

| Resource | Location |
| :--- | :--- |
| Root README | [README.md](README.md) |
| Agent Operational Entrypoint | [AGENTS.md](AGENTS.md) |
| Documentation Hub | [docs/README.md](docs/README.md) |
| Documentation Guide | [docs/DOCS_GUIDE.md](docs/DOCS_GUIDE.md) |
| Maintainer Guide | [docs/MAINTAINER.md](docs/MAINTAINER.md) |
| Code-to-Doc Map | [docs/CODE_TO_DOC_MAP.md](docs/CODE_TO_DOC_MAP.md) |
| Security Policy | [SECURITY.md](SECURITY.md) |

---

## The Five Mandatory Coding Rules

1. **Header Tags**: Every Rust file must declare its architectural zone on line 1 (`// [LAYER: <ZONE>]`). Every markdown file must begin with `<!-- [LAYER: UI] -->`.
2. **Geographic Alignment (PGA)**: Physical directory location must match declared layer tags (`src/domain/**` → `[LAYER: DOMAIN]`).
3. **0% I/O in `DOMAIN`**: Never import `std::fs`, `std::net`, `axum`, or concrete infrastructure in `src/domain/`.
4. **Contractual Sovereignty (`I<Name>`)**: Core orchestrators bind exclusively to formal trait contracts in `src/domain/interfaces/`.
5. **Leaf Plumbing Purity**: `src/plumbing/` contains stateless helpers. Zero upward imports, zero mutable module-scope state.

---

## Pull Request Verification Gates

Before submitting a pull request, run the unified verification script:

```bash
./scripts/verify.sh
```

Every PR must satisfy:
1. `cargo fmt --check`: Clean formatting.
2. `cargo clippy --all-targets -- -D warnings`: Zero warnings.
3. `cargo test --all-targets`: All 48 unit and integration tests passing.
4. `joy-check`: `PASS (SOVEREIGN)` with zero blocking violations.
5. `docs-check`: Zero missing docs, zero broken relative links, metric parity.

---

## Reporting Bugs & Security

- **General Bugs**: Open a GitHub issue detailing command, inputs, and stderr.
- **Security Vulnerabilities**: Report privately according to [SECURITY.md](SECURITY.md).

