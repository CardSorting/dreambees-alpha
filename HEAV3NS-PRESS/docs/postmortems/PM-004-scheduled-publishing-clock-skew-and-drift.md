<!-- [LAYER: UI] -->
# PM-004: Scheduled Publishing Clock Skew & Timezone Drift

- **Date**: 2026-11-08
- **Severity**: SEV-2
- **Affected Subsystem**: `src/core/engine.rs` & `src/plumbing/time.rs`
- **Related ADR**: [ADR-0001](../adr/0001-autonomous-distillation-and-deploy-and-abandon.md)
- **Resolved By**: Strict ISO-8601 UTC timestamp normalization and monotonic supervisory intervals

---

## Summary

In testing scheduled posts across server nodes in different timezones, scheduled posts failed to publish at the intended time or triggered hours early due to naive local datetime parsing that disregarded UTC offsets.

## Root cause

Article scheduling timestamps were originally compared without enforcing canonical UTC conversion. When the daemon evaluated `schedule <= now()`, system timezone offsets caused mismatch between the author's local intent and the server's local clock.

## Action items

1. **Immediate Mitigation**: Updated `src/plumbing/time.rs` to parse all timestamps as `DateTime<Utc>` and reject un-zoned strings.
2. **Preventative Engineering**: Standardized all storage representations and API schemas on strict ISO-8601 UTC (`YYYY-MM-DDTHH:MM:SSZ`).
3. **Automated Regression Test**: Implemented `test_autonomous_scheduled_publishing_lifecycle` in `tests/autonomous_endurance.rs` and `test_time_roundtrip` in `src/plumbing/time.rs`.

## Lessons learned

- Storage engines must be strictly timezone-agnostic: store UTC everywhere, format local time only in UI presenters.
- Autonomous supervisor ticks must compare monotonic timestamps or strict UTC instances.

