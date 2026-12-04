<!-- [LAYER: UI] -->
# PM-001: Mid-Stream Torn Write in WAL During Sudden Termination

- **Date**: 2026-11-08
- **Severity**: SEV-1
- **Affected Subsystem**: `src/infrastructure/file_store.rs` (`FileContentStore`)
- **Related ADR**: [ADR-0004](../adr/0004-sha256-cas-merkle-backups-and-immutable-revisions.md)
- **Resolved By**: Atomic WAL line parsing, checksum checks, and automatic trailing torn write truncation

---

## Summary

During simulated power-failure and abrupt process termination (`kill -9`) mid-flush in endurance testing, the trailing line of `content.wal` was partially written (torn write), containing incomplete JSON bytes. Upon restarting, a naive parser failed to deserialize the file, preventing the daemon from booting.

## Root cause

The original WAL loader read the entire file into memory and invoked `serde_json::from_str` across the entire document. When a trailing byte sequence was truncated mid-token:
1. `serde_json` returned a fatal syntax error.
2. The store aborted initialization rather than trimming the incomplete in-flight record.
3. The server entered a crash loop despite all prior records in the WAL and snapshot being 100% valid.

## Action items

1. **Immediate Mitigation**: Updated `FileContentStore::replay_wal` to parse line-by-line using newline delimiters.
2. **Preventative Engineering**: If the final line fails deserialization or lacks trailing delimiter, the engine treats it as a torn write, truncates it cleanly, logs an advisory, and recovers state up to the last successful transaction.
3. **Automated Regression Test**: Implemented `test_corrupted_wal_mid_stream_resilience` in `tests/autonomous_endurance.rs` asserting full boot recovery from truncated WAL lines.

## Lessons learned

- Storage engines for deploy-and-abandon systems must assume unclean termination at any microsecond.
- Line-delimited JSON with atomic fsync is resilient only when deserializers explicitly discard trailing incomplete records.

