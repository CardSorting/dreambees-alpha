// [LAYER: CORE]
//! JoyRide Bounded High-Throughput Execution Cache Engine.
//! Self-invalidating, secret-safe, generational in-memory cache for agentic loops and runtime hot paths.
//! Never imports UI.

use std::collections::HashMap;

use crate::domain::interfaces::IJoyRideCache;
use crate::domain::joyride::{
    AdmissionPolicy, JoyRideEntry, JoyRideExplanation, JoyRideKind, JoyRideStats,
};
use crate::plumbing::time::{format_iso8601, now_utc};

/// Bounded, production-grade in-memory execution cache.
pub struct JoyRideCache {
    entries: HashMap<String, JoyRideEntry>,
    stats: JoyRideStats,
    max_total_bytes: usize,
    current_generation: u64,
}

impl JoyRideCache {
    /// Creates a new JoyRideCache with a default 16MB total memory budget.
    pub fn new() -> Self {
        Self::with_capacity_bytes(16 * 1024 * 1024)
    }

    /// Creates a new JoyRideCache with an explicit total memory cap.
    pub fn with_capacity_bytes(max_bytes: usize) -> Self {
        Self {
            entries: HashMap::new(),
            stats: JoyRideStats::default(),
            max_total_bytes: max_bytes,
            current_generation: 1,
        }
    }

    /// Evaluates kind-specific capacity and evicts oldest items in that tier if over quota.
    fn enforce_kind_budget(&mut self, kind: JoyRideKind) {
        let kind_bytes: usize = self
            .entries
            .values()
            .filter(|e| e.kind == kind)
            .map(|e| e.estimated_bytes)
            .sum();

        if kind_bytes > kind.max_kind_bytes() {
            let now_secs = now_utc().timestamp() as u64;
            // Find entries of this kind, sort by eviction_score ascending (lowest score evicted first)
            let mut candidates: Vec<(String, f64)> = self
                .entries
                .iter()
                .filter(|(_, e)| e.kind == kind)
                .map(|(k, e)| (k.clone(), e.eviction_score(now_secs)))
                .collect();

            candidates.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));

            let mut freed = 0;
            let target_eviction = kind_bytes.saturating_sub(kind.max_kind_bytes());
            for (key, _) in candidates {
                if freed >= target_eviction {
                    break;
                }
                if let Some(removed) = self.entries.remove(&key) {
                    freed += removed.estimated_bytes;
                    self.stats.total_bytes = self
                        .stats
                        .total_bytes
                        .saturating_sub(removed.estimated_bytes);
                    self.stats.evictions += 1;
                }
            }
        }
    }

    /// Enforces total memory cap across all kinds.
    fn enforce_total_budget(&mut self) {
        if self.stats.total_bytes > self.max_total_bytes {
            self.handle_memory_pressure(Some(self.max_total_bytes));
        }
    }
}

impl Default for JoyRideCache {
    fn default() -> Self {
        Self::new()
    }
}

impl IJoyRideCache for JoyRideCache {
    fn get(&mut self, key: &str) -> Option<String> {
        let now = now_utc();
        let now_secs = now.timestamp() as u64;
        let now_iso = format_iso8601(&now);

        // Check if entry exists
        if let Some(entry) = self.entries.get_mut(key) {
            // Check stale flag
            if entry.is_stale {
                self.stats.misses += 1;
                self.stats.recalculate_ratio();
                return None;
            }

            // Check TTL expiration
            if entry.is_expired(now_secs) {
                entry.mark_stale();
                self.stats.invalidations += 1;
                self.stats.misses += 1;
                self.stats.recalculate_ratio();
                return None;
            }

            // Check generational drift for workspace index
            if entry.kind == JoyRideKind::WorkspaceIndex
                && entry.generation < self.current_generation
            {
                entry.mark_stale();
                self.stats.invalidations += 1;
                self.stats.misses += 1;
                self.stats.recalculate_ratio();
                return None;
            }

            entry.touch(&now_iso);
            self.stats.hits += 1;
            self.stats.recalculate_ratio();
            Some(entry.value.clone())
        } else {
            self.stats.misses += 1;
            self.stats.recalculate_ratio();
            None
        }
    }

    fn put(
        &mut self,
        key: &str,
        kind: JoyRideKind,
        value: String,
        ttl_seconds: Option<u64>,
        scope: Option<&str>,
        owner_task_id: Option<&str>,
    ) -> Result<(), String> {
        self.put_with_tags(
            key,
            kind,
            value,
            ttl_seconds,
            scope,
            owner_task_id,
            Vec::new(),
        )
    }

    fn put_with_tags(
        &mut self,
        key: &str,
        kind: JoyRideKind,
        value: String,
        ttl_seconds: Option<u64>,
        scope: Option<&str>,
        owner_task_id: Option<&str>,
        tags: Vec<String>,
    ) -> Result<(), String> {
        // 1. Full Admission Control Filter (payload, scope, owner, and tags)
        AdmissionPolicy::check_admission_full(key, kind, &value, scope, owner_task_id, &tags)?;

        let now = now_utc();
        let now_secs = now.timestamp() as u64;
        let now_iso = format_iso8601(&now);
        let entry = JoyRideEntry::new_with_tags(
            key,
            kind,
            value,
            scope.unwrap_or("global"),
            owner_task_id.map(|s| s.to_string()),
            now_iso,
            now_secs,
            ttl_seconds,
            self.current_generation,
            tags,
        );

        let entry_bytes = entry.estimated_bytes;

        // If key already existed, subtract old size
        if let Some(old) = self.entries.insert(key.to_string(), entry) {
            self.stats.total_bytes = self.stats.total_bytes.saturating_sub(old.estimated_bytes);
        }

        self.stats.total_bytes += entry_bytes;
        self.stats.total_entries = self.entries.len();
        self.stats.current_generation = self.current_generation;

        // 2. Budget Enforcement
        self.enforce_kind_budget(kind);
        self.enforce_total_budget();

        self.stats.total_entries = self.entries.len();
        Ok(())
    }

    fn has(&self, key: &str) -> bool {
        let now_secs = now_utc().timestamp() as u64;
        if let Some(entry) = self.entries.get(key) {
            if entry.is_stale {
                return false;
            }
            if entry.is_expired(now_secs) {
                return false;
            }
            if entry.kind == JoyRideKind::WorkspaceIndex
                && entry.generation < self.current_generation
            {
                return false;
            }
            true
        } else {
            false
        }
    }

    fn inspect(&self, key: &str) -> Option<JoyRideEntry> {
        self.entries.get(key).cloned()
    }

    fn explain(&self, key: &str) -> Option<JoyRideExplanation> {
        let now_secs = now_utc().timestamp() as u64;
        let entry = self.entries.get(key)?;
        let expired = entry.is_expired(now_secs);
        let gen_stale =
            entry.kind == JoyRideKind::WorkspaceIndex && entry.generation < self.current_generation;
        let reusable = !entry.is_stale && !expired && !gen_stale;

        let mut invalidation_reasons = Vec::new();
        if entry.is_stale {
            invalidation_reasons.push("Marked stale by cache operation or drift".to_string());
        }
        if expired {
            invalidation_reasons.push(format!(
                "TTL expired ({}s elapsed, max {}s)",
                now_secs.saturating_sub(entry.created_at_epoch),
                entry.ttl_seconds
            ));
        }
        if gen_stale {
            invalidation_reasons.push(format!(
                "Workspace generation mismatch (entry gen: {}, current: {})",
                entry.generation, self.current_generation
            ));
        }

        Some(JoyRideExplanation {
            key: entry.key.clone(),
            kind: entry.kind,
            scope: entry.scope.clone(),
            tags: entry.tags.clone(),
            owner_task_id: entry.owner_task_id.clone(),
            created_at: entry.created_at.clone(),
            ttl_seconds: entry.ttl_seconds,
            remaining_ttl_seconds: entry.time_to_live_remaining(now_secs),
            is_expired: expired,
            is_stale: entry.is_stale,
            generation: entry.generation,
            current_generation: self.current_generation,
            estimated_bytes: entry.estimated_bytes,
            formatted_size: entry.format_size(),
            eviction_priority: entry.kind.eviction_priority(),
            eviction_score: entry.eviction_score(now_secs),
            access_count: entry.access_count,
            reusable,
            invalidation_reasons,
        })
    }

    fn invalidate(&mut self, key: &str) -> bool {
        if let Some(removed) = self.entries.remove(key) {
            self.stats.total_bytes = self
                .stats
                .total_bytes
                .saturating_sub(removed.estimated_bytes);
            self.stats.total_entries = self.entries.len();
            self.stats.invalidations += 1;
            true
        } else {
            false
        }
    }

    fn invalidate_prefix(&mut self, prefix: &str) -> usize {
        let keys_to_remove: Vec<String> = self
            .entries
            .keys()
            .filter(|k| k.starts_with(prefix))
            .cloned()
            .collect();

        let count = keys_to_remove.len();
        for k in keys_to_remove {
            if let Some(removed) = self.entries.remove(&k) {
                self.stats.total_bytes = self
                    .stats
                    .total_bytes
                    .saturating_sub(removed.estimated_bytes);
                self.stats.invalidations += 1;
            }
        }
        self.stats.total_entries = self.entries.len();
        count
    }

    fn invalidate_tag(&mut self, tag: &str) -> usize {
        let keys_to_remove: Vec<String> = self
            .entries
            .iter()
            .filter(|(_, e)| e.matches_tag(tag))
            .map(|(k, _)| k.clone())
            .collect();

        let count = keys_to_remove.len();
        for k in keys_to_remove {
            if let Some(removed) = self.entries.remove(&k) {
                self.stats.total_bytes = self
                    .stats
                    .total_bytes
                    .saturating_sub(removed.estimated_bytes);
                self.stats.invalidations += 1;
            }
        }
        self.stats.total_entries = self.entries.len();
        count
    }

    fn invalidate_scope(&mut self, scope: &str) -> usize {
        let keys_to_remove: Vec<String> = self
            .entries
            .iter()
            .filter(|(_, e)| e.scope == scope)
            .map(|(k, _)| k.clone())
            .collect();

        let count = keys_to_remove.len();
        for k in keys_to_remove {
            if let Some(removed) = self.entries.remove(&k) {
                self.stats.total_bytes = self
                    .stats
                    .total_bytes
                    .saturating_sub(removed.estimated_bytes);
                self.stats.invalidations += 1;
            }
        }
        self.stats.total_entries = self.entries.len();
        count
    }

    fn keys(&self, prefix: Option<&str>) -> Vec<String> {
        self.entries
            .keys()
            .filter(|k| match prefix {
                Some(p) => k.starts_with(p),
                None => true,
            })
            .cloned()
            .collect()
    }

    fn flush_task(&mut self, task_id: &str) -> usize {
        let task_keys: Vec<String> = self
            .entries
            .iter()
            .filter(|(_, e)| e.owner_task_id.as_deref() == Some(task_id))
            .map(|(k, _)| k.clone())
            .collect();

        let count = task_keys.len();
        for k in task_keys {
            if let Some(removed) = self.entries.remove(&k) {
                self.stats.total_bytes = self
                    .stats
                    .total_bytes
                    .saturating_sub(removed.estimated_bytes);
                self.stats.invalidations += 1;
            }
        }
        self.stats.total_entries = self.entries.len();
        count
    }

    fn invalidate_kind(&mut self, kind: JoyRideKind) -> usize {
        let keys_to_remove: Vec<String> = self
            .entries
            .iter()
            .filter(|(_, e)| e.kind == kind)
            .map(|(k, _)| k.clone())
            .collect();

        let count = keys_to_remove.len();
        for k in keys_to_remove {
            if let Some(removed) = self.entries.remove(&k) {
                self.stats.total_bytes = self
                    .stats
                    .total_bytes
                    .saturating_sub(removed.estimated_bytes);
                self.stats.invalidations += 1;
            }
        }
        self.stats.total_entries = self.entries.len();
        count
    }

    fn mark_stale(&mut self, key: &str) -> bool {
        if let Some(entry) = self.entries.get_mut(key) {
            entry.mark_stale();
            true
        } else {
            false
        }
    }

    fn purge_expired(&mut self) -> usize {
        let now_secs = now_utc().timestamp() as u64;
        let expired_keys: Vec<String> = self
            .entries
            .iter()
            .filter(|(_, e)| e.is_expired(now_secs) || e.is_stale)
            .map(|(k, _)| k.clone())
            .collect();

        let count = expired_keys.len();
        for k in expired_keys {
            if let Some(removed) = self.entries.remove(&k) {
                self.stats.total_bytes = self
                    .stats
                    .total_bytes
                    .saturating_sub(removed.estimated_bytes);
                self.stats.invalidations += 1;
            }
        }
        self.stats.total_entries = self.entries.len();
        count
    }

    fn advance_generation(&mut self) -> u64 {
        self.current_generation += 1;
        self.stats.current_generation = self.current_generation;
        self.current_generation
    }

    fn handle_memory_pressure(&mut self, target_bytes: Option<usize>) -> usize {
        let target = target_bytes.unwrap_or(self.max_total_bytes / 2);
        let mut evicted = self.purge_expired();
        if self.stats.total_bytes <= target {
            return evicted;
        }

        let now_secs = now_utc().timestamp() as u64;

        // Evict in order of kind priority (1 = HotExecution, 2 = ScratchArtifact, ... 5 = WorkspaceIndex)
        for priority in 1..=5 {
            if self.stats.total_bytes <= target {
                break;
            }

            let mut candidates: Vec<(String, f64, usize)> = self
                .entries
                .iter()
                .filter(|(_, e)| e.kind.eviction_priority() == priority)
                .map(|(k, e)| (k.clone(), e.eviction_score(now_secs), e.estimated_bytes))
                .collect();

            // Sort by TinyLFU eviction score ascending (lowest score evicted first)
            candidates.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));

            for (key, _, bytes) in candidates {
                if self.stats.total_bytes <= target {
                    break;
                }
                if self.entries.remove(&key).is_some() {
                    self.stats.total_bytes = self.stats.total_bytes.saturating_sub(bytes);
                    self.stats.pressure_drops += 1;
                    evicted += 1;
                }
            }
        }

        self.stats.total_entries = self.entries.len();
        evicted
    }

    fn stats(&self) -> JoyRideStats {
        let mut s = self.stats.clone();
        s.total_entries = self.entries.len();
        s.current_generation = self.current_generation;
        s.recalculate_ratio();

        let mut entries_by_kind = HashMap::new();
        let mut bytes_by_kind = HashMap::new();
        for entry in self.entries.values() {
            let k_str = entry.kind.as_str().to_string();
            *entries_by_kind.entry(k_str.clone()).or_insert(0) += 1;
            *bytes_by_kind.entry(k_str).or_insert(0) += entry.estimated_bytes;
        }
        s.entries_by_kind = entries_by_kind;
        s.bytes_by_kind = bytes_by_kind;
        s
    }

    fn clear(&mut self) {
        self.entries.clear();
        self.stats.total_entries = 0;
        self.stats.total_bytes = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_joyride_cache_get_put_hit_ratio() {
        let mut cache = JoyRideCache::new();

        // Initial miss
        assert_eq!(cache.get("key1"), None);
        assert_eq!(cache.stats().misses, 1);
        assert_eq!(cache.stats().hit_ratio, 0.0);

        // Put and Hit
        cache
            .put(
                "key1",
                JoyRideKind::HotExecution,
                "value1".to_string(),
                None,
                None,
                None,
            )
            .unwrap();

        assert_eq!(cache.get("key1"), Some("value1".to_string()));
        let st = cache.stats();
        assert_eq!(st.hits, 1);
        assert_eq!(st.misses, 1);
        assert!((st.hit_ratio - 0.5).abs() < 0.001);
    }

    #[test]
    fn test_joyride_cache_generational_invalidation() {
        let mut cache = JoyRideCache::new();

        cache
            .put(
                "meta1",
                JoyRideKind::WorkspaceIndex,
                "cached-slug-list".to_string(),
                None,
                None,
                None,
            )
            .unwrap();

        assert!(cache.get("meta1").is_some());

        // Advance workspace generation (e.g. on new post published)
        cache.advance_generation();

        // WorkspaceIndex from old generation must be marked stale on read
        assert_eq!(cache.get("meta1"), None);
    }

    #[test]
    fn test_joyride_memory_pressure_evicts_lowest_priority_first() {
        let mut cache = JoyRideCache::with_capacity_bytes(5000);

        // HotExecution (priority 1)
        cache
            .put(
                "hot1",
                JoyRideKind::HotExecution,
                "hot-data".to_string(),
                None,
                None,
                None,
            )
            .unwrap();

        // WorkspaceIndex (priority 5)
        cache
            .put(
                "idx1",
                JoyRideKind::WorkspaceIndex,
                "index-data".to_string(),
                None,
                None,
                None,
            )
            .unwrap();

        // Trigger memory pressure with target 0 bytes
        let evicted = cache.handle_memory_pressure(Some(0));
        assert!(evicted >= 2);
        assert_eq!(cache.stats().total_entries, 0);
    }

    #[test]
    fn test_joyride_ttl_expiration_and_purge() {
        let mut cache = JoyRideCache::new();

        // Put an entry with 0 TTL (expires immediately)
        cache
            .put(
                "fast-expire",
                JoyRideKind::HotExecution,
                "data".to_string(),
                Some(0),
                None,
                None,
            )
            .unwrap();

        // has should be false
        assert!(!cache.has("fast-expire"));

        // get should return None and mark stale
        assert_eq!(cache.get("fast-expire"), None);

        // explain should show expired and not reusable
        let expl = cache.explain("fast-expire").unwrap();
        assert!(expl.is_expired);
        assert!(!expl.reusable);

        // purge_expired cleans it up
        let purged = cache.purge_expired();
        assert_eq!(purged, 1);
        assert_eq!(cache.stats().total_entries, 0);
    }

    #[test]
    fn test_joyride_flush_task() {
        let mut cache = JoyRideCache::new();

        cache
            .put(
                "task-artifact-1",
                JoyRideKind::TaskLocal,
                "art1".to_string(),
                None,
                Some("session-1"),
                Some("task-42"),
            )
            .unwrap();

        cache
            .put(
                "task-artifact-2",
                JoyRideKind::TaskLocal,
                "art2".to_string(),
                None,
                Some("session-1"),
                Some("task-42"),
            )
            .unwrap();

        cache
            .put(
                "global-artifact",
                JoyRideKind::ScratchArtifact,
                "art3".to_string(),
                None,
                Some("session-1"),
                None,
            )
            .unwrap();

        assert_eq!(cache.flush_task("task-42"), 2);
        assert_eq!(cache.get("task-artifact-1"), None);
        assert_eq!(cache.get("task-artifact-2"), None);
        assert!(cache.get("global-artifact").is_some());
    }
}
