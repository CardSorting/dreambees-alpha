<!-- [LAYER: UI] -->
# PM-0000: Canonical Blameless Postmortem Template

- **Date**: YYYY-MM-DD
- **Severity**: [SEV-1 | SEV-2 | SEV-3 | SEV-4]
- **Affected Subsystem**: [Subsystem / Zone]
- **Related ADR**: [ADR-XXXX](../adr/README.md)
- **Resolved By**: [Commit / PR]

---

## Summary

High-level summary of the incident, user or operational impact, detection time, and resolution duration.

## Root cause

Detailed technical analysis of the failure mechanism. Include sequence of events, code triggers, and five-whys analysis.

## Action items

1. **Immediate Mitigation**: Actions taken to resolve the live incident.
2. **Preventative Engineering**: Code guards, bounds checks, or architectural invariants added.
3. **Automated Regression Test**: Test suite added to prevent recurrence.

## Lessons learned

- What went well during diagnosis?
- What was missing from telemetry or error messages?
- How does this inform future autonomous deploy-and-abandon capabilities?

