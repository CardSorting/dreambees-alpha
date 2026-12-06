<!-- [LAYER: UI] -->
# Architecture Decision Records (ADRs)

| ID | Title | Status |
|---|---|---|
| [`ADR-0001`](ADR-0001-single-tenant-wal-snapshot-kernel.md) | Single-Tenant WAL & Snapshot Kernel (`D1Ledger` + `R2ObjectStore`) | Accepted |
| [`ADR-0002`](ADR-0002-idempotent-checkout-and-atomic-cart-merge.md) | Idempotent Checkout & Atomic Guest-to-User Cart Merge | Accepted |
| [`ADR-0003`](ADR-0003-streaming-compressed-ledger-and-resource-guarded-autoroll.md) | Streaming Compressed `D1Ledger`, Bounded `R2ObjectStore`, OS `flock(2)`, and Resource-Guarded Autoroll | Accepted |

Template: [`0000-adr-template.md`](0000-adr-template.md)
