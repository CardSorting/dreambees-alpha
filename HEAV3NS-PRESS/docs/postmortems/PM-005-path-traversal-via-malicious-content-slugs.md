<!-- [LAYER: UI] -->
# PM-005: Path Traversal Attack Resistance via Slug Validation

- **Date**: 2026-11-08
- **Severity**: SEV-1
- **Affected Subsystem**: `src/domain/policy.rs` & `src/plumbing/slug.rs`
- **Related ADR**: [ADR-0001](../adr/0001-autonomous-distillation-and-deploy-and-abandon.md)
- **Resolved By**: Strict regex whitelist on slugs and reserved HTTP route collision prevention

---

## Summary

During fuzzing and penetration testing, malicious payloads attempting path traversal (`../../etc/passwd` or `..\\..\\windows\\system32`) were passed as post slugs. If a file store blindly concatenated this slug into a storage path, it risked reading or overwriting host files outside `.heav3ns/storage/`.

## Root cause

Lack of upfront lexical whitelisting allowed slugs containing relative directory navigation symbols (`..`, `/`, `\`) to reach infrastructure adapters.

## Action items

1. **Immediate Mitigation**: Introduced `is_valid_slug` regex check (`^[a-z0-9]+(-[a-z0-9]+)*$`) in `src/plumbing/slug.rs`.
2. **Preventative Engineering**: Added `PublishingPolicy::validate_slug` in `src/domain/policy.rs` that rejects path traversal, uppercase letters, leading/trailing hyphens, and reserved system routes (`api`, `healthz`, `metrics`, `posts`, `quarantine`, `backup`).
3. **Automated Regression Test**: Implemented `test_path_traversal_and_malicious_input_resistance` in `tests/autonomous_endurance.rs` asserting rejection of directory traversal strings.

## Lessons learned

- Lexical validation belongs at the domain policy level before any infrastructure adapter receives user inputs.
- Always maintain an explicit reserved words list for user-addressable slug routes.

