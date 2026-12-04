<!-- [LAYER: UI] -->
# ADR-0002: Idempotent Checkout & Atomic Guest-to-User Cart Merge

## Status

Accepted

## Context

Concurrent cart mutations, network retries during checkout, and guest-to-login cart merges can cause double-charging, stock drift, or partial merges if split across multiple transactions.

## Decision

- Serialize per-owner cart operations with `StripedLocks<128>` in [`src/core/store_service.rs`](../../src/core/store_service.rs).
- Commit checkout (`RecordCheckout`), guest-to-user cart merge (`MergeCarts`), and order cancellation stock restoration (`CancelOrderRestoreStock`) as single atomic WAL entries in [`src/ledger.rs`](../../src/ledger.rs).
- Deduplicate checkout retries via `idempotency_key` in `committed_tx_outcomes`.

## Consequences

- Retrying a timed-out checkout returns the original `Order` without re-deducting stock.
- Guest cart merges cannot leave duplicate items on crash.

## Verification

Verified by `end_to_end_single_tenant_store_cart_checkout_and_admin` and `cancel_order_restores_stock_and_password_change_revokes_sessions` in [`tests/store_and_kernel.rs`](../../tests/store_and_kernel.rs).
