<!-- [LAYER: CORE] -->
# Workflow 05 — CAS Storage & State Reconciliation

## 1. Storage Layout & Hashing Protocol

All body content and binary assets are stored in a Content-Addressable Storage (CAS) hierarchy:

```
.heav3ns/
└── cas/
    ├── [0-9a-f]{2}/
    │   └── [0-9a-f]{62}
```

- Path computation: `cas/<digest[0..2]>/<digest[2..64]>`
- Hash algorithm: SHA-256

---

## 2. The Proof-Before-Mutation State Reconciliation Protocol

When discrepancy is detected between active manifests and physical storage:

1. **Step 1: Audit**: Compute SHA-256 of the active payload on disk.
2. **Step 2: Compare**: Verify if hash equals `item.current_revision.hash`.
3. **Step 3: Rollback Search**: If discrepancy exists, inspect `item.revisions` in reverse chronological order:
   - For each revision $R_i$, test if `cas/` contains a valid blob matching $R_i.\text{hash}$.
   - If found, create a new revision $R_{\text{restored}}$ pointing to the intact blob.
4. **Step 4: Quarantine**: If no valid blob is found:
   - Isolate corrupted disk bytes to `.heav3ns/quarantine/payloads/<id>.bin`.
   - Record entry in `QuarantineLedger`.
   - Update diagnostics.
