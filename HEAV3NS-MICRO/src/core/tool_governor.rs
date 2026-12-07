// [LAYER: CORE]
use crate::domain::types::runtime::ExecutionPosture;
use crate::domain::types::skill_types::GovernedOutput;
use crate::plumbing::hash_and_math::fnv1a_32;
use crate::plumbing::secret_redactor::DeterministicSecretRedactor;
use crate::plumbing::text_tokens::{canonical_tool_name, safe_utf8_prefix};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};
use tokio::sync::watch;

/// Recorded file fingerprint from `view_file` used to block blind overwrites and detect external disk edits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileReadStamp {
    pub byte_len: u64,
    pub fnv1a_hash: u32,
    pub full_read: bool,
    pub modified: Option<SystemTime>,
    pub recorded_at: Instant,
}

/// Tracks files inspected in the current session (`Codewhale FileReadTracker` staleness & read-before-write invariant).
#[derive(Debug, Default)]
pub struct FileReadTracker {
    stamps: HashMap<PathBuf, FileReadStamp>,
}

impl FileReadTracker {
    pub fn record_disk_file(&mut self, path: &Path, full_read: bool) {
        let key = normalize_tracker_key(path);
        if let Ok(bytes) = fs::read(&key) {
            let modified = fs::metadata(&key).ok().and_then(|m| m.modified().ok());
            let prev_full = self.stamps.get(&key).map(|s| s.full_read).unwrap_or(false);
            self.stamps.insert(
                key,
                FileReadStamp {
                    byte_len: bytes.len() as u64,
                    fnv1a_hash: fnv1a_32(&bytes),
                    full_read: full_read || prev_full,
                    modified,
                    recorded_at: Instant::now(),
                },
            );
        } else {
            self.stamps.remove(&key);
        }
    }

    pub fn remove_path(&mut self, path: &Path) {
        let key = normalize_tracker_key(path);
        self.stamps.remove(&key);
    }

    /// Validates that an existing file has not drifted on disk since it was last read, and in interactive
    /// postures (`Ask` / `AcceptEdits`) requires inspecting non-empty existing files before overwriting them.
    pub fn verify_before_mutation(
        &self,
        canonical_tool: &str,
        path: &Path,
        posture: ExecutionPosture,
    ) -> Result<(), String> {
        let is_file_edit = matches!(
            canonical_tool,
            "write_file"
                | "replace_file_content"
                | "multi_replace_file_content"
                | "edit_file_anchored"
                | "move_file"
                | "apply_unified_diff"
                | "delete_file"
        );
        if !is_file_edit {
            return Ok(());
        }
        let key = normalize_tracker_key(path);
        let Ok(disk_bytes) = fs::read(&key) else {
            // New file creation is always allowed
            return Ok(());
        };
        if let Some(stamp) = self.stamps.get(&key) {
            let current_hash = fnv1a_32(&disk_bytes);
            let current_len = disk_bytes.len() as u64;
            if current_hash != stamp.fnv1a_hash || current_len != stamp.byte_len {
                return Err(format!(
                    "Stale file conflict on '{}': file changed externally since last view_file (expected {:08x}/{}B, found {:08x}/{}B). Call view_file first to inspect external edits.",
                    path.display(),
                    stamp.fnv1a_hash,
                    stamp.byte_len,
                    current_hash,
                    current_len
                ));
            }
            return Ok(());
        }
        if !disk_bytes.is_empty()
            && matches!(
                posture,
                ExecutionPosture::Ask | ExecutionPosture::AcceptEdits
            )
        {
            return Err(format!(
                "Read-before-write guard: existing file '{}' ({} bytes) has not been read in this session. Call view_file first before modifying it.",
                path.display(),
                disk_bytes.len()
            ));
        }
        Ok(())
    }

    pub fn reset_stamps(&mut self) {
        self.stamps.clear();
    }

    pub fn is_disk_fresh(&self, path: &Path) -> bool {
        let key = normalize_tracker_key(path);
        let Some(stamp) = self.stamps.get(&key) else {
            return false;
        };
        let Ok(meta) = fs::metadata(&key) else {
            return false;
        };
        if meta.len() != stamp.byte_len || meta.modified().ok() != stamp.modified {
            return false;
        }
        if stamp.recorded_at.elapsed() >= Duration::from_secs(2) {
            return true;
        }
        let Ok(disk_bytes) = fs::read(&key) else {
            return false;
        };
        fnv1a_32(&disk_bytes) == stamp.fnv1a_hash && disk_bytes.len() as u64 == stamp.byte_len
    }
}

pub(crate) fn normalize_tracker_key(path: &Path) -> PathBuf {
    if let Ok(c) = fs::canonicalize(path) {
        return c;
    }
    let mut cur = path;
    let mut tail = Vec::new();
    while let (Some(parent), Some(name)) = (cur.parent(), cur.file_name()) {
        tail.push(name);
        if let Ok(mut c) = fs::canonicalize(parent) {
            for seg in tail.into_iter().rev() {
                c.push(seg);
            }
            return c;
        }
        cur = parent;
    }
    path.to_path_buf()
}

/// Maximum aggregate serialized byte budget retained by `ToolExecutionCache` (32 MiB).
pub const MAX_TOOL_CACHE_BYTES: usize = 32 * 1024 * 1024;
/// Maximum single entry size eligible for in-memory caching (2 MiB).
pub const MAX_TOOL_CACHE_ENTRY_BYTES: usize = 2 * 1024 * 1024;

/// Deterministic SHA-256 keyed in-memory read cache with epoch-guarded coherence, byte & count bounds, and path invalidation.
#[derive(Debug)]
pub struct ToolExecutionCache {
    entries: HashMap<String, (Vec<PathBuf>, Value, usize)>,
    order: VecDeque<String>,
    total_bytes: usize,
    pub max_bytes: usize,
    epoch: u64,
    pub hits: u64,
    pub misses: u64,
    pub stale_writes_rejected: u64,
}

impl Default for ToolExecutionCache {
    fn default() -> Self {
        Self {
            entries: HashMap::new(),
            order: VecDeque::new(),
            total_bytes: 0,
            max_bytes: MAX_TOOL_CACHE_BYTES,
            epoch: 0,
            hits: 0,
            misses: 0,
            stale_writes_rejected: 0,
        }
    }
}

impl ToolExecutionCache {
    pub fn is_cacheable(tool_name: &str) -> bool {
        matches!(
            canonical_tool_name(tool_name),
            "view_file"
                | "list_dir"
                | "file_info"
                | "find_files"
                | "grep_search"
                | "directory_tree"
                | "search_symbols"
        )
    }

    pub fn compute_key(tool_name: &str, args: &Map<String, Value>, cwd: &Path) -> String {
        let canonical = canonical_tool_name(tool_name);
        let mut hasher = Sha256::new();
        hasher.update(canonical.as_bytes());
        hasher.update(b":");
        hasher.update(cwd.to_string_lossy().as_bytes());
        hasher.update(b":");
        let strip_default_dot = matches!(
            canonical,
            "list_dir" | "find_files" | "grep_search" | "directory_tree" | "search_symbols"
        );
        if strip_default_dot
            && args
                .get("path")
                .and_then(Value::as_str)
                .is_some_and(|p| matches!(p.trim(), "" | "." | "./"))
        {
            let mut normalized = args.clone();
            normalized.remove("path");
            if let Ok(s) = serde_json::to_string(&normalized) {
                hasher.update(s.as_bytes());
            }
        } else if let Ok(s) = serde_json::to_string(args) {
            hasher.update(s.as_bytes());
        }
        format!("{:x}", hasher.finalize())
    }

    pub fn lookup(&mut self, key: &str) -> Option<Value> {
        if let Some((_, val, _)) = self.entries.get(key) {
            self.hits += 1;
            let cloned = val.clone();
            if let Some(pos) = self.order.iter().position(|k| k == key) {
                if let Some(k) = self.order.remove(pos) {
                    self.order.push_back(k);
                }
            }
            Some(cloned)
        } else {
            self.misses += 1;
            None
        }
    }

    pub fn total_bytes(&self) -> usize {
        self.total_bytes
    }

    pub fn current_epoch(&self) -> u64 {
        self.epoch
    }

    /// Monotonically advances the cache epoch without clearing unrelated entries.
    /// Called before a mutating tool begins so concurrent in-flight readers cannot poison the cache.
    pub fn bump_epoch(&mut self) {
        self.epoch = self.epoch.wrapping_add(1);
    }

    pub fn store(&mut self, key: String, paths: Vec<PathBuf>, value: Value) {
        let entry_bytes = serde_json::to_string(&value).map(|s| s.len()).unwrap_or(0);
        if entry_bytes > MAX_TOOL_CACHE_ENTRY_BYTES.min(self.max_bytes) {
            return;
        }
        if let Some((_, _, old_bytes)) = self.entries.remove(&key) {
            self.total_bytes = self.total_bytes.saturating_sub(old_bytes);
            self.order.retain(|k| k != &key);
        }
        while self.entries.len() >= 512
            || (self.total_bytes.saturating_add(entry_bytes) > self.max_bytes
                && !self.entries.is_empty())
        {
            if let Some(oldest) = self.order.pop_front() {
                if let Some((_, _, evicted_bytes)) = self.entries.remove(&oldest) {
                    self.total_bytes = self.total_bytes.saturating_sub(evicted_bytes);
                }
            } else {
                break;
            }
        }
        self.order.push_back(key.clone());
        self.total_bytes = self.total_bytes.saturating_add(entry_bytes);
        self.entries.insert(key, (paths, value, entry_bytes));
    }

    /// Inserts into the cache only if no mutation invalidation occurred since `expected_epoch`.
    /// Prevents stale in-flight reads from poisoning the cache after a concurrent write.
    pub fn store_if_epoch(
        &mut self,
        expected_epoch: u64,
        key: String,
        paths: Vec<PathBuf>,
        value: Value,
    ) -> bool {
        if self.epoch != expected_epoch {
            self.stale_writes_rejected += 1;
            return false;
        }
        self.store(key, paths, value);
        true
    }

    pub fn invalidate_paths(&mut self, mutated: &[PathBuf]) {
        self.epoch = self.epoch.wrapping_add(1);
        if mutated.is_empty() {
            self.entries.clear();
            self.order.clear();
            self.total_bytes = 0;
            return;
        }
        self.entries.retain(|_, (cached_paths, _, _)| {
            !cached_paths.is_empty()
                && !cached_paths.iter().any(|cp| {
                    mutated
                        .iter()
                        .any(|mp| cp == mp || cp.starts_with(mp) || mp.starts_with(cp))
                })
        });
        let entries = &self.entries;
        self.order.retain(|k| entries.contains_key(k));
        self.total_bytes = self.entries.values().map(|(_, _, b)| *b).sum();
    }

    pub extern "Rust" fn clear(&mut self) {
        self.epoch = self.epoch.wrapping_add(1);
        self.entries.clear();
        self.order.clear();
        self.total_bytes = 0;
    }
}

type FlightOutcome = Result<(Value, bool), String>;
type FlightEntry = (u64, Vec<PathBuf>, watch::Receiver<Option<FlightOutcome>>);
type FlightMap = HashMap<String, FlightEntry>;

/// Drop-safe, ABA-proof leader guard for an in-flight coalesced read/search execution.
pub struct SingleFlightGuard {
    key: String,
    flight_id: u64,
    tx: Option<watch::Sender<Option<FlightOutcome>>>,
    inflight: Arc<Mutex<FlightMap>>,
}

impl SingleFlightGuard {
    fn remove_if_owned(&self) {
        if let Ok(mut map) = self.inflight.lock() {
            if map.get(&self.key).map(|(id, _, _)| *id) == Some(self.flight_id) {
                map.remove(&self.key);
            }
        }
    }

    /// Removes this flight (if still the active owner) and broadcasts the outcome to all waiting followers.
    pub fn complete(mut self, outcome: FlightOutcome) {
        self.remove_if_owned();
        if let Some(tx) = self.tx.take() {
            let _ = tx.send(Some(outcome));
        }
    }
}

impl Drop for SingleFlightGuard {
    fn drop(&mut self) {
        if let Some(tx) = self.tx.take() {
            self.remove_if_owned();
            drop(tx);
        }
    }
}

/// Result of attempting to join an in-flight read/search request.
pub enum FlightSlot {
    Leader(SingleFlightGuard),
    Follower(watch::Receiver<Option<FlightOutcome>>),
}

/// Single-flight request coalescer that deduplicates concurrent identical read-only tool executions.
#[derive(Debug, Default)]
pub struct SingleFlightCoalescer {
    inflight: Arc<Mutex<FlightMap>>,
    next_flight_id: AtomicU64,
    leader_executions: AtomicU64,
    coalesced_hits: AtomicU64,
}

impl SingleFlightCoalescer {
    pub fn acquire(&self, key: &str) -> FlightSlot {
        self.acquire_with_paths(key, Vec::new())
    }

    pub fn acquire_with_paths(&self, key: &str, resources: Vec<PathBuf>) -> FlightSlot {
        let mut map = self.inflight.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, _, rx)) = map.get(key) {
            self.coalesced_hits.fetch_add(1, Ordering::Relaxed);
            return FlightSlot::Follower(rx.clone());
        }
        let flight_id = self.next_flight_id.fetch_add(1, Ordering::Relaxed) + 1;
        let (tx, rx) = watch::channel(None);
        map.insert(key.to_string(), (flight_id, resources, rx));
        self.leader_executions.fetch_add(1, Ordering::Relaxed);
        FlightSlot::Leader(SingleFlightGuard {
            key: key.to_string(),
            flight_id,
            tx: Some(tx),
            inflight: Arc::clone(&self.inflight),
        })
    }

    /// Detaches all currently tracked in-flight keys.
    pub fn invalidate_all(&self) {
        if let Ok(mut map) = self.inflight.lock() {
            map.clear();
        }
    }

    /// Detaches only in-flight keys whose resources are empty (workspace-wide) or overlap `mutated`,
    /// preserving coalescing for disjoint concurrent reads/searches.
    pub fn invalidate_paths(&self, mutated: &[PathBuf]) {
        if let Ok(mut map) = self.inflight.lock() {
            if mutated.is_empty() {
                map.clear();
                return;
            }
            map.retain(|_, (_, flight_paths, _)| {
                !flight_paths.is_empty()
                    && !flight_paths.iter().any(|fp| {
                        mutated
                            .iter()
                            .any(|mp| fp == mp || fp.starts_with(mp) || mp.starts_with(fp))
                    })
            });
        }
    }

    pub fn stats(&self) -> (u64, u64) {
        (
            self.leader_executions.load(Ordering::Relaxed),
            self.coalesced_hits.load(Ordering::Relaxed),
        )
    }

    pub fn reset_stats(&self) {
        self.leader_executions.store(0, Ordering::Relaxed);
        self.coalesced_hits.store(0, Ordering::Relaxed);
    }
}

/// Clamps oversized tool outputs to head+tail previews, redacts secrets, and retains full outputs in an in-memory spill vault.
#[derive(Debug, Default)]
pub struct ToolOutputGovernor {
    spills: BTreeMap<String, Vec<String>>,
    spill_order: VecDeque<String>,
    pub max_chars: usize,
    pub max_lines: usize,
    seq: u64,
}

impl ToolOutputGovernor {
    pub const fn new() -> Self {
        Self {
            spills: BTreeMap::new(),
            spill_order: VecDeque::new(),
            max_chars: 16_000,
            max_lines: 250,
            seq: 0,
        }
    }

    pub fn govern(&mut self, output: &Value) -> GovernedOutput {
        let raw_unredacted = match output {
            Value::String(s) => s.clone(),
            other => serde_json::to_string(other).unwrap_or_default(),
        };
        let raw = DeterministicSecretRedactor::redact(&raw_unredacted);
        let lines: Vec<&str> = raw.lines().collect();
        if raw.len() <= self.max_chars && lines.len() <= self.max_lines {
            return GovernedOutput {
                output_text: raw,
                was_truncated: false,
                spill_id: None,
            };
        }
        self.seq += 1;
        let spill_id = format!("spill_{}", self.seq);
        let owned_lines: Vec<String> = lines.iter().map(|s| (*s).to_string()).collect();
        while self.spills.len() >= 64 {
            if let Some(oldest_id) = self.spill_order.pop_front() {
                self.spills.remove(&oldest_id);
            } else {
                break;
            }
        }
        self.spill_order.push_back(spill_id.clone());
        self.spills.insert(spill_id.clone(), owned_lines);

        if lines.len() <= 1 && raw.len() > self.max_chars {
            let notice = format!("\n... [output truncated; call retrieve_spill_content with spillId '{spill_id}'] ...");
            let prefix = safe_utf8_prefix(&raw, self.max_chars.saturating_sub(notice.len()));
            return GovernedOutput {
                output_text: format!("{prefix}{notice}"),
                was_truncated: true,
                spill_id: Some(spill_id),
            };
        }

        let head_count = (self.max_lines / 2).max(20).min(lines.len());
        let tail_count = (self.max_lines / 4)
            .max(10)
            .min(lines.len().saturating_sub(head_count));
        let notice = format!("... [output truncated; call retrieve_spill_content with spillId '{spill_id}' to inspect more] ...");
        let mut preview = Vec::with_capacity(head_count + tail_count + 1);
        preview.extend_from_slice(&lines[..head_count]);
        preview.push(notice.as_str());
        if tail_count > 0 {
            preview.extend_from_slice(&lines[lines.len() - tail_count..]);
        }
        let mut joined = preview.join("\n");
        if joined.len() > self.max_chars {
            let keep = self.max_chars.saturating_sub(notice.len() + 1);
            let prefix = safe_utf8_prefix(&joined, keep);
            joined = if prefix.is_empty() {
                safe_utf8_prefix(&notice, self.max_chars).to_string()
            } else {
                format!("{prefix}\n{notice}")
            };
        }
        GovernedOutput {
            output_text: joined,
            was_truncated: true,
            spill_id: Some(spill_id),
        }
    }

    pub fn retrieve_spill(
        &self,
        spill_id: &str,
        start_line: usize,
        end_line: Option<usize>,
    ) -> Option<Value> {
        let lines = self.spills.get(spill_id)?;
        let total = lines.len();
        let start = start_line.max(1);
        let end = end_line.unwrap_or(start.saturating_add(150)).min(total);
        let slice = if start <= total && start <= end && total > 0 {
            lines[start - 1..end].join("\n")
        } else {
            String::new()
        };
        Some(json!({
            "found": true,
            "spillId": spill_id,
            "startLine": start,
            "endLine": end,
            "totalLines": total,
            "content": slice
        }))
    }

    pub extern "Rust" fn clear(&mut self) {
        self.spills.clear();
        self.spill_order.clear();
    }
}

/// Detects repetitive identical tool call loops within a turn (enforcing a hard ceiling even in autonomous/read-only mode).
#[derive(Debug)]
pub struct ToolLoopBreaker {
    recent_fingerprints: VecDeque<String>,
    pub max_identical_calls: usize,
}

impl Default for ToolLoopBreaker {
    fn default() -> Self {
        Self {
            recent_fingerprints: VecDeque::with_capacity(16),
            max_identical_calls: 3,
        }
    }
}

impl ToolLoopBreaker {
    pub extern "Rust" fn reset(&mut self) {
        self.recent_fingerprints.clear();
    }

    pub fn record_and_check(
        &mut self,
        tool_name: &str,
        args: &Map<String, Value>,
        soft_mode: bool,
    ) -> Result<(), String> {
        let fp = format!(
            "{}:{}",
            canonical_tool_name(tool_name),
            serde_json::to_string(args).unwrap_or_default()
        );
        if self.recent_fingerprints.len() >= 16 {
            self.recent_fingerprints.pop_front();
        }
        self.recent_fingerprints.push_back(fp.clone());
        let identical = self
            .recent_fingerprints
            .iter()
            .filter(|&x| x == &fp)
            .count();
        let consecutive_tail = self
            .recent_fingerprints
            .iter()
            .rev()
            .take_while(|&x| x == &fp)
            .count();
        let hard_ceiling = (self.max_identical_calls + 1).max(4);
        if (!soft_mode && identical >= self.max_identical_calls)
            || consecutive_tail >= hard_ceiling
            || identical >= hard_ceiling + 1
        {
            return Err(format!(
                "Loop breaker triggered: tool '{tool_name}' called {identical} times ({consecutive_tail} consecutive) with identical arguments"
            ));
        }
        Ok(())
    }
}
