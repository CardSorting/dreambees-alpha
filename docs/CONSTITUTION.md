<!-- [LAYER: UI] -->
# Constitution

Normative architectural invariants for **Dreambees Omega**:

1. **Domain Purity**: `src/domain/` performs `0%` I/O and never imports `infrastructure` or `ui`.
2. **Plumbing Isolation**: `src/plumbing/` is stateless and never imports from `domain`, `core`, `infrastructure`, or `ui`.
3. **Atomic Durability**: Financial/inventory state transitions (`RecordCheckout`, `MergeCarts`, `CancelOrderRestoreStock`) commit as single atomic WAL entries.
4. **Documentation Sovereignty**: Every Markdown and config file carries a valid `[LAYER: <ZONE>]` tag and passes `npm run docs:check`.
