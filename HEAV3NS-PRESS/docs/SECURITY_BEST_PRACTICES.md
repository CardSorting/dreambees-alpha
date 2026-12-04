<!-- [LAYER: UI] -->
# Security Best Practices & Threat Model

<p align="center">
  <a href="README.md">Docs Hub</a> ·
  <a href="CONSTITUTION.md">Constitution</a> ·
  <a href="playbooks/corrupted-state-and-quarantine-recovery.md">PB-02: Recovery</a> ·
  <a href="../SECURITY.md">Security Policy</a>
</p>

This document defines the security architecture, threat model, cryptographic boundaries, and defensive countermeasures in **HEAV3NS-PRESS**.

---

## 1. Threat Model & Mitigations

| Threat Vector | Potential Impact | Defensive Mitigation in HEAV3NS-PRESS |
| :--- | :--- | :--- |
| **Arbitrary Plugin Code Execution (RCE)** | Complete host compromise, unauthorized database tampering | **Eliminated by Design**: HEAV3NS-PRESS has zero plugin infrastructure and zero dynamic extension evaluation ([ADR-0001](adr/0001-autonomous-distillation-and-deploy-and-abandon.md)). |
| **Path Traversal via Slugs (`../../etc/passwd`)** | Arbitrary file read/overwrite on host | Strict regex validation (`^[a-z0-9]+(-[a-z0-9]+)*$`), sanitization against directory separators, and reserved route enforcement ([PM-005](postmortems/PM-005-path-traversal-via-malicious-content-slugs.md)). |
| **Silent Disk Bitrot / Storage Decay** | Silent corruption of articles, tampered historical revisions | Content-Addressable Storage (CAS) with SHA-256 verification and Merkle tree backup validation ([ADR-0004](adr/0004-sha256-cas-merkle-backups-and-immutable-revisions.md)). |
| **Cross-Site Scripting (XSS) in Markdown** | Session hijacking, malicious script execution in browsers | Strict HTML entity sanitization and tag filtering during Markdown-to-HTML conversion ([src/plumbing/markdown.rs](../src/plumbing/markdown.rs)). |
| **Denial of Service via Giant Payloads** | Memory exhaustion, thread starvation | Strict resource limits (`max_body_bytes = 10MB`, `max_title_bytes = 2KB`, `max_tag_bytes = 100B`) enforced in domain validation policies. |
| **Host Disk Exhaustion** | Storage lockup, database corruption | Built-in `SysInspector` continuously checks host free space and sets health to `DEGRADED` (under 1GB) or `CRITICAL` (under 100MB). |

---

## 2. Cryptographic Content-Addressable Storage (CAS)

Every piece of published content, versioned revision, and media asset is stored under its SHA-256 digest:

```
sha256(content_body) = 0a4f5b2...
Target Path: .heav3ns/cas/0a/4f5b2...
```

1. **Tamper-Evident**: If a byte is altered on disk by an external actor, reading the object produces a hash mismatch error immediately.
2. **Deduplication**: Identical revisions or assets share identical CAS blobs automatically.
3. **Immutability**: Revisions in HEAV3NS-PRESS are strictly event-sourced; historical revisions can never be mutated in place.

---

## 3. Safe Model Context Protocol (MCP) Confinement

The MCP stdio server operates under bounded capabilities:
- **No Shell Execution**: MCP tools execute internal Rust functions directly; no shell is ever spawned.
- **Strict Parameter Validation**: All tool arguments are parsed via strongly typed JSON schemas before execution.
- **Audited Operations**: High-impact actions (quarantine modification, rollbacks, backups) generate immutable entries in the audit ledger.

