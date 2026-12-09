// [LAYER: CORE]
//! Generation-stamped amortized O(1) epoch-coherent LRU cache and panic-safe async single-flight
//! coalescer for Dreambees Alpha's storefront, lookup, multimodal ACI, eval, and media pipelines.

use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use parking_lot::Mutex;
use tokio::sync::broadcast;

struct CacheEntry<V> {
    value: V,
    bytes: usize,
    epoch: u64,
    generation: u64,
}

struct LruInner<V> {
    map: HashMap<String, CacheEntry<V>>,
    order: VecDeque<(String, u64)>,
    total_bytes: usize,
    next_gen: u64,
    hits: u64,
    misses: u64,
}

/// Amortized O(1) generation-stamped, byte- and entry-bounded LRU cache with O(1) epoch coherence.
pub struct EpochBoundedLru<V> {
    max_entries: usize,
    max_bytes: usize,
    inner: Mutex<LruInner<V>>,
}

impl<V: Clone> EpochBoundedLru<V> {
    pub fn new(max_entries: usize, max_bytes: usize) -> Self {
        Self {
            max_entries: max_entries.max(1),
            max_bytes: max_bytes.max(1024),
            inner: Mutex::new(LruInner {
                map: HashMap::new(),
                order: VecDeque::new(),
                total_bytes: 0,
                next_gen: 1,
                hits: 0,
                misses: 0,
            }),
        }
    }

    pub fn get(&self, key: &str, current_epoch: u64) -> Option<V> {
        let mut guard = self.inner.lock();
        let next_gen = guard.next_gen;
        let result = if let Some(entry) = guard.map.get_mut(key) {
            if entry.epoch == current_epoch {
                entry.generation = next_gen;
                Some(entry.value.clone())
            } else {
                None
            }
        } else {
            None
        };
        if let Some(val) = result {
            guard.next_gen = next_gen.saturating_add(1);
            guard.order.push_back((key.to_string(), next_gen));
            guard.hits = guard.hits.saturating_add(1);
            Self::maybe_compact_order(&mut guard, self.max_entries);
            Some(val)
        } else {
            if let Some(stale) = guard.map.remove(key) {
                guard.total_bytes = guard.total_bytes.saturating_sub(stale.bytes);
            }
            guard.misses = guard.misses.saturating_add(1);
            None
        }
    }

    pub fn insert(&self, key: String, value: V, bytes: usize, epoch: u64) {
        if bytes > self.max_bytes {
            return;
        }
        let mut guard = self.inner.lock();
        if let Some(old) = guard.map.remove(&key) {
            guard.total_bytes = guard.total_bytes.saturating_sub(old.bytes);
        }
        while (guard.map.len() >= self.max_entries
            || guard.total_bytes.saturating_add(bytes) > self.max_bytes)
            && !guard.order.is_empty()
        {
            let Some((victim_key, victim_gen)) = guard.order.pop_front() else {
                break;
            };
            let is_live = guard
                .map
                .get(&victim_key)
                .map(|e| e.generation == victim_gen)
                .unwrap_or(false);
            if is_live {
                if let Some(removed) = guard.map.remove(&victim_key) {
                    guard.total_bytes = guard.total_bytes.saturating_sub(removed.bytes);
                }
            }
        }
        let gen = guard.next_gen;
        guard.next_gen = gen.saturating_add(1);
        guard.total_bytes = guard.total_bytes.saturating_add(bytes);
        guard.map.insert(
            key.clone(),
            CacheEntry {
                value,
                bytes,
                epoch,
                generation: gen,
            },
        );
        guard.order.push_back((key, gen));
        Self::maybe_compact_order(&mut guard, self.max_entries);
    }

    fn maybe_compact_order(guard: &mut LruInner<V>, max_entries: usize) {
        let cap = max_entries.saturating_mul(4).max(64);
        if guard.order.len() <= cap {
            return;
        }
        let map = &guard.map;
        guard
            .order
            .retain(|(k, g)| map.get(k).map(|e| e.generation == *g).unwrap_or(false));
    }

    pub fn stats(&self) -> (usize, usize, u64, u64) {
        let guard = self.inner.lock();
        (guard.map.len(), guard.total_bytes, guard.hits, guard.misses)
    }
}

/// Panic-safe async single-flight coalescer collapsing concurrent identical cold misses into 1 run.
pub struct AsyncSingleFlight<V> {
    inflight: Arc<Mutex<HashMap<String, broadcast::Sender<V>>>>,
    coalesced: AtomicU64,
}

impl<V: Clone + Send + 'static> Default for AsyncSingleFlight<V> {
    fn default() -> Self {
        Self::new()
    }
}

impl<V: Clone + Send + 'static> AsyncSingleFlight<V> {
    pub fn new() -> Self {
        Self {
            inflight: Arc::new(Mutex::new(HashMap::new())),
            coalesced: AtomicU64::new(0),
        }
    }

    /// Executes `work` once for `key`, sharing the outcome with concurrent followers.
    /// Returns `(value, was_coalesced)`.
    pub async fn execute<F, Fut>(&self, key: String, work: F) -> (V, bool)
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = V>,
    {
        let existing_rx = {
            let mut guard = self.inflight.lock();
            if let Some(tx) = guard.get(&key) {
                Some(tx.subscribe())
            } else {
                let (tx, _rx) = broadcast::channel(1);
                guard.insert(key.clone(), tx);
                None
            }
        };

        if let Some(mut rx) = existing_rx {
            self.coalesced.fetch_add(1, Ordering::Relaxed);
            if let Ok(val) = rx.recv().await {
                return (val, true);
            }
            // Leader dropped/panicked before sending: fall back cleanly to computing locally.
            return (work().await, false);
        }

        struct FlightCleanup<T> {
            key: String,
            map: Arc<Mutex<HashMap<String, broadcast::Sender<T>>>>,
        }
        impl<T> Drop for FlightCleanup<T> {
            fn drop(&mut self) {
                self.map.lock().remove(&self.key);
            }
        }

        let _cleanup = FlightCleanup {
            key: key.clone(),
            map: Arc::clone(&self.inflight),
        };
        let value = work().await;
        if let Some(tx) = self.inflight.lock().remove(&key) {
            let _ = tx.send(value.clone());
        }
        (value, false)
    }

    pub fn coalesced_total(&self) -> u64 {
        self.coalesced.load(Ordering::Relaxed)
    }
}

/// Stat-verified immutable generated PNG payload cached in memory for zero-disk-reread delivery.
#[derive(Debug, Clone)]
pub struct CachedMediaAsset {
    pub bytes: Arc<[u8]>,
    pub etag: String,
    pub len: u64,
    pub mtime_ns: u128,
}
