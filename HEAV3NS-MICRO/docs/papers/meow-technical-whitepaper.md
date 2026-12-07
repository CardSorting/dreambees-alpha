<!-- [LAYER: UI] -->
# MEOW Zenith — Technical Whitepaper (`HEAV3NS-MICRO`)

<p align="center">
  <a href="README.md">Papers Hub</a> ·
  <a href="meow-stakeholder-handoff.md">Stakeholder Handoff</a> ·
  <a href="meow-philosophy.md">MEOW Philosophy</a> ·
  <a href="whitepaper.md">Core Substrate Whitepaper</a>
</p>

> **Abstract**: This whitepaper specifies the **MEOW Zenith** tool execution engine implemented in `HEAV3NS-MICRO`. We formalize the conflict-safe DAG model with transitive reduction and critical-path priority scheduling, the two-tier ABA-proof single-flight coalescing protocol, the epoch-guarded byte-capped true-LRU cache, the fail-closed `stopOnError` pre-mutation barrier theorem, zero-`stat` cooperative-cancellation filesystem traversal, and the 20-test adversarial proof suite verifying all invariants.

---

## 1. Architectural Placement (5-Zone Joyzoning)

MEOW Zenith adheres strictly to `HEAV3NS-JOY` geographic alignment with zero circular dependencies and every module under the 800-line Tier 1 Optimal cap:

```mermaid
flowchart LR
  UI["UI / AgentEngine Loop<br/>(engine_loop.rs)"] --> CORE["CORE / MEOW Scheduler<br/>(meow_scheduler.rs + tool_dispatch.rs)"]
  CORE --> DOM["DOMAIN / Pure DAG Model<br/>(meow_schedule.rs)"]
  CORE --> GOV["CORE / Cache & Coalescer<br/>(tool_governor.rs)"]
  CORE --> INFRA["INFRASTRUCTURE / Async FS & Search<br/>(fs_tools.rs + search_tools.rs)"]
```

---

## 2. Formal Conflict Model & Transitive-Reduced DAG (`DOMAIN`)

Implemented in [`src/domain/types/meow_schedule.rs`](../../src/domain/types/meow_schedule.rs).

### 2.1 Effect Classification

Given an ordered batch of tool calls $C = \langle c_0, c_1, \dots, c_{n-1} \rangle$, each call $c_i$ is mapped to an effect $E_i \in \{\text{ReadOnly}, \text{TargetedMutation}, \text{GlobalBarrier}\}$ and a normalized resource set $R_i \subseteq \mathcal{P}$:

- **`ReadOnly`**: Non-mutating tools (`view_file`, `grep_search`, `list_dir`, `find_files`, `directory_tree`, `search_symbols`, etc.), plus `run_command` when `is_provably_readonly_shell_command(cmd) == true`. Read-only shell commands are forced to $R_i = \emptyset$ so they run concurrently with all other `ReadOnly` calls while strictly serializing with every `TargetedMutation` (even when `cwd` is a subdirectory referencing `../file`).
- **`TargetedMutation`**: Mutating file tools (`write_file`, `replace_file_content`, `edit_file_anchored`, `move_file`, `delete_file`, `apply_unified_diff`) with $R_i \neq \emptyset$.
- **`GlobalBarrier`**: Mutating `run_command`, `execute_tools`, `rollback_last_mutation`, `batch_replace_regex`, or any mutating tool with $R_i = \emptyset$.

### 2.2 Pairwise Conflict Predicate

Two calls $(j, i)$ with $j < i$ conflict ($\text{conflict}(j, i) = \top$) if and only if:

$$
\text{conflict}(j, i) \iff
\begin{cases}
\top & \text{if } E_j = \text{GlobalBarrier} \lor E_i = \text{GlobalBarrier} \\
\bot & \text{if } E_j = \text{ReadOnly} \land E_i = \text{ReadOnly} \\
(R_j = \emptyset) \lor (R_i = \emptyset) \lor \text{overlaps}(R_j, R_i) & \text{otherwise}
\end{cases}
$$

where $\text{overlaps}(A, B) \iff \exists p \in A, q \in B : p = q \lor \text{prefix}(p, q) \lor \text{prefix}(q, p)$.

### 2.3 Transitive Reduction & Critical-Path Depth

To avoid $O(n^2)$ redundant edges on mutation chains, `MeowBatchPlan::build` iterates $j \in \{i-1, \dots, 0\}$ using a reachability matrix $\text{reach}[j][i]$: an edge $j \to i$ is added only when $\neg\text{reach}[j][i] \land \text{conflict}(j, i)$, then $\text{reach}$ is closed backward over $k < j$. A chain of 10 overlapping mutations produces exactly **9 minimal edges** instead of 45.

Critical-path depth $d_i$ is then computed in reverse topological order:

$$
d_i = \max(\{0\} \cup \{d_v + 1 \mid (i \to v) \in E\})
$$

### 2.4 Fail-Closed `stopOnError` Pre-Mutation Barrier

When `stop_on_error == true` (e.g., `execute_tools`), `execute_batch_meow_stream` adds edges $j \to i$ for all $j < i$ whenever $E_i \neq \text{ReadOnly}$ and recomputes $d_i$. This guarantees that **no mutating step can ever touch disk if any earlier step $j < i$ fails**, while still executing all preceding read-only steps concurrently.

---

## 3. Critical-Path Scheduler & Early-Result Streaming (`CORE`)

Implemented in [`src/core/meow_scheduler.rs`](../../src/core/meow_scheduler.rs):

1. **Intra-Batch Coalescing**: Nodes with `coalesce_key = Some(k)` are grouped by signature $(k, \text{dependencies}_i)$. Duplicates become followers of the earliest leader `leader_idx` without spawning extra futures or tripping `ToolLoopBreaker`.
2. **Critical-Path Priority Queue**: Ready non-follower nodes (`in_degree == 0`) are popped from a `BinaryHeap<(usize, Reverse<usize>)>` ordered by `(critical_depth, Reverse(index))`, launching deep dependency chains ahead of leaf reads under bounded concurrency (`self.max_concurrency`).
3. **Biased Cancellation Select**: Each `FuturesUnordered::next()` races against `cancel_token.cancelled()` via `tokio::select! { biased; ... }`, dropping remaining in-flight futures immediately on cancellation.
4. **Live Streaming + Strict Ordering**: As each leader (and its intra-batch followers) finishes, `on_step_complete(completed_count, total, &rec)` emits live `EngineProgressStatus::InProgress` events in [`src/core/engine_loop.rs`](../../src/core/engine_loop.rs), while each record is placed into `slots[idx] = Some(rec)` so final outputs always align `0..n`.

---

## 4. Epoch-Guarded True-LRU Cache & ABA-Proof Single-Flight (`CORE`)

Implemented in [`src/core/tool_governor.rs`](../../src/core/tool_governor.rs) and [`src/core/tool_dispatch.rs`](../../src/core/tool_dispatch.rs):

### 4.1 Epoch Coherence & Byte-Capped True LRU (`ToolExecutionCache`)

- **Monotonic Epoch**: `epoch: u64` increments via `bump_epoch()` *before* any mutating tool starts and via `invalidate_paths()` / `clear()` *after* completion (for both `Ok` and `Err` outcomes).
- **Stale-Write Rejection**: Leaders snapshot `start_epoch` before dispatch and call `store_if_epoch(start_epoch, ...)`. If any mutation ran concurrently, `epoch != start_epoch`, the write is rejected (`stale_writes_rejected += 1`), and cache coherence is preserved.
- **True LRU + Memory Bounds**: `lookup()` promotes accessed keys to MRU; `store()` enforces both count (`<= 512`) and aggregate serialized byte caps (`MAX_TOOL_CACHE_BYTES = 32 MiB`, `MAX_TOOL_CACHE_ENTRY_BYTES = 2 MiB`).
- **Default Path Normalization**: `compute_key()` strips default `"path": "."` / `"./"` / `""` for search/listing tools so semantically identical queries share one key.

### 4.2 ABA-Proof, Path-Scoped Single-Flight (`SingleFlightCoalescer`)

- **Flight Ownership**: Every leader receives a monotonic `flight_id: u64` stored in `FlightMap: HashMap<String, (u64, Vec<PathBuf>, watch::Receiver<...>)>`. `SingleFlightGuard::complete` and `Drop` call `remove_if_owned()`, preventing a detached older leader from clobbering a newer leader's entry.
- **Path-Scoped Invalidation**: `invalidate_paths(&mutated)` detaches only in-flight entries whose resource set is empty or overlaps `mutated`, preserving coalescing on disjoint files.
- **Leader-Cancel Isolation**: If a leader's `CancellationToken` fires, it drops its guard without sending `Some(Err(...))`. Non-cancelled followers on separate tokens observe channel close with `None` and promote themselves to a new leader.
- **Zero-Read Follower Tracking**: Coalesced `view_file` followers skip redundant `FileReadTracker::record_disk_file` disk reads.
- **Serialized Approvals**: `approval_mutex` (`tokio::sync::Mutex<()>`) serializes `AskUser` callbacks so concurrent tools never interleave user prompts.

---

## 5. Non-Blocking Async FS, Zero-Stat Walks & Cooperative Cancellation (`INFRASTRUCTURE`)

Implemented in [`src/core/tool_registry.rs`](../../src/core/tool_registry.rs), [`src/infrastructure/fs_tools.rs`](../../src/infrastructure/fs_tools.rs), and [`src/infrastructure/search_tools.rs`](../../src/infrastructure/search_tools.rs):

- **Event-Loop Isolation**: `dispatch_builtin` offloads `dispatch_fs_tool_cancellable` via `tokio::task::spawn_blocking` raced against `cancel_token.cancelled()`, keeping even `current_thread` Tokio runtimes completely responsive under concurrent searches.
- **Zero-`stat` Traversal**: `walk_find_files_cancellable`, `build_directory_tree_cancellable`, `walk_grep`, and `collect_source_files_bounded` inspect `entry.file_type()` (`d_type`) instead of `fs::symlink_metadata` + `is_dir()`, and verify credentials via zero-syscall `verify_canonical_non_symlink_access` for non-symlink children of an already-canonicalized root.
- **Cooperative Cancellation**: Every walk and line-scanning loop (`search_file_lines`, `extract_workspace_symbols_cancellable`, `list_dir`) checks `cancel.is_some_and(CancellationToken::is_cancelled)` to exit blocking threads immediately.

---

## 6. Adversarial Shell Classifier (`DOMAIN`)

`is_provably_readonly_shell_command` rejects:
- Multi-line input, NUL bytes (`\0`), redirections (`>`, `<`), pipes (`|`), chaining (`;`, `&`), backticks, command substitution (`$(`), and parameter expansion (`${`).
- Non-allowlisted binaries or unsafe flags (`--pre`, `--pre-glob`, `--exec`, `--open-files-in-pager`, `--ext-diff`, `--textconv`, `--output`, `-o` on non-grep tools, `--in-place`).

---

## 7. Empirical Verification Matrix (`20` Proof Tests)

All invariants are verified in [`src/core/meow_tests.rs`](../../src/core/meow_tests.rs) (`cargo test meow_tests`, 20/20 passed in `0.23s`; full `cargo test --lib`: 232/232 active tests passed):

| Proof Category | Test Functions | Verified Invariant |
| :--- | :--- | :--- |
| **Core MEOW Workloads** | `test_meow_four_independent_reads_and_in_order_assembly`, `test_meow_two_reads_plus_two_searches_concurrent`, `test_meow_diagnostic_plus_readonly_shell_command_concurrent`, `test_meow_mutation_plus_two_disjoint_reads_concurrent`, `test_meow_overlapping_mutations_strictly_serialized_and_ordered`, `test_meow_one_failed_plus_two_successes_in_order` | Full concurrency on disjoint jobs, strict serialization on conflicts, 1:1 request-order assembly |
| **Coalescing & Caching** | `test_meow_intra_batch_coalescing_16_reads_and_8_searches`, `test_meow_cross_task_single_flight_and_event_loop_unblocked`, `test_meow_byte_capped_cache_default_path_normalization_and_scoped_coalescer`, `test_meow_true_lru_promotion_and_dag_transitive_reduction` | 15/16 reads & 7/8 searches coalesced, byte-capped true LRU, path-scoped invalidation, minimal DAG edges |
| **Coherence & Isolation** | `test_meow_epoch_cache_coherence_rejects_stale_write_after_mutation`, `test_meow_single_flight_aba_guard_never_clobbers_newer_leader`, `test_meow_leader_cancel_isolation_follower_promotes_and_succeeds`, `test_meow_failed_mutation_still_invalidates_cache_and_bumps_epoch` | Zero stale cache poisoning, ABA immunity, follower promotion on leader cancel |
| **Safety & Streaming** | `test_meow_readonly_shell_adversarial_flags_and_subdir_cwd_serialization`, `test_meow_approval_gate_strictly_serialized_under_concurrent_batch`, `test_meow_declarative_batch_stop_on_error_and_coalesce_telemetry`, `test_meow_critical_path_priority_and_early_streaming_callback`, `test_meow_fast_search_cancellation_and_event_loop_responsiveness`, `test_meow_end_to_end_agent_engine_live_streaming_and_ordered_tool_results` | Adversarial flag blocking, `max_active == 1` approval gate, `stopOnError` barrier, live `AgentEngine::tick` streaming (`1..4`) |
