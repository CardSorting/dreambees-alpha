// [LAYER: DOMAIN]
//! Domain Interface contract for the JoyRide bounded execution cache.
//! Core and UI depend on this abstraction. 0% I/O invariant strictly enforced.

use crate::domain::joyride::{JoyRideEntry, JoyRideExplanation, JoyRideKind, JoyRideStats};

/// Formal trait contract for the JoyRide bounded execution cache.
pub trait IJoyRideCache: Send + Sync {
    /// Retrieves a cached string value if present, valid, and not stale or expired.
    fn get(&mut self, key: &str) -> Option<String>;

    /// Stores a string value under a specific kind tier, enforcing admission control.
    fn put(
        &mut self,
        key: &str,
        kind: JoyRideKind,
        value: String,
        ttl_seconds: Option<u64>,
        scope: Option<&str>,
        owner_task_id: Option<&str>,
    ) -> Result<(), String>;

    /// Stores a string value with categorization tags, enforcing admission control.
    #[allow(clippy::too_many_arguments)]
    fn put_with_tags(
        &mut self,
        key: &str,
        kind: JoyRideKind,
        value: String,
        ttl_seconds: Option<u64>,
        scope: Option<&str>,
        owner_task_id: Option<&str>,
        tags: Vec<String>,
    ) -> Result<(), String>;

    /// Checks if a non-stale, non-expired entry exists for the given key.
    fn has(&self, key: &str) -> bool;

    /// Inspects an entry's metadata without modifying hit metrics.
    fn inspect(&self, key: &str) -> Option<JoyRideEntry>;

    /// Explains the provenance, validity, and eviction readiness of an entry.
    fn explain(&self, key: &str) -> Option<JoyRideExplanation>;

    /// Invalidates a specific entry by key. Returns true if present.
    fn invalidate(&mut self, key: &str) -> bool;

    /// Invalidates all entries matching a key prefix. Returns count evicted.
    fn invalidate_prefix(&mut self, prefix: &str) -> usize;

    /// Invalidates all entries containing the specified tag. Returns count evicted.
    fn invalidate_tag(&mut self, tag: &str) -> usize;

    /// Invalidates all entries within a given scope. Returns count evicted.
    fn invalidate_scope(&mut self, scope: &str) -> usize;

    /// Lists active cache keys, optionally filtered by prefix.
    fn keys(&self, prefix: Option<&str>) -> Vec<String>;

    /// Flushes all entries associated with a specific task ID.
    fn flush_task(&mut self, task_id: &str) -> usize;

    /// Invalidates all entries belonging to a given cache tier. Returns count evicted.
    fn invalidate_kind(&mut self, kind: JoyRideKind) -> usize;

    /// Marks an entry as stale without deleting it immediately.
    fn mark_stale(&mut self, key: &str) -> bool;

    /// Scans and evicts all expired entries according to their TTL. Returns count evicted.
    fn purge_expired(&mut self) -> usize;

    /// Advances the workspace/content generation counter, invalidating drift-sensitive tiers.
    fn advance_generation(&mut self) -> u64;

    /// Handles memory pressure by evicting expired entries, then low-priority tiers, then LRU.
    fn handle_memory_pressure(&mut self, target_bytes: Option<usize>) -> usize;

    /// Returns the current telemetry metrics and hit ratio.
    fn stats(&self) -> JoyRideStats;

    /// Completely purges the cache.
    fn clear(&mut self);
}
