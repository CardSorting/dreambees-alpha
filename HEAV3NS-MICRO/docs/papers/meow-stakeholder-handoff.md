<!-- [LAYER: UI] -->
# MEOW Zenith — Stakeholder Handoff (`HEAV3NS-MICRO`)

<p align="center">
  <a href="README.md">Papers Hub</a> ·
  <a href="meow-philosophy.md">MEOW Philosophy</a> ·
  <a href="meow-technical-whitepaper.md">MEOW Technical Whitepaper</a> ·
  <a href="../README.md">Docs Hub</a>
</p>

![MEOW Zenith Results & Guarantees](assets/meow-zenith-results.png)

> **Executive Summary**: `HEAV3NS-MICRO` now ships a production-hardened implementation of **MEOW (Model-Efficient Order-aware Workflow)** — inspired by *Egg of `meow/acc`* — replacing coarse wave-barrier tool execution with a transitive-reduced, critical-path DAG scheduler, two-tier ABA-proof single-flight coalescing, an epoch-guarded byte-capped true-LRU cache, zero-stat cancellable directory traversal, and live per-step progress streaming. Every guarantee is verified by **20 dedicated MEOW proof tests** and **232/232 passing Rust library tests** with **0 Joyzoning violations**.

---

## 1. What Changed & Why It Matters

Before MEOW Zenith, `HEAV3NS-MICRO` partitioned tool batches into sequential waves (`partition_waves`) and awaited `join_all(wave)` at each barrier. A single slow tool stalled every subsequent wave, concurrent duplicate reads/searches executed redundantly on disk, blocking filesystem walks ran inline on single-threaded runtimes without cancellation hooks, and the UI waited for the full batch to finish before seeing step completions.

| Operational Dimension | Before (Wave Barriers) | After (MEOW Zenith) | Owning Module |
| :--- | :--- | :--- | :--- |
| **Scheduling model** | Sequential wave barriers (`join_all`) | Transitive-reduced DAG + critical-path `BinaryHeap` (`FuturesUnordered`) | [`src/core/meow_scheduler.rs`](../../src/core/meow_scheduler.rs) |
| **Duplicate reads & searches** | Post-completion cache only (all concurrent duplicates miss) | Intra-batch coalescing (15/16 reads, 7/8 searches) + cross-task ABA-proof `SingleFlightCoalescer` | [`src/core/tool_governor.rs`](../../src/core/tool_governor.rs) |
| **Cache coherence & memory** | Unbounded byte footprint; full wipe at 512 entries; stale-write race | Monotonic `epoch` coherence (`store_if_epoch`), true LRU, strict `32 MiB` byte cap & `2 MiB` entry cap | [`src/core/tool_governor.rs`](../../src/core/tool_governor.rs) |
| **Read-only shell commands** | Every `run_command` serialized as a global barrier | Conservative AST/flag classifier unlocks concurrent read-only inspection while serializing with any mutation | [`src/domain/types/meow_schedule.rs`](../../src/domain/types/meow_schedule.rs) |
| **Interactive approvals** | Concurrent `AskUser` prompts could collide | Dedicated `approval_mutex` strictly serializes interactive prompts (`max_active == 1`) | [`src/core/tool_dispatch.rs`](../../src/core/tool_dispatch.rs) |
| **Cancellation & event loop** | Synchronous FS/search walks blocked event loop & ignored cancel | `tokio::task::spawn_blocking` + `tokio::select!` + cooperative `CancellationToken` in every walk | [`src/infrastructure/search_tools.rs`](../../src/infrastructure/search_tools.rs) |
| **Directory syscalls** | 2–5 `stat`/`realpath` syscalls per entry | Zero-`stat` `entry.file_type()` + zero-syscall `verify_canonical_non_symlink_access` | [`src/infrastructure/search_tools.rs`](../../src/infrastructure/search_tools.rs) |
| **UI responsiveness** | Batch-level progress only (`0 -> N`) | Live per-step `EngineProgressStatus::InProgress` streaming (`1..N`) with strict `0..N` model ordering | [`src/core/engine_loop.rs`](../../src/core/engine_loop.rs) |

---

## 2. Production Safety Guarantees (Verified, Not Assumed)

Every non-negotiable safety invariant is mechanically enforced in code and proven in [`src/core/meow_tests.rs`](../../src/core/meow_tests.rs):

1. **Strict Request-Order Determinism**: Regardless of out-of-order concurrent completion or critical-path priority promotion, tool results returned to the LLM and persisted to `SessionMessage` always align `1:1` with the original `tool_calls` array.
2. **Zero Stale Cache Poisoning**: A monotonic `epoch` increments before and after every mutating tool (including failed/partial mutations). Any in-flight read started at an older epoch is rejected by `store_if_epoch` and never poisons `ToolExecutionCache`.
3. **Path-Scoped Coalescing & ABA Immunity**: `SingleFlightCoalescer` tracks `(flight_id, resources)` per key. Mutations detach only overlapping or workspace-wide in-flight keys (keeping disjoint reads coalescing), and `SingleFlightGuard` removes a key only if it still owns `flight_id`.
4. **Isolated Cross-Task Cancellation**: If a Leader's `CancellationToken` fires, its guard drops without broadcasting a cancellation error to Followers on independent tokens, allowing Followers to promote cleanly to a new Leader.
5. **Fail-Closed `stopOnError` Semantics**: When `stopOnError: true` is active in `execute_tools`, no mutating step can launch until all earlier steps `0..i` have succeeded — eliminating race windows where a later write mutates disk before an earlier read fails.
6. **Adversarial Shell Guardrails**: `is_provably_readonly_shell_command` rejects redirections, pipes, chaining, command/parameter substitution (`$(`, `${`, backticks), NUL bytes, and code-executing flags (`rg --pre`, `git --ext-diff`, `git --textconv`, `git --exec`), and assigns empty `resources` so read-only shell commands always serialize against workspace mutations even from a subdirectory `cwd`.

---

## 3. Rollout, Ownership & Operational Checklist

### Ownership Map (5-Zone Joyzoning)

| Zone | Files Owned | Responsibility |
| :--- | :--- | :--- |
| `DOMAIN` | [`src/domain/types/meow_schedule.rs`](../../src/domain/types/meow_schedule.rs) | Pure DAG plan builder, transitive reduction, critical-path depth, conflict rules, read-only shell classifier |
| `CORE` | [`src/core/meow_scheduler.rs`](../../src/core/meow_scheduler.rs), [`src/core/tool_governor.rs`](../../src/core/tool_governor.rs), [`src/core/tool_dispatch.rs`](../../src/core/tool_dispatch.rs), [`src/core/batch_executor.rs`](../../src/core/batch_executor.rs), [`src/core/engine_loop.rs`](../../src/core/engine_loop.rs), [`src/core/slash_and_swarm.rs`](../../src/core/slash_and_swarm.rs) | DAG execution, single-flight coalescing, true-LRU byte-capped cache, approval serialization, live step streaming |
| `INFRASTRUCTURE` | [`src/infrastructure/search_tools.rs`](../../src/infrastructure/search_tools.rs), [`src/infrastructure/fs_tools.rs`](../../src/infrastructure/fs_tools.rs) | Zero-stat `d_type` traversal, cooperative `CancellationToken` checks, single-stat `list_dir` |
| `UI` | [`docs/papers/`](README.md) | Stakeholder handoff, philosophy, whitepaper, visual assets, and demo video |

### Verification Commands for Stakeholders & SREs

```bash
# 1. Run all 20 MEOW Zenith proof tests (~0.2s)
cargo test meow_tests -- --nocapture

# 2. Run the full Rust library test suite (232 active tests)
cargo test --lib

# 3. Verify Joyzoning architectural compliance (0 errors, 0 fat-module warnings)
npx -y heav3ns-joy@1.0.0 check . --phase post-edit \
  --scope src/domain/types/meow_schedule.rs,src/core/meow_scheduler.rs,src/core/meow_tests.rs,src/core/tool_governor.rs,src/core/tool_dispatch.rs,src/core/tool_registry.rs,src/core/batch_executor.rs,src/core/slash_and_swarm.rs,src/core/engine_loop.rs,src/infrastructure/fs_tools.rs,src/infrastructure/search_tools.rs \
  --format compact
```

---

## 4. Visual & Video Deliverables

- **Results Infographic**: [`assets/meow-zenith-results.png`](assets/meow-zenith-results.png)
- **6-Step Architecture Poster**: [`assets/meow-zenith-pipeline.png`](assets/meow-zenith-pipeline.png)
- **Kawaii Nekomimi Demo Video**: [`assets/meow-zenith-demo.mp4`](assets/meow-zenith-demo.mp4) — animated 1080p walkthrough demonstrating sequential vs. MEOW DAG execution, single-flight coalescing, epoch cache safety, and in-order result assembly in the *Egg of `meow/acc`* aesthetic.
