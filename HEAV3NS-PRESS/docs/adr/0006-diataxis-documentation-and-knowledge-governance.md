<!-- [LAYER: UI] -->
# ADR-0006: Diátaxis + Institutional Memory Documentation Architecture & Automated Guardrails

- **Status**: Accepted
- **Date**: 2026-11-09
- **Deciders**: HEAV3NS-PRESS Core Architecture Team
- **Technical Story**: [`docs/DOCS_GUIDE.md`](../DOCS_GUIDE.md) · [`docs/kb/knowledge-handling-architecture.md`](../kb/knowledge-handling-architecture.md)

---

## Status

Accepted — Enforced by `node ./scripts/docs-check.mjs .` and [`scripts/verify.sh`](../../scripts/verify.sh).

## Context

As HEAV3NS-PRESS evolved into an autonomous, agent-native publishing system, standard ad-hoc markdown files were insufficient to guide developers, operators, and AI coding agents. Information was scattered, operational runbooks were unstandardized, and there was no machine verification preventing broken links, missing architecture decisions, or out-of-sync metrics.

### Decision drivers

- **Diátaxis Documentation Framework**: Clean separation of Tutorials (Learning), Playbooks (Task/Incident), Reference (Information), and Explanation/Wiki.
- **Institutional Engineering Memory**: SRE Blameless Postmortems (`docs/postmortems/`), MADR Architecture Decision Records (`docs/adr/`), and a Symptom-first Knowledge Base (`docs/kb/`).
- **Zero Documentation Drift**: Automated CI guardrail verifying links, sections, headers, and code metrics.

### Considered options

1. **Monolithic Flat Docs in `docs/*.md`**: Fast to start, but collapses incident runbooks, architecture decisions, and tutorials into an unmaintainable tangle.
2. **External Documentation Portal (Notion/Confluence/Wiki)**: Decoupled from git history; cannot be link-checked or versioned atomically with Rust source PRs.
3. **Structured In-Repo Taxonomy Enforced by `docs-check`**: Five institutional pillars under `docs/` (`adr/`, `playbooks/`, `wiki/`, `postmortems/`, `kb/`) with top navigation breadcrumbs, standard headers, and automated link checking.

## Decision

We chose **Option 3**:
1. Implement the Diátaxis + Institutional Memory taxonomy under `docs/`.
2. Enforce top-of-file `<!-- [LAYER: UI] -->` headers on every markdown document.
3. Provide breadcrumb navigation bars on every page for immediate 1-click exploration.
4. Implement `scripts/docs-check.mjs` to verify required documents, mandatory sections, relative link integrity, and live code metric synchronization.

## Consequences

### Positive

- Immediate, self-contained documentation available directly inside the repository for both human developers and autonomous coding agents.
- Broken links, orphaned pages, or missing postmortem/ADR sections are prevented by CI.
- Full architectural provenance preserved in version control.

### Negative / trade-offs

- Contributors must index new ADRs, Playbooks, Postmortems, and KB articles in their respective hub `README.md` files.

## Verification

```bash
node ./scripts/docs-check.mjs .
./scripts/verify.sh
```

- **Script**: [`scripts/docs-check.mjs`](../../scripts/docs-check.mjs)
- **Hub**: [`docs/README.md`](../README.md) · [`docs/DOCS_GUIDE.md`](../DOCS_GUIDE.md)

