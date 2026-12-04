<!-- [LAYER: DOMAIN] -->
# 05 — The Portable Operational Substrate

## 1. Storage & Verification Trinity

HEAV3NS-PRESS operates on an autonomous triad:

```
[Write-Ahead Log (WAL)] + [Sharded Content-Addressable Storage (CAS)] + [Self-Healing Supervisor Loop]
```

1. **WAL (`FileContentStore`)**: High-throughput in-memory mutations backed by an append-only, newline-delimited transaction log. Safe truncation on recovery from unexpected process crashes.
2. **CAS (`CasStore`)**: SHA-256 addressed payload storage. Zero duplicate blobs, tamper-evident on read.
3. **Supervisor Daemon (`AutonomousEngine`)**: Continuous background ticks executing health checks, scheduled publishing, bitrot detection, revision rollback, and quarantine isolation.

---

## 2. Invariants for Autonomous Operation

- **Zero External Daemons**: No dependency on external database processes.
- **Proof-Before-Mutation**: Audits precede state mutations.
- **Never Silently Destroy**: Quarantined records preserve original payloads for forensic recovery.

