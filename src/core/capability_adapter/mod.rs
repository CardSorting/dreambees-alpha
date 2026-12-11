// [LAYER: CORE]
//! Sovereign multimodal & storefront capability isolation adapter for Dreambees Alpha.
//!
//! Unifies:
//! - 7 isolated `CapabilityBulkhead` admission lanes (headless HTTP 429 + Retry-After backpressure),
//! - 3 lock-free `AtomicU64` mutation epochs (`store_epoch`, `lookup_epoch`, `weight_epoch`),
//! - Pre-serialized zero-reserialization JSON byte L1 caches (`Arc<[u8]>`) + panic-safe `AsyncSingleFlight`,
//! - Stat-verified L1 generated PNG cache with ETag/304/Range support.

pub mod bulkhead;
pub mod epoch_cache;

use std::collections::HashMap;
use std::future::Future;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use serde::Serialize;

use crate::core::capability_adapter::bulkhead::{CapabilityBulkhead, CapabilityPermit};
use crate::core::capability_adapter::epoch_cache::{
    AsyncSingleFlight, CachedMediaAsset, EpochBoundedLru,
};
use crate::domain::{
    AlphaCacheStats, AlphaCapabilityLane, CapabilityAdmissionError, CapabilityLanePolicy,
    CapabilityLaneSnapshot, FabricError, IAlphaCapabilityAdapter,
};

const STOREFRONT_CACHE_MAX_ENTRIES: usize = 128;
const STOREFRONT_CACHE_MAX_BYTES: usize = 8 * 1024 * 1024;
const LOOKUP_CACHE_MAX_ENTRIES: usize = 256;
const LOOKUP_CACHE_MAX_BYTES: usize = 12 * 1024 * 1024;
const RETRIEVAL_CACHE_MAX_ENTRIES: usize = 256;
const RETRIEVAL_CACHE_MAX_BYTES: usize = 24 * 1024 * 1024;
const EVAL_CACHE_MAX_ENTRIES: usize = 32;
const EVAL_CACHE_MAX_BYTES: usize = 8 * 1024 * 1024;
const MEDIA_CACHE_MAX_ENTRIES: usize = 64;
const MEDIA_CACHE_MAX_BYTES: usize = 32 * 1024 * 1024;

/// Cache resolution outcome surfaced via headless `X-Cache` response headers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CacheHitStatus {
    Hit,
    Miss,
    Coalesced,
}

impl CacheHitStatus {
    pub fn as_header_value(self) -> &'static str {
        match self {
            Self::Hit => "HIT",
            Self::Miss => "MISS",
            Self::Coalesced => "COALESCED",
        }
    }
}

/// Concrete `IAlphaCapabilityAdapter` tailored to Dreambees Alpha's dual Storefront + ACI runtime.
pub struct AlphaCapabilityAdapter {
    lanes: HashMap<AlphaCapabilityLane, CapabilityBulkhead>,
    store_epoch: AtomicU64,
    lookup_epoch: AtomicU64,
    weight_epoch: AtomicU64,
    storefront_cache: EpochBoundedLru<Arc<[u8]>>,
    storefront_flight: AsyncSingleFlight<Result<Arc<[u8]>, FabricError>>,
    lookup_cache: EpochBoundedLru<Arc<[u8]>>,
    lookup_flight: AsyncSingleFlight<Result<Arc<[u8]>, FabricError>>,
    retrieval_cache: EpochBoundedLru<Arc<[u8]>>,
    retrieval_flight: AsyncSingleFlight<Result<Arc<[u8]>, FabricError>>,
    eval_cache: EpochBoundedLru<Arc<[u8]>>,
    eval_flight: AsyncSingleFlight<Arc<[u8]>>,
    media_cache: EpochBoundedLru<Arc<CachedMediaAsset>>,
    media_flight: AsyncSingleFlight<Result<Arc<CachedMediaAsset>, FabricError>>,
}

impl Default for AlphaCapabilityAdapter {
    fn default() -> Self {
        Self::new()
    }
}

impl AlphaCapabilityAdapter {
    pub fn new() -> Self {
        Self::with_policies(HashMap::new())
    }

    pub fn with_policies(overrides: HashMap<AlphaCapabilityLane, CapabilityLanePolicy>) -> Self {
        let mut lanes = HashMap::with_capacity(AlphaCapabilityLane::ALL.len());
        for lane in AlphaCapabilityLane::ALL {
            let policy = overrides
                .get(&lane)
                .copied()
                .unwrap_or_else(|| CapabilityLanePolicy::default_for(lane));
            lanes.insert(lane, CapabilityBulkhead::new(lane, policy));
        }
        Self {
            lanes,
            store_epoch: AtomicU64::new(1),
            lookup_epoch: AtomicU64::new(1),
            weight_epoch: AtomicU64::new(1),
            storefront_cache: EpochBoundedLru::new(
                STOREFRONT_CACHE_MAX_ENTRIES,
                STOREFRONT_CACHE_MAX_BYTES,
            ),
            storefront_flight: AsyncSingleFlight::new(),
            lookup_cache: EpochBoundedLru::new(LOOKUP_CACHE_MAX_ENTRIES, LOOKUP_CACHE_MAX_BYTES),
            lookup_flight: AsyncSingleFlight::new(),
            retrieval_cache: EpochBoundedLru::new(
                RETRIEVAL_CACHE_MAX_ENTRIES,
                RETRIEVAL_CACHE_MAX_BYTES,
            ),
            retrieval_flight: AsyncSingleFlight::new(),
            eval_cache: EpochBoundedLru::new(EVAL_CACHE_MAX_ENTRIES, EVAL_CACHE_MAX_BYTES),
            eval_flight: AsyncSingleFlight::new(),
            media_cache: EpochBoundedLru::new(MEDIA_CACHE_MAX_ENTRIES, MEDIA_CACHE_MAX_BYTES),
            media_flight: AsyncSingleFlight::new(),
        }
    }

    pub fn lane(&self, lane: AlphaCapabilityLane) -> &CapabilityBulkhead {
        self.lanes
            .get(&lane)
            .expect("all AlphaCapabilityLane variants registered")
    }

    pub fn try_acquire(
        &self,
        lane: AlphaCapabilityLane,
    ) -> Result<CapabilityPermit, CapabilityAdmissionError> {
        self.lane(lane).try_acquire()
    }

    pub async fn acquire(
        &self,
        lane: AlphaCapabilityLane,
    ) -> Result<CapabilityPermit, CapabilityAdmissionError> {
        self.lane(lane).acquire().await
    }

    /// Serves a storefront read as pre-serialized JSON bytes (`store_epoch`-coherent L1 LRU + single-flight).
    pub async fn execute_storefront_json<T, F, Fut>(
        &self,
        key: &str,
        work: F,
    ) -> Result<Arc<[u8]>, FabricError>
    where
        T: Serialize,
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<T, FabricError>>,
    {
        self.execute_storefront_json_traced(key, work)
            .await
            .map(|(bytes, _)| bytes)
    }

    /// Traced variant returning `(bytes, CacheHitStatus)` for headless `X-Cache` attribution.
    pub async fn execute_storefront_json_traced<T, F, Fut>(
        &self,
        key: &str,
        work: F,
    ) -> Result<(Arc<[u8]>, CacheHitStatus), FabricError>
    where
        T: Serialize,
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<T, FabricError>>,
    {
        let epoch = self.store_epoch();
        if let Some(hit) = self.storefront_cache.get(key, epoch) {
            return Ok((hit, CacheHitStatus::Hit));
        }
        let flight_key = format!("sf:{key}@{epoch}");
        let (res, coalesced) = self
            .storefront_flight
            .execute(flight_key, || async move {
                let val = work().await?;
                let raw =
                    serde_json::to_vec(&val).map_err(|e| FabricError::Internal(e.to_string()))?;
                Ok(Arc::from(raw.into_boxed_slice()))
            })
            .await;
        if let Ok(ref bytes) = res {
            if !coalesced && self.store_epoch() == epoch {
                self.storefront_cache.insert(
                    key.to_string(),
                    Arc::clone(bytes),
                    bytes.len().max(128),
                    epoch,
                );
            }
        }
        res.map(|bytes| {
            (
                bytes,
                if coalesced {
                    CacheHitStatus::Coalesced
                } else {
                    CacheHitStatus::Miss
                },
            )
        })
    }

    /// Serves a `GalxLookupKernel::lookup` response as pre-serialized JSON bytes (`lookup_epoch`-coherent).
    pub async fn execute_lookup_json<T, F, Fut>(
        &self,
        key: &str,
        work: F,
    ) -> Result<Arc<[u8]>, FabricError>
    where
        T: Serialize,
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<T, FabricError>>,
    {
        self.execute_lookup_json_traced(key, work)
            .await
            .map(|(bytes, _)| bytes)
    }

    /// Traced lookup cache variant returning `(bytes, CacheHitStatus)`.
    pub async fn execute_lookup_json_traced<T, F, Fut>(
        &self,
        key: &str,
        work: F,
    ) -> Result<(Arc<[u8]>, CacheHitStatus), FabricError>
    where
        T: Serialize,
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<T, FabricError>>,
    {
        let epoch = self.lookup_epoch();
        if let Some(hit) = self.lookup_cache.get(key, epoch) {
            return Ok((hit, CacheHitStatus::Hit));
        }
        let flight_key = format!("lk:{key}@{epoch}");
        let (res, coalesced) = self
            .lookup_flight
            .execute(flight_key, || async move {
                let val = work().await?;
                let raw =
                    serde_json::to_vec(&val).map_err(|e| FabricError::Internal(e.to_string()))?;
                Ok(Arc::from(raw.into_boxed_slice()))
            })
            .await;
        if let Ok(ref bytes) = res {
            if !coalesced && self.lookup_epoch() == epoch {
                self.lookup_cache.insert(
                    key.to_string(),
                    Arc::clone(bytes),
                    bytes.len().max(128),
                    epoch,
                );
            }
        }
        res.map(|bytes| {
            (
                bytes,
                if coalesced {
                    CacheHitStatus::Coalesced
                } else {
                    CacheHitStatus::Miss
                },
            )
        })
    }

    /// Serves a zero-LLM retrieval / ACI query as pre-serialized JSON bytes (`weight_epoch`-coherent).
    pub async fn execute_retrieval_json<T, F, Fut>(
        &self,
        key: &str,
        work: F,
    ) -> Result<Arc<[u8]>, FabricError>
    where
        T: Serialize,
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<T, FabricError>>,
    {
        self.execute_retrieval_json_traced(key, work)
            .await
            .map(|(bytes, _)| bytes)
    }

    /// Traced retrieval cache variant returning `(bytes, CacheHitStatus)`.
    pub async fn execute_retrieval_json_traced<T, F, Fut>(
        &self,
        key: &str,
        work: F,
    ) -> Result<(Arc<[u8]>, CacheHitStatus), FabricError>
    where
        T: Serialize,
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<T, FabricError>>,
    {
        let epoch = self.weight_epoch();
        if let Some(hit) = self.retrieval_cache.get(key, epoch) {
            return Ok((hit, CacheHitStatus::Hit));
        }
        let flight_key = format!("rt:{key}@{epoch}");
        let (res, coalesced) = self
            .retrieval_flight
            .execute(flight_key, || async move {
                let val = work().await?;
                let raw =
                    serde_json::to_vec(&val).map_err(|e| FabricError::Internal(e.to_string()))?;
                Ok(Arc::from(raw.into_boxed_slice()))
            })
            .await;
        if let Ok(ref bytes) = res {
            if !coalesced && self.weight_epoch() == epoch {
                self.retrieval_cache.insert(
                    key.to_string(),
                    Arc::clone(bytes),
                    bytes.len().max(128),
                    epoch,
                );
            }
        }
        res.map(|bytes| {
            (
                bytes,
                if coalesced {
                    CacheHitStatus::Coalesced
                } else {
                    CacheHitStatus::Miss
                },
            )
        })
    }

    /// Serves a deterministic scientific eval report as pre-serialized JSON bytes with single-flight.
    pub async fn execute_eval_json<T, F, Fut>(&self, key: &str, work: F) -> Arc<[u8]>
    where
        T: Serialize,
        F: FnOnce() -> Fut,
        Fut: Future<Output = T>,
    {
        self.execute_eval_json_traced(key, work).await.0
    }

    /// Traced eval cache variant returning `(bytes, CacheHitStatus)`.
    pub async fn execute_eval_json_traced<T, F, Fut>(
        &self,
        key: &str,
        work: F,
    ) -> (Arc<[u8]>, CacheHitStatus)
    where
        T: Serialize,
        F: FnOnce() -> Fut,
        Fut: Future<Output = T>,
    {
        const DETERMINISTIC_EVAL_EPOCH: u64 = 1;
        if let Some(hit) = self.eval_cache.get(key, DETERMINISTIC_EVAL_EPOCH) {
            return (hit, CacheHitStatus::Hit);
        }
        let flight_key = format!("ev:{key}");
        let (bytes, coalesced) = self
            .eval_flight
            .execute(flight_key, || async move {
                let val = work().await;
                let raw = serde_json::to_vec(&val).unwrap_or_else(|_| b"{}".to_vec());
                Arc::from(raw.into_boxed_slice())
            })
            .await;
        if !coalesced {
            self.eval_cache.insert(
                key.to_string(),
                Arc::clone(&bytes),
                bytes.len().max(256),
                DETERMINISTIC_EVAL_EPOCH,
            );
        }
        (
            bytes,
            if coalesced {
                CacheHitStatus::Coalesced
            } else {
                CacheHitStatus::Miss
            },
        )
    }

    /// Serves a stat-verified generated PNG asset from L1 cache or single-flight disk reader.
    pub async fn load_media_cached<F, Fut>(
        &self,
        filename: &str,
        len: u64,
        mtime_ns: u128,
        loader: F,
    ) -> Result<Arc<CachedMediaAsset>, FabricError>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<CachedMediaAsset, FabricError>>,
    {
        self.load_media_cached_traced(filename, len, mtime_ns, loader)
            .await
            .map(|(asset, _)| asset)
    }

    /// Traced media cache variant returning `(asset, CacheHitStatus)`.
    pub async fn load_media_cached_traced<F, Fut>(
        &self,
        filename: &str,
        len: u64,
        mtime_ns: u128,
        loader: F,
    ) -> Result<(Arc<CachedMediaAsset>, CacheHitStatus), FabricError>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<CachedMediaAsset, FabricError>>,
    {
        const MEDIA_EPOCH: u64 = 1;
        if let Some(hit) = self.media_cache.get(filename, MEDIA_EPOCH) {
            if hit.len == len && hit.mtime_ns == mtime_ns {
                return Ok((hit, CacheHitStatus::Hit));
            }
        }
        let flight_key = format!("md:{filename}:{len}:{mtime_ns}");
        let (res, coalesced) = self
            .media_flight
            .execute(flight_key, || async move { loader().await.map(Arc::new) })
            .await;
        if let Ok(ref asset) = res {
            if !coalesced {
                let bytes = asset.bytes.len().saturating_add(128);
                self.media_cache.insert(
                    filename.to_string(),
                    Arc::clone(asset),
                    bytes,
                    MEDIA_EPOCH,
                );
            }
        }
        res.map(|asset| {
            (
                asset,
                if coalesced {
                    CacheHitStatus::Coalesced
                } else {
                    CacheHitStatus::Miss
                },
            )
        })
    }
}

impl IAlphaCapabilityAdapter for AlphaCapabilityAdapter {
    fn policy_for(&self, lane: AlphaCapabilityLane) -> CapabilityLanePolicy {
        self.lane(lane).policy()
    }

    fn snapshot_lane(&self, lane: AlphaCapabilityLane) -> CapabilityLaneSnapshot {
        self.lane(lane).snapshot()
    }

    fn store_epoch(&self) -> u64 {
        self.store_epoch.load(Ordering::Acquire)
    }

    fn bump_store_epoch(&self) -> u64 {
        self.store_epoch.fetch_add(1, Ordering::AcqRel) + 1
    }

    fn lookup_epoch(&self) -> u64 {
        self.lookup_epoch.load(Ordering::Acquire)
    }

    fn bump_lookup_epoch(&self) -> u64 {
        self.lookup_epoch.fetch_add(1, Ordering::AcqRel) + 1
    }

    fn weight_epoch(&self) -> u64 {
        self.weight_epoch.load(Ordering::Acquire)
    }

    fn bump_weight_epoch(&self) -> u64 {
        self.weight_epoch.fetch_add(1, Ordering::AcqRel) + 1
    }

    fn cache_stats(&self) -> AlphaCacheStats {
        let (se, _, sh, sm) = self.storefront_cache.stats();
        let (le, _, lh, lm) = self.lookup_cache.stats();
        let (re, _, rh, rm) = self.retrieval_cache.stats();
        let (ee, _, eh, em) = self.eval_cache.stats();
        let (me, mb, mh, mm) = self.media_cache.stats();
        AlphaCacheStats {
            storefront_entries: se,
            storefront_hits: sh,
            storefront_misses: sm,
            lookup_entries: le,
            lookup_hits: lh,
            lookup_misses: lm,
            retrieval_entries: re,
            retrieval_hits: rh,
            retrieval_misses: rm,
            eval_entries: ee,
            eval_hits: eh,
            eval_misses: em,
            media_entries: me,
            media_bytes: mb,
            media_hits: mh,
            media_misses: mm,
            single_flight_coalesced: self
                .storefront_flight
                .coalesced_total()
                .saturating_add(self.lookup_flight.coalesced_total())
                .saturating_add(self.retrieval_flight.coalesced_total())
                .saturating_add(self.eval_flight.coalesced_total())
                .saturating_add(self.media_flight.coalesced_total()),
            store_epoch: self.store_epoch(),
            lookup_epoch: self.lookup_epoch(),
            weight_epoch: self.weight_epoch(),
        }
    }
}
