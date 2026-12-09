// [LAYER: DOMAIN]
//! Pure domain contracts for Dreambees Alpha's 7-lane multimodal & commerce capability adapter.
//! Zero I/O, zero async runtime dependencies, and formal `IAlphaCapabilityAdapter` port trait.

use serde::{Deserialize, Serialize};

/// Seven sovereign capability lanes isolating Dreambees Alpha's dual Storefront + Multimodal ACI
/// HTTP runtime so heavy ML evals, image similarity scans, or remote Sunburst/Luna/Vision calls
/// never starve checkout mutations or control-plane health checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AlphaCapabilityLane {
    /// Instant control plane: `/healthz`, `/readyz`.
    Control,
    /// Transactional commerce, auth & admin mutations: `/api/cart/*`, `/api/orders/*`, `/api/auth/*`, `/api/admin/*`.
    CommerceWrite,
    /// Cacheable storefront & CMS reads: `/api/store`, `/api/catalog`, `/api/products/:id`, `/api/pages/:slug`.
    StorefrontRead,
    /// Zero-LLM local retrieval, lookup & ACI discovery: `/api/lookup*`, `/api/micro/{infer,styles,moods,sessions}`, `/api/micro/aci/{discover,similar,understand,compose-retrieve,pixel-analyze}`.
    RetrievalInference,
    /// Remote Sunburst/Luna/Vision/SigLIP bridges: `/api/micro/hybrid/compose`, `/api/micro/aci/{vision-encode,region-encode,cross-modal-*}`.
    ExternalBridge,
    /// Heavy scientific benchmarks & index rebuilds: `/api/micro/aci/{eval,ablation,zenith3-eval,zenith4-eval}`, `/api/micro/weights/rebuild`, `/api/admin/lookup/{rebuild,eval,batch}`, `/api/admin/compact`.
    EvalAndRebuild,
    /// Static/generated image delivery: `/api/micro/generated/:filename`.
    MediaDelivery,
}

impl AlphaCapabilityLane {
    pub const ALL: [AlphaCapabilityLane; 7] = [
        Self::Control,
        Self::CommerceWrite,
        Self::StorefrontRead,
        Self::RetrievalInference,
        Self::ExternalBridge,
        Self::EvalAndRebuild,
        Self::MediaDelivery,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Control => "control",
            Self::CommerceWrite => "commerce_write",
            Self::StorefrontRead => "storefront_read",
            Self::RetrievalInference => "retrieval_inference",
            Self::ExternalBridge => "external_bridge",
            Self::EvalAndRebuild => "eval_and_rebuild",
            Self::MediaDelivery => "media_delivery",
        }
    }
}

/// Admission control limits for one capability lane.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapabilityLanePolicy {
    pub max_in_flight: usize,
    pub queue_wait_ms: u64,
    pub retry_after_ms: u64,
}

impl CapabilityLanePolicy {
    pub fn default_for(lane: AlphaCapabilityLane) -> Self {
        match lane {
            AlphaCapabilityLane::Control => Self {
                max_in_flight: 64,
                queue_wait_ms: 0,
                retry_after_ms: 50,
            },
            AlphaCapabilityLane::CommerceWrite => Self {
                max_in_flight: 32,
                queue_wait_ms: 150,
                retry_after_ms: 250,
            },
            AlphaCapabilityLane::StorefrontRead => Self {
                max_in_flight: 48,
                queue_wait_ms: 100,
                retry_after_ms: 150,
            },
            AlphaCapabilityLane::RetrievalInference => Self {
                max_in_flight: 24,
                queue_wait_ms: 200,
                retry_after_ms: 250,
            },
            AlphaCapabilityLane::ExternalBridge => Self {
                max_in_flight: 12,
                queue_wait_ms: 250,
                retry_after_ms: 500,
            },
            AlphaCapabilityLane::EvalAndRebuild => Self {
                max_in_flight: 4,
                queue_wait_ms: 50,
                retry_after_ms: 1_000,
            },
            AlphaCapabilityLane::MediaDelivery => Self {
                max_in_flight: 32,
                queue_wait_ms: 150,
                retry_after_ms: 200,
            },
        }
    }
}

/// Deterministic headless backpressure rejection emitted when a capability lane saturates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CapabilityAdmissionError {
    LaneSaturated {
        lane: AlphaCapabilityLane,
        max_in_flight: usize,
        retry_after_ms: u64,
    },
    QueueTimeout {
        lane: AlphaCapabilityLane,
        waited_ms: u64,
        retry_after_ms: u64,
    },
    Closed {
        lane: AlphaCapabilityLane,
    },
}

impl CapabilityAdmissionError {
    pub fn lane(&self) -> AlphaCapabilityLane {
        match self {
            Self::LaneSaturated { lane, .. }
            | Self::QueueTimeout { lane, .. }
            | Self::Closed { lane } => *lane,
        }
    }

    pub fn code(&self) -> &'static str {
        match self {
            Self::LaneSaturated { .. } => "capability_lane_saturated",
            Self::QueueTimeout { .. } => "capability_queue_timeout",
            Self::Closed { .. } => "capability_lane_closed",
        }
    }

    pub fn retry_after_ms(&self) -> u64 {
        match self {
            Self::LaneSaturated { retry_after_ms, .. }
            | Self::QueueTimeout { retry_after_ms, .. } => (*retry_after_ms).max(50),
            Self::Closed { .. } => 1_000,
        }
    }

    pub fn retry_after_secs(&self) -> u64 {
        self.retry_after_ms().div_ceil(1_000).max(1)
    }

    pub fn message(&self) -> String {
        match self {
            Self::LaneSaturated {
                lane,
                max_in_flight,
                ..
            } => format!(
                "capability lane '{}' is saturated ({max_in_flight} in-flight cap); retry shortly",
                lane.as_str()
            ),
            Self::QueueTimeout {
                lane, waited_ms, ..
            } => format!(
                "timed out after {waited_ms}ms waiting for capacity on capability lane '{}'",
                lane.as_str()
            ),
            Self::Closed { lane } => format!("capability lane '{}' is closed", lane.as_str()),
        }
    }
}

/// Programmatic point-in-time lane saturation snapshot (for tests & benchmarks — zero UI).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapabilityLaneSnapshot {
    pub lane: AlphaCapabilityLane,
    pub max_in_flight: usize,
    pub in_flight: usize,
    pub peak_in_flight: usize,
    pub admitted_total: u64,
    pub shed_total: u64,
    pub max_wait_ms: u64,
}

/// Programmatic internal cache statistics across storefront, lookup, retrieval, eval, and media L1 caches.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlphaCacheStats {
    pub storefront_entries: usize,
    pub storefront_hits: u64,
    pub storefront_misses: u64,
    pub lookup_entries: usize,
    pub lookup_hits: u64,
    pub lookup_misses: u64,
    pub retrieval_entries: usize,
    pub retrieval_hits: u64,
    pub retrieval_misses: u64,
    pub eval_entries: usize,
    pub eval_hits: u64,
    pub eval_misses: u64,
    pub media_entries: usize,
    pub media_bytes: usize,
    pub media_hits: u64,
    pub media_misses: u64,
    pub single_flight_coalesced: u64,
    pub store_epoch: u64,
    pub lookup_epoch: u64,
    pub weight_epoch: u64,
}

/// Formal Contractual Sovereignty port trait for Dreambees Alpha's capability isolation adapter.
pub trait IAlphaCapabilityAdapter: Send + Sync {
    fn policy_for(&self, lane: AlphaCapabilityLane) -> CapabilityLanePolicy;
    fn snapshot_lane(&self, lane: AlphaCapabilityLane) -> CapabilityLaneSnapshot;
    fn store_epoch(&self) -> u64;
    fn bump_store_epoch(&self) -> u64;
    fn lookup_epoch(&self) -> u64;
    fn bump_lookup_epoch(&self) -> u64;
    fn weight_epoch(&self) -> u64;
    fn bump_weight_epoch(&self) -> u64;
    fn cache_stats(&self) -> AlphaCacheStats;
}
