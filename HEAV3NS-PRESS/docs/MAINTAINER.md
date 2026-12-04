<!-- [LAYER: UI] -->
# Documentation Maintainer Guide

<p align="center">
  <a href="README.md">Docs Hub</a> ·
  <a href="DOCS_GUIDE.md">Docs Guide</a> ·
  <a href="CODE_TO_DOC_MAP.md">Code-to-Doc Map</a> ·
  <a href="RELEASING.md">Releasing</a>
</p>

Guidelines for maintaining documentation parity with the live Rust codebase of **HEAV3NS-PRESS**.

---

## When You Change Code, Update Docs

Use [CODE_TO_DOC_MAP.md](CODE_TO_DOC_MAP.md) to locate the relevant documentation page. Minimum updates required:

| Code Change | Documentation to Update |
| :--- | :--- |
| New public function, struct, or trait in `src/domain/` or `src/core/` | [api/public-api.md](api/public-api.md), [PROJECT_MAP.md](PROJECT_MAP.md) |
| New CLI subcommand or flag in `src/ui/cli.rs` | [api/cli.md](api/cli.md), [`../README.md`](../README.md), [papers/companion-brief.md](papers/companion-brief.md) |
| New HTTP route in `src/ui/http.rs` | [OPERATIONS.md](OPERATIONS.md), [`../README.md`](../README.md), [api/public-api.md](api/public-api.md) |
| New MCP tool, resource, or prompt in `src/ui/mcp.rs` | [MCP_GUIDE.md](MCP_GUIDE.md), [wiki/mcp-and-agent-harnesses.md](wiki/mcp-and-agent-harnesses.md), [`../llms.txt`](../llms.txt) |
| New error variant or diagnostic code in `src/domain/` | [api/errors.md](api/errors.md), [kb/symptom-diagnosis-matrix.md](kb/symptom-diagnosis-matrix.md) |
| New architectural decision or invariant change | Copy [adr/0000-adr-template.md](adr/0000-adr-template.md) to `docs/adr/`, update [adr/README.md](adr/README.md) |
| New failure mode or edge case observed | Copy [postmortems/0000-postmortem-template.md](postmortems/0000-postmortem-template.md) to `docs/postmortems/`, update [playbooks/](playbooks/README.md) |

---

## Automated Documentation Guardrails (`scripts/docs-check.mjs`)

Documentation is verified by a zero-dependency Node.js verifier:

```bash
node ./scripts/docs-check.mjs .
```

### What `docs-check.mjs` Enforces:

1. **Required Documentation Inventory**: Every canonical document in `docs/` (`adr/`, `playbooks/`, `wiki/`, `postmortems/`, `kb/`, `api/`, `papers/`, `architecture/`) and root (`README.md`, `AGENTS.md`, `SOUL.md`, `VALIDATION_REPORT.md`, `Cargo.toml`) must exist.
2. **Joyzoning Tag Compliance**: Every markdown file must begin with `<!-- [LAYER: UI] -->`.
3. **Hub Indexing & Structural Headings**:
   - `docs/README.md` must contain all required sections, hub links, and a Mermaid diagram.
   - Every ADR (`docs/adr/0*.md`) must be indexed in `docs/adr/README.md` and contain `## Status`, `## Context`, `## Decision`, `## Consequences`, and `## Verification`.
   - Every Playbook (`docs/playbooks/PB-*.md`) must be indexed in `docs/playbooks/README.md` and contain `## Triage at a glance`, `## Remediation steps`, and `## Verification`.
   - Every Postmortem (`docs/postmortems/PM-*.md`) must be indexed in `docs/postmortems/README.md` and contain `## Summary`, `## Root cause`, `## Action items`, and `## Lessons learned`.
   - Every KB article must be indexed in `docs/kb/README.md`.
4. **Zero Broken Links**: All relative markdown links `[label](target)` must resolve to valid files on disk.
5. **Metric Parity**: Published metrics in `docs/README.md` and `docs/papers/companion-brief.md` must match `Cargo.toml` and the test suite count.

---

## Full Verification

Run the unified verification script:

```bash
./scripts/verify.sh
```

