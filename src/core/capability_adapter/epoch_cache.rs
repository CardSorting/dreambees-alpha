// [LAYER: CORE]
//! O(1) intrusive-arena epoch-coherent LRU cache and identity-fenced, panic-safe async
//! single-flight coalescer for Dreambees Alpha's storefront, lookup, multimodal ACI, eval,
//! and media pipelines.

use std::collections::HashMap;
use std::future::Future;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use parking_lot::Mutex;
use tokio::sync::broadcast;

use crate::plumbing::lru::IntrusiveLru;

struct EpochEntry<V> {
    value: V,
    epoch: u64,
}

/// O(1) intrusive-arena, byte- and entry-bounded LRU cache with O(1) epoch coherence
/// and zero heap allocations on cache hits.
pub struct EpochBoundedLru<V> {
    inner: Mutex<IntrusiveLru<EpochEntry<V>>>,
}

impl<V: Clone> EpochBoundedLru<V> {
    pub fn new(max_entries: usize, max_bytes: usize) -> Self {
        Self {
            inner: Mutex::new(IntrusiveLru::new(max_entries.max(1), max_bytes.max(1024))),
        }
    }

    pub fn get(&self, key: &str, current_epoch: u64) -> Option<V> {
        let mut guard = self.inner.lock();
        let is_current = match guard.peek(key) {
            Some(entry) if entry.epoch == current_epoch => true,
            Some(_) => false,
            None => {
                guard.record_miss();
                return None;
            }
        };
        if is_current {
            guard.get(key).map(|e| e.value.clone())
        } else {
            guard.remove(key);
            guard.record_miss();
            None
        }
    }

    pub fn insert(&self, key: String, value: V, bytes: usize, epoch: u64) {
        let mut guard = self.inner.lock();
        guard.insert(key, EpochEntry { value, epoch }, bytes);
    }

    pub fn stats(&self) -> (usize, usize, u64, u64) {
        let guard = self.inner.lock();
        (
            guard.len(),
            guard.total_bytes(),
            guard.hits(),
            guard.misses(),
        )
    }

    pub fn evictions(&self) -> u64 {
        self.inner.lock().evictions()
    }
}

type FlightMap<V> = HashMap<String, (u64, broadcast::Sender<V>)>;

/// Identity-fenced, panic-safe async single-flight coalescer collapsing concurrent identical
/// cold misses into 1 run without drop-races deleting subsequent leaders for the same key.
pub struct AsyncSingleFlight<V> {
    inflight: Arc<Mutex<FlightMap<V>>>,
    next_id: AtomicU64,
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
            next_id: AtomicU64::new(1),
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
        let (existing_rx, flight_id) = {
            let mut guard = self.inflight.lock();
            if let Some((_, tx)) = guard.get(&key) {
                (Some(tx.subscribe()), 0)
            } else {
                let id = self.next_id.fetch_add(1, Ordering::Relaxed);
                let (tx, _rx) = broadcast::channel(1);
                guard.insert(key.clone(), (id, tx));
                (None, id)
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
            flight_id: u64,
            armed: bool,
            map: Arc<Mutex<FlightMap<T>>>,
        }
        impl<T> Drop for FlightCleanup<T> {
            fn drop(&mut self) {
                if !self.armed {
                    return;
                }
                let mut guard = self.map.lock();
                if guard
                    .get(&self.key)
                    .is_some_and(|(id, _)| *id == self.flight_id)
                {
                    guard.remove(&self.key);
                }
            }
        }

        let mut cleanup = FlightCleanup {
            key: key.clone(),
            flight_id,
            armed: true,
            map: Arc::clone(&self.inflight),
        };
        let value = work().await;
        let removed_tx = {
            let mut guard = self.inflight.lock();
            if guard.get(&key).is_some_and(|(id, _)| *id == flight_id) {
                guard.remove(&key).map(|(_, tx)| tx)
            } else {
                None
            }
        };
        cleanup.armed = false;
        if let Some(tx) = removed_tx {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn epoch_bounded_lru_evicts_stale_epochs_and_tracks_evictions() {
        let cache = EpochBoundedLru::new(2, 4096);
        cache.insert("k1".to_string(), "v1".to_string(), 100, 1);
        cache.insert("k2".to_string(), "v2".to_string(), 100, 1);

        assert_eq!(cache.get("k1", 1).as_deref(), Some("v1"));
        // Touching k1 keeps it MRU; inserting k3 evicts k2.
        cache.insert("k3".to_string(), "v3".to_string(), 100, 1);
        assert_eq!(cache.evictions(), 1);
        assert_eq!(cache.get("k2", 1), None);
        assert_eq!(cache.get("k1", 1).as_deref(), Some("v1"));

        // Bumping epoch invalidates k1 lazily on read and reclaims bytes.
        assert_eq!(cache.get("k1", 2), None);
        let (entries, bytes, _, _) = cache.stats();
        assert_eq!(entries, 1);
        assert_eq!(bytes, 100);
    }

    #[tokio::test]
    async fn single_flight_cleanup_identity_guard_never_deletes_successor_leader() {
        let sf = Arc::new(AsyncSingleFlight::<u32>::new());

        // Leader 1 executes and completes normally; its disarmed cleanup must never touch a
        // subsequent Leader 2 registered under the exact same key.
        let (v1, c1) = sf.execute("hot-key".to_string(), || async { 11 }).await;
        assert_eq!((v1, c1), (11, false));

        let sf_a = Arc::clone(&sf);
        let sf_b = Arc::clone(&sf);
        let (tx_gate, rx_gate) = tokio::sync::oneshot::channel::<()>();

        let h_leader2 = tokio::spawn(async move {
            sf_a.execute("hot-key".to_string(), move || async move {
                let _ = rx_gate.await;
                42
            })
            .await
        });

        tokio::task::yield_now().await;
        let h_follower =
            tokio::spawn(
                async move { sf_b.execute("hot-key".to_string(), || async { 999 }).await },
            );

        tokio::task::yield_now().await;
        let _ = tx_gate.send(());

        let (v2, c2) = h_leader2.await.expect("leader2");
        let (vf, cf) = h_follower.await.expect("follower");
        assert_eq!((v2, c2), (42, false));
        assert_eq!((vf, cf), (42, true));
        assert_eq!(sf.coalesced_total(), 1);
    }
}
