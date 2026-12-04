<!-- [LAYER: UI] -->
# Blameless Engineering Postmortems

<p align="center">
  <a href="../README.md">Docs Hub</a> ·
  <a href="../adr/README.md">ADRs</a> ·
  <a href="../playbooks/README.md">Playbooks</a> ·
  <a href="../wiki/README.md">Wiki</a> ·
  <a href="../kb/README.md">Knowledge Base</a> ·
  <a href="../OPERATIONS.md">Operations Runbook</a>
</p>

In **HEAV3NS-PRESS**, operational and architectural failures are treated as **system design opportunities, never individual or model mistakes**.

Modeled on **Google SRE** and **PagerDuty** blameless postmortem culture, every postmortem here must close the engineering loop:
1. A permanent **code defense or invariant** in `src/`.
2. An **automated regression test** in `tests/`.
3. An architectural decision record in [`docs/adr/`](../adr/README.md).
4. An operational playbook entry in [`docs/playbooks/`](../playbooks/README.md) and [`docs/kb/`](../kb/README.md).

---

## Closed-loop incident learning pipeline

```mermaid
flowchart LR
  INC["1. Failure Discovered"] --> PM["2. Blameless Postmortem (docs/postmortems/PM-xxx)"]
  PM --> ADR["3. Architecture Decision (docs/adr/ADR-xxxx)"]
  ADR --> CODE["4. Code Guard & Regression Test (src/ & tests/)"]
  CODE --> PB["5. Playbook Promotion (docs/playbooks/ & docs/kb/)"]
```

---

## Postmortem registry

| ID | Incident Title | Severity | Affected Subsystem | Preventative ADR & Test Suite | Status |
| :--- | :--- | :---: | :--- | :--- | :---: |
| [Template](0000-postmortem-template.md) | Canonical Blameless Postmortem Template | Template | All Zones | [`scripts/docs-check.mjs`](../../scripts/docs-check.mjs) | Active |
| **[PM-001](PM-001-corrupted-wal-mid-stream-torn-write.md)** | Mid-Stream Torn Write in WAL During Sudden Termination | `SEV-1` | `FileContentStore` / WAL | [ADR-0004](../adr/0004-sha256-cas-merkle-backups-and-immutable-revisions.md) · [`tests/autonomous_endurance.rs`](../../tests/autonomous_endurance.rs) | Resolved |
| **[PM-002](PM-002-cas-bit-flip-and-silent-corruption-prevention.md)** | CAS Bit-Flip & Silent Storage Corruption Prevention | `SEV-1` | `CasStore` / `SelfHealing` | [ADR-0005](../adr/0005-self-healing-state-reconciliation-and-quarantine.md) · [`tests/autonomous_endurance.rs`](../../tests/autonomous_endurance.rs) | Resolved |
| **[PM-003](PM-003-multibyte-utf8-panic-in-slug-and-excerpt.md)** | Multibyte UTF-8 Boundary Slice Panics in Slug & Excerpts | `SEV-2` | `src/plumbing/markdown.rs` | [ADR-0001](../adr/0001-autonomous-distillation-and-deploy-and-abandon.md) · [`src/plumbing/markdown.rs`](../../src/plumbing/markdown.rs) | Resolved |
| **[PM-004](PM-004-scheduled-publishing-clock-skew-and-drift.md)** | Scheduled Publishing Clock Skew & Timezone Drift | `SEV-2` | `src/core/engine.rs` | [ADR-0001](../adr/0001-autonomous-distillation-and-deploy-and-abandon.md) · [`src/plumbing/time.rs`](../../src/plumbing/time.rs) | Resolved |
| **[PM-005](PM-005-path-traversal-via-malicious-content-slugs.md)** | Path Traversal Attack Resistance via Slug Validation | `SEV-1` | `src/domain/policy.rs` | [ADR-0001](../adr/0001-autonomous-distillation-and-deploy-and-abandon.md) · [`tests/autonomous_endurance.rs`](../../tests/autonomous_endurance.rs) | Resolved |

---

## Blameless postmortem standards

1. **No "human error" or "LLM hallucination" as root cause**: If an agent or operator provided invalid parameters, ask *why the CLI or interface allowed invalid execution*.
2. **Mandatory structural sections**: Every postmortem must include:
   - `## Summary`
   - `## Root cause`
   - `## Action items`
   - `## Lessons learned`
3. **Automated verification**: Verified by `scripts/docs-check.mjs`.

