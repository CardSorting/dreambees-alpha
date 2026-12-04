<!-- [LAYER: UI] -->
# Deep Technical FAQ & Edge Cases

<p align="center">
  <a href="README.md">KB Hub</a> ·
  <a href="../GETTING_STARTED.md">Getting Started</a> ·
  <a href="../OPERATIONS.md">Operations</a> ·
  <a href="../CONSTITUTION.md">Constitution</a>
</p>

Answers to complex architectural, storage, operational, and edge-case questions for **HEAV3NS-PRESS**.

---

## Storage & Filesystem Edge Cases

### Q1: Can I run HEAV3NS-PRESS on an NFS or network volume?
**Yes**, but with considerations. HEAV3NS-PRESS uses atomic file renames (`fs::rename`) and standard file locks. Most modern NFS v4 and SMB shares support this, though local SSD storage is recommended for optimal low-latency WAL fsync performance.

### Q2: What happens if the server loses power while writing to the WAL?
The system is protected by the append-only newline-delimited WAL design. On restart, the engine validates each line. The partially written trailing line (the torn write) is discarded, and all transactions prior to the crash are replayed without data corruption ([PM-001](../postmortems/PM-001-corrupted-wal-mid-stream-torn-write.md)).

### Q3: How is Content-Addressable Storage (CAS) cleaned up?
When items are deleted or revisions pruned, orphaned CAS blobs can be garbage collected using:
```bash
heav3ns-press heal --gc-cas --dir .heav3ns
```

---

## Operational & Deployment Questions

### Q4: Can I run multiple `heav3ns-press` processes against the same directory?
**No**. To prevent split-brain write conflicts on the WAL and snapshot files, HEAV3NS-PRESS enforces a single writer process. Run a single `heav3ns-press serve` daemon per storage root. Multiple reading processes can consume content over the HTTP API.

### Q5: Can I run in air-gapped environments without Internet access?
**Yes, 100%**. HEAV3NS-PRESS has zero external runtime cloud dependencies. It does not call external license servers, font CDNs, or remote APIs. All HTML views and feeds render entirely locally.

### Q6: How do I change the publishing port?
Pass `--port <NUMBER>` to the `serve` command:
```bash
heav3ns-press serve --port 9000 --dir .heav3ns
```

