// [LAYER: CORE]
//! Zero-LLM Pseudo-Inference orchestration powered by embedded HEAV3NS-MICRO
//! and direct `GLXB` shard traditional ML weights.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use chrono::Utc;
use heav3ns_micro::session::{estimate_text_tokens, fnv1a_32};
use heav3ns_micro::{EngineProgressPhase, EngineProgressStatus};
use serde::{Deserialize, Serialize};

use crate::core::capability_adapter::epoch_cache::EpochBoundedLru;
use crate::core::capability_adapter::AlphaCapabilityAdapter;
use crate::core::lookup::kernel::GalxLookupKernel;
use crate::domain::{
    aggregate_byok_model_experiences, build_composition_plan, builtin_byok_presets,
    builtin_byok_presets_for_channel, calculate_sunburst_cost, compute_composition_diff,
    estimate_sunburst_image_input_tokens, estimate_sunburst_image_output_tokens,
    evaluate_luna_escalation, infer_provider_id_from_url, infer_provider_id_from_url_for_channel,
    infer_spatial_target_zone, merge_luna_advice_into_layers, normalize_byok_provider_id,
    parse_chat_directives, region_aware_learned_maxsim, validate_byok_api_key,
    validate_byok_base_url, validate_byok_experience_fields, validate_byok_model_id,
    verify_pixel_caption_alignment, AciComparativeEvalReport, AciDiscoveryEngine,
    AciDiscoveryQuery, AciDiscoveryResult, AciRetrievalEvaluator, ByokCapabilities, ByokChannel,
    ByokKeySource, ByokModelExperienceReview, ByokModelExperienceSummary, ByokProviderHealth,
    ByokProviderPreset, ByokRouteDescriptor, ByokVerificationState, ByokVerificationStatus,
    ComposedRetrievalEngine, ComposedRetrievalRequest, ComposedRetrievalResult,
    CompositionLayerPatch, CorpusSemanticAccelerator, CrossModalSpaceContract, FabricError,
    HybridExecutionMode, IAlphaCapabilityAdapter, InvertedWeightIndex, LearnedRegionEmbedding,
    LearnedRegionMatch, LunaEscalationPolicy, MoodCollectionItem, PixelCaptionAlignment,
    PixelVisualEncoder, PixelVisualEvidence, RelevanceFeedbackEntry, RelevanceFeedbackKind,
    RgbImageFrame, ScoreBreakdown, SimilarImagesResult, SpatialTargetZone, StyleCollectionItem,
    SunburstPricing, SunburstQuality, VisionBackbone, VisualUnderstandingExtractor,
    VisualUnderstandingRecord, WeightIndexBuilder, WeightIndexStats, WeightModelConfig,
    WeightedInferenceCandidate, WeightedQueryParams, Zenith2AblationReport, Zenith3HardEvalReport,
    Zenith4AuditReport,
};
use crate::infrastructure::{
    build_weights_from_r2_shards, load_byok_model_reviews, load_byok_vault, load_cached_weights,
    save_byok_model_reviews, save_byok_vault, save_cached_weights, weight_cache_path,
    ByokProviderRouter, CrossModalBackboneStatus, LunaClient, LunaConsultRequest,
    MicroInferenceTurn, MicroRuntimeBridge, MicroSession, MicroSessionSummary,
    PersistedByokChannel, PersistedByokConfig, PretrainedImageEncoding, PretrainedVisionClient,
    RegisteredProviderSummary, SunburstClient, SunburstClientConfig, SunburstGenerateRequest,
    VisionBackboneStatus, MAX_BYOK_MODEL_REVIEWS,
};
use crate::plumbing::crypto::mask_api_key_hint;
use crate::plumbing::sync::SharedState;

/// Request payload for `POST /api/micro/infer`.
#[derive(Debug, Clone, Deserialize)]
pub struct PseudoInferenceRequest {
    pub prompt: String,
    pub session_id: Option<String>,
    pub limit: Option<usize>,
    pub deduplicate: Option<bool>,
    pub diversity_lambda: Option<f32>,
    pub refine_from_session: Option<bool>,
    pub source_filter: Option<String>,
    pub aspect_ratio: Option<String>,
    pub style: Option<String>,
    pub mood: Option<String>,
}

/// Response payload returned by `POST /api/micro/infer`.
#[derive(Debug, Clone, Serialize)]
pub struct PseudoInferenceResponse {
    pub session_id: String,
    pub session_title: String,
    pub session_fingerprint: String,
    pub runtime: String,
    pub zero_llm: bool,
    pub turn: MicroInferenceTurn,
    pub weights_state: String,
}

/// Live status of the traditional ML shard weight engine.
#[derive(Debug, Clone, Serialize)]
pub struct WeightEngineStatus {
    pub state: String,
    pub runtime: String,
    pub zero_llm: bool,
    pub shards_processed: usize,
    pub shards_total: usize,
    pub docs_indexed_so_far: usize,
    pub cache_available: bool,
    pub last_error: Option<String>,
    pub stats: WeightIndexStats,
}

#[derive(Debug, Clone, Default)]
struct BuildProgress {
    state: String,
    shards_processed: usize,
    shards_total: usize,
    docs_indexed_so_far: usize,
    last_error: Option<String>,
}

/// Request payload for `POST /api/micro/hybrid/compose`.
#[derive(Debug, Clone, Deserialize)]
pub struct HybridComposeRequest {
    pub prompt: String,
    pub session_id: Option<String>,
    pub mode: Option<HybridExecutionMode>,
    pub luna_policy: Option<LunaEscalationPolicy>,
    pub aspect_ratio: Option<String>,
    pub style: Option<String>,
    pub mood: Option<String>,
    pub quality: Option<String>,
    pub refine_from_session: Option<bool>,
    pub use_reference_image: Option<bool>,
    pub layers: Option<CompositionLayerPatch>,
    pub limit: Option<usize>,
}

/// Response payload for `POST /api/micro/hybrid/compose`.
#[derive(Debug, Clone, Serialize)]
pub struct HybridComposeResponse {
    pub session_id: String,
    pub session_title: String,
    pub session_fingerprint: String,
    pub runtime: String,
    pub model: String,
    pub mode_requested: HybridExecutionMode,
    pub executed_remote: bool,
    pub fallback_reason: Option<String>,
    pub pricing: SunburstPricing,
    pub turn: MicroInferenceTurn,
}

/// Cumulative runtime telemetry for the hybrid generative model.
#[derive(Debug, Clone, Default, Serialize)]
pub struct HybridTelemetry {
    pub total_turns: u64,
    pub remote_sunburst_turns: u64,
    pub local_ml_turns: u64,
    pub luna_escalated_turns: u64,
    pub ml_offloaded_turns: u64,
    pub ml_offload_pct: f32,
    pub cumulative_cost_usd: f64,
    pub cumulative_cache_savings_usd: f64,
}

/// Public model card, pricing table, BYOK readiness, and configuration status (`GET /api/micro/hybrid/model`).
#[derive(Debug, Clone, Serialize)]
pub struct HybridModelInfo {
    pub runtime: String,
    pub provider_id: String,
    pub model: String,
    pub luna_model: String,
    pub base_url: String,
    pub api_key_configured: bool,
    pub key_source: ByokKeySource,
    pub key_hint: Option<String>,
    pub persisted: bool,
    pub persistence_available: bool,
    pub onboarding_ready: bool,
    pub default_mode: HybridExecutionMode,
    pub default_luna_policy: LunaEscalationPolicy,
    pub capabilities: ByokCapabilities,
    pub verification: ByokVerificationState,
    pub presets: Vec<ByokProviderPreset>,
    pub pricing: SunburstPricing,
    pub telemetry: HybridTelemetry,
}

/// Runtime config update payload (`POST /api/micro/hybrid/config`).
#[derive(Debug, Clone, Deserialize, Default)]
pub struct HybridConfigUpdate {
    pub provider_id: Option<String>,
    pub api_key: Option<String>,
    pub clear_api_key: Option<bool>,
    pub persist_key: Option<bool>,
    pub base_url: Option<String>,
    pub model: Option<String>,
    pub luna_model: Option<String>,
    pub default_mode: Option<HybridExecutionMode>,
    pub default_luna_policy: Option<LunaEscalationPolicy>,
}

/// Connection verification payload (`POST /api/micro/hybrid/verify`).
/// Optional fields override the currently saved config for a pre-save dry-run probe.
#[derive(Debug, Clone, Deserialize, Default)]
pub struct HybridVerifyRequest {
    pub provider_id: Option<String>,
    pub api_key: Option<String>,
    pub base_url: Option<String>,
    pub model: Option<String>,
    pub luna_model: Option<String>,
}

/// Public status, presets, and verification info for a single BYOK channel
/// (`GET /api/micro/byok/image` or `GET /api/micro/byok/text`).
#[derive(Debug, Clone, Serialize)]
pub struct ByokChannelInfo {
    pub channel: ByokChannel,
    pub api_base_path: String,
    pub page_route: String,
    pub provider_id: String,
    pub model: String,
    pub base_url: String,
    pub api_key_configured: bool,
    pub key_source: ByokKeySource,
    pub key_hint: Option<String>,
    pub persisted: bool,
    pub persistence_available: bool,
    pub route: ByokRouteDescriptor,
    pub health: ByokProviderHealth,
    pub verification: ByokVerificationState,
    pub presets: Vec<ByokProviderPreset>,
    pub pricing: Option<SunburstPricing>,
    pub telemetry: HybridTelemetry,
}

/// Combined BYOK overview across both independent channels (`GET /api/micro/byok`).
#[derive(Debug, Clone, Serialize)]
pub struct ByokOverview {
    pub image: ByokChannelInfo,
    pub text: ByokChannelInfo,
    pub capabilities: ByokCapabilities,
}

/// Scoped runtime config update payload for a single BYOK channel
/// (`POST /api/micro/byok/image/config` or `POST /api/micro/byok/text/config`).
#[derive(Debug, Clone, Deserialize, Default)]
pub struct ByokChannelConfigUpdate {
    pub provider_id: Option<String>,
    pub api_key: Option<String>,
    pub clear_api_key: Option<bool>,
    pub persist_key: Option<bool>,
    pub base_url: Option<String>,
    pub model: Option<String>,
}

/// Scoped connection probe payload for a single BYOK channel
/// (`POST /api/micro/byok/image/verify` or `POST /api/micro/byok/text/verify`).
#[derive(Debug, Clone, Deserialize, Default)]
pub struct ByokChannelVerifyRequest {
    pub provider_id: Option<String>,
    pub api_key: Option<String>,
    pub base_url: Option<String>,
    pub model: Option<String>,
}

/// Request payload to submit a user-authored experience overview for a BYOK model
/// (`POST /api/micro/byok/experiences`).
#[derive(Debug, Clone, Deserialize)]
pub struct CreateByokModelExperienceRequest {
    pub channel: ByokChannel,
    pub provider_id: String,
    pub model_id: String,
    pub author: Option<String>,
    pub rating: u8,
    pub headline: String,
    pub experience_notes: String,
    pub prompt_tip: Option<String>,
    #[serde(default)]
    pub best_for_tags: Vec<String>,
}

/// Indexed image entry stored in the operational SigLIP 2 shared image-text space.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndexedCrossModalAsset {
    pub image_id: String,
    pub label: String,
    pub contract: CrossModalSpaceContract,
    pub global_embedding: Vec<f32>,
    pub regions: Vec<LearnedRegionEmbedding>,
}

/// Single ranked hit returned by `POST /api/micro/aci/cross-modal-search`.
#[derive(Debug, Clone, Serialize)]
pub struct CrossModalSearchHit {
    pub rank: usize,
    pub image_id: String,
    pub label: String,
    pub global_cosine: f32,
    pub region_maxsim: f32,
    pub feedback_delta: f32,
    pub final_score: f32,
    pub best_region_match: Option<LearnedRegionMatch>,
}

/// Complete response from `POST /api/micro/aci/cross-modal-search`.
#[derive(Debug, Clone, Serialize)]
pub struct CrossModalSearchResponse {
    pub query: String,
    pub session_id: Option<String>,
    pub spatial_target: SpatialTargetZone,
    pub contract: CrossModalSpaceContract,
    pub query_cache_hit: bool,
    pub query_encode_ms: u64,
    pub total_indexed: usize,
    pub session_feedback_applied: usize,
    pub results: Vec<CrossModalSearchHit>,
}

/// Core orchestrator for reverse image prompting (pseudo-inference) and hybrid
/// `gpt-image-2.6-sunburst` + `gpt-6-luna` + Traditional ML interactive compositions using
/// embedded HEAV3NS-MICRO.
#[derive(Clone)]
pub struct PseudoInferenceEngine {
    index: SharedState<Arc<InvertedWeightIndex>>,
    semantic_accel: SharedState<Arc<CorpusSemanticAccelerator>>,
    bridge: MicroRuntimeBridge,
    kernel: GalxLookupKernel,
    capability: Arc<AlphaCapabilityAdapter>,
    data_dir: Option<PathBuf>,
    progress: SharedState<BuildProgress>,
    provider_router: ByokProviderRouter,
    vision_client: PretrainedVisionClient,
    sunburst_config: SharedState<SunburstClientConfig>,
    text_byok_config: SharedState<SunburstClientConfig>,
    byok_verification: SharedState<ByokVerificationState>,
    text_byok_verification: SharedState<ByokVerificationState>,
    default_hybrid_mode: SharedState<HybridExecutionMode>,
    default_luna_policy: SharedState<LunaEscalationPolicy>,
    hybrid_telemetry: SharedState<HybridTelemetry>,
    luna_response_cache: Arc<EpochBoundedLru<crate::domain::LunaCreativeAdvice>>,
    feedback_log: SharedState<Vec<RelevanceFeedbackEntry>>,
    model_experiences: SharedState<Vec<ByokModelExperienceReview>>,
    cross_modal_index: SharedState<Vec<IndexedCrossModalAsset>>,
}

impl PseudoInferenceEngine {
    /// Creates a new `PseudoInferenceEngine` and bootstraps its weight model:
    /// - If `data_dir` has a `GLXW` weight cache, loads it immediately.
    /// - Else if `data_dir` has `r2/lookup/shards`, builds weights directly from shards in a background thread.
    /// - Else builds weights eagerly from `D1Ledger` (ideal for `--in-memory` and tests).
    pub fn new(kernel: GalxLookupKernel, data_dir: Option<PathBuf>) -> Self {
        let capability = kernel.capability().clone();
        let mut initial_image_cfg = SunburstClientConfig::default_for_channel(ByokChannel::Image);
        let mut initial_text_cfg = SunburstClientConfig::default_for_channel(ByokChannel::Text);
        let mut initial_mode = HybridExecutionMode::Hybrid;
        let mut initial_luna_policy = LunaEscalationPolicy::Auto;

        if let Some(ref dir) = data_dir {
            if let Ok(Some(vault)) = load_byok_vault(dir) {
                if !vault.image.provider_id.trim().is_empty() {
                    initial_image_cfg.provider_id =
                        normalize_byok_provider_id(&vault.image.provider_id);
                }
                if !vault.image.base_url.trim().is_empty() {
                    initial_image_cfg.base_url = vault
                        .image
                        .base_url
                        .trim()
                        .trim_end_matches('/')
                        .to_string();
                }
                if !vault.image.model.trim().is_empty() {
                    initial_image_cfg.model = vault.image.model.trim().to_string();
                }
                if let Some(secret) = vault.image.api_key {
                    initial_image_cfg.api_key = Some(secret);
                    initial_image_cfg.key_source = ByokKeySource::Vault;
                    initial_image_cfg.persisted = true;
                }

                if !vault.text.provider_id.trim().is_empty() {
                    initial_text_cfg.provider_id =
                        normalize_byok_provider_id(&vault.text.provider_id);
                }
                if !vault.text.base_url.trim().is_empty() {
                    initial_text_cfg.base_url =
                        vault.text.base_url.trim().trim_end_matches('/').to_string();
                }
                if !vault.text.model.trim().is_empty() {
                    let m = vault.text.model.trim().to_string();
                    initial_text_cfg.model = m.clone();
                    initial_text_cfg.luna_model = m.clone();
                    initial_image_cfg.luna_model = m;
                }
                if let Some(secret) = vault.text.api_key {
                    initial_text_cfg.api_key = Some(secret);
                    initial_text_cfg.key_source = ByokKeySource::Vault;
                    initial_text_cfg.persisted = true;
                }

                initial_mode = vault.default_mode;
                initial_luna_policy = vault.default_luna_policy;
            }
        }

        let initial_reviews = data_dir
            .as_deref()
            .map(load_byok_model_reviews)
            .unwrap_or_default();

        let engine = Self {
            index: SharedState::new(Arc::new(InvertedWeightIndex::default())),
            semantic_accel: SharedState::new(Arc::new(CorpusSemanticAccelerator::default())),
            bridge: MicroRuntimeBridge::with_persistence(data_dir.as_deref()),
            kernel,
            capability,
            data_dir: data_dir.clone(),
            progress: SharedState::new(BuildProgress {
                state: "initializing".to_string(),
                ..Default::default()
            }),
            provider_router: ByokProviderRouter::new(),
            vision_client: PretrainedVisionClient::new(),
            sunburst_config: SharedState::new(initial_image_cfg),
            text_byok_config: SharedState::new(initial_text_cfg),
            byok_verification: SharedState::new(ByokVerificationState::default()),
            text_byok_verification: SharedState::new(ByokVerificationState::default()),
            default_hybrid_mode: SharedState::new(initial_mode),
            default_luna_policy: SharedState::new(initial_luna_policy),
            hybrid_telemetry: SharedState::new(HybridTelemetry::default()),
            luna_response_cache: Arc::new(EpochBoundedLru::new(128, 2 * 1024 * 1024)),
            feedback_log: SharedState::new(Vec::new()),
            model_experiences: SharedState::new(initial_reviews),
            cross_modal_index: SharedState::new(Vec::new()),
        };

        if let Some(dir) = data_dir {
            let shards_dir = dir.join("r2").join("lookup").join("shards");
            let cache_exists = weight_cache_path(&dir).exists();

            if cache_exists || shards_dir.exists() {
                // Seed immediately with whatever is in D1 if small, then load/build full shard weights in background.
                let engine_bg = engine.clone();
                let max_shards_env = std::env::var("DREAMBEES_WEIGHT_MAX_SHARDS")
                    .ok()
                    .and_then(|v| v.parse::<usize>().ok());
                std::thread::spawn(move || {
                    if let Ok(Some(cached)) = load_cached_weights(&dir) {
                        let doc_count = cached.docs.len();
                        let shard_count = cached.total_shards_loaded;
                        let accel = Arc::new(CorpusSemanticAccelerator::build(&cached.docs));
                        *engine_bg.index.write() = Arc::new(cached);
                        *engine_bg.semantic_accel.write() = accel;
                        engine_bg.capability.bump_weight_epoch();
                        let mut p = engine_bg.progress.write();
                        p.state = "ready".to_string();
                        p.shards_processed = shard_count;
                        p.shards_total = shard_count;
                        p.docs_indexed_so_far = doc_count;
                        p.last_error = None;
                        return;
                    }
                    let _ = engine_bg.rebuild_weights_sync(max_shards_env, true);
                });
                return engine;
            }
        }

        // In-memory / test mode: build synchronously from D1Ledger assets
        let _ = engine.rebuild_weights_from_ledger();
        engine
    }

    pub fn runtime_label() -> &'static str {
        "HEAV3NS-MICRO v1.0.3 · Zero-LLM Traditional ML"
    }

    /// Rebuilds the inverted weight index directly from `D1Ledger` media assets.
    pub fn rebuild_weights_from_ledger(&self) -> Result<WeightIndexStats, FabricError> {
        let started = Instant::now();
        let assets = self.kernel.list_assets(None);
        let mut builder = WeightIndexBuilder::new(WeightModelConfig::default());
        for asset in &assets {
            builder.ingest_record(0, asset);
        }
        let built = builder.finalize(started.elapsed().as_millis() as u64);
        let stats = built.stats();
        let accel = Arc::new(CorpusSemanticAccelerator::build(&built.docs));
        *self.index.write() = Arc::new(built);
        *self.semantic_accel.write() = accel;
        self.capability.bump_weight_epoch();
        let mut p = self.progress.write();
        p.state = if stats.total_docs > 0 {
            "ready".to_string()
        } else {
            "empty".to_string()
        };
        p.shards_processed = stats.total_shards_loaded;
        p.shards_total = stats.total_shards_loaded;
        p.docs_indexed_so_far = stats.total_docs;
        p.last_error = None;
        Ok(stats)
    }

    /// Synchronously builds weights directly from R2 `GLXB` shards (falling back to D1 if no shards exist)
    /// and optionally saves the compressed `GLXW` cache.
    pub fn rebuild_weights_sync(
        &self,
        max_shards: Option<usize>,
        persist_cache: bool,
    ) -> Result<WeightIndexStats, FabricError> {
        {
            let mut p = self.progress.write();
            p.state = "building".to_string();
            p.shards_processed = 0;
            p.shards_total = 0;
            p.docs_indexed_so_far = 0;
            p.last_error = None;
        }

        let Some(ref dir) = self.data_dir else {
            return self.rebuild_weights_from_ledger();
        };
        let shards_dir = dir.join("r2").join("lookup").join("shards");
        if !shards_dir.exists() {
            return self.rebuild_weights_from_ledger();
        }

        let progress_handle = self.progress.clone();
        let built = build_weights_from_r2_shards(dir, max_shards, move |done, total, docs| {
            let mut p = progress_handle.write();
            p.shards_processed = done;
            p.shards_total = total;
            p.docs_indexed_so_far = docs;
        });

        match built {
            Ok(index) => {
                if persist_cache && !index.docs.is_empty() {
                    let _ = save_cached_weights(dir, &index);
                }
                let stats = index.stats();
                let accel = Arc::new(CorpusSemanticAccelerator::build(&index.docs));
                *self.index.write() = Arc::new(index);
                *self.semantic_accel.write() = accel;
                self.capability.bump_weight_epoch();
                let mut p = self.progress.write();
                p.state = "ready".to_string();
                p.shards_processed = stats.total_shards_loaded;
                p.shards_total = stats.total_shards_loaded;
                p.docs_indexed_so_far = stats.total_docs;
                p.last_error = None;
                Ok(stats)
            }
            Err(err) => {
                let mut p = self.progress.write();
                p.state = "error".to_string();
                p.last_error = Some(err.to_string());
                Err(err)
            }
        }
    }

    /// Spawns a non-blocking background rebuild of shard weights.
    pub fn trigger_rebuild_async(&self, max_shards: Option<usize>) -> WeightEngineStatus {
        let already_building = self.progress.read().state == "building";
        if !already_building {
            let engine = self.clone();
            std::thread::spawn(move || {
                let _ = engine.rebuild_weights_sync(max_shards, true);
            });
        }
        self.weights_status()
    }

    pub fn weights_status(&self) -> WeightEngineStatus {
        let stats = self.index.read().stats();
        let prog = self.progress.read().clone();
        let cache_available = self
            .data_dir
            .as_deref()
            .map(|d| weight_cache_path(d).exists())
            .unwrap_or(false);
        WeightEngineStatus {
            state: if prog.state.is_empty() {
                if stats.total_docs > 0 {
                    "ready".to_string()
                } else {
                    "empty".to_string()
                }
            } else {
                prog.state
            },
            runtime: Self::runtime_label().to_string(),
            zero_llm: true,
            shards_processed: prog.shards_processed,
            shards_total: prog.shards_total,
            docs_indexed_so_far: prog.docs_indexed_so_far.max(stats.total_docs),
            cache_available,
            last_error: prog.last_error,
            stats,
        }
    }

    pub fn available_styles(&self) -> Vec<StyleCollectionItem> {
        self.index.read().available_styles()
    }

    pub fn available_moods(&self) -> Vec<MoodCollectionItem> {
        self.index.read().available_moods()
    }

    pub fn create_session(&self, title: Option<String>) -> MicroSession {
        self.bridge.create_session(title)
    }

    pub fn list_sessions(&self) -> Vec<MicroSessionSummary> {
        self.bridge.list_sessions()
    }

    pub fn get_session(&self, session_id: &str) -> Result<MicroSession, FabricError> {
        self.bridge
            .get_session(session_id)
            .ok_or_else(|| FabricError::NotFound(format!("micro session '{session_id}' not found")))
    }

    pub fn delete_session(&self, session_id: &str) -> Result<(), FabricError> {
        if self.bridge.delete_session(session_id) {
            Ok(())
        } else {
            Err(FabricError::NotFound(format!(
                "micro session '{session_id}' not found"
            )))
        }
    }

    pub fn rename_session(
        &self,
        session_id: &str,
        title: String,
    ) -> Result<MicroSession, FabricError> {
        self.bridge.rename_session(session_id, title)
    }

    pub fn revert_session_to_turn(
        &self,
        session_id: &str,
        turn_id: &str,
    ) -> Result<MicroSession, FabricError> {
        self.bridge.revert_to_turn(session_id, turn_id)
    }

    /// Executes a complete zero-LLM HEAV3NS-MICRO pseudo-inference turn:
    /// `Prompt -> Normalize & Expand -> Direct Shard Weight Scoring -> Dedup & MMR -> Present Image`.
    pub fn infer(
        &self,
        req: PseudoInferenceRequest,
    ) -> Result<PseudoInferenceResponse, FabricError> {
        let started = Instant::now();
        let prompt = req.prompt.trim().to_string();
        if prompt.is_empty() {
            return Err(FabricError::BadRequest(
                "prompt must not be empty".to_string(),
            ));
        }

        // Ensure or create HEAV3NS-MICRO session
        let session = match req.session_id.as_deref() {
            Some(sid) if !sid.trim().is_empty() => match self.bridge.get_session(sid) {
                Some(existing) => existing,
                None => self.bridge.create_session(None),
            },
            _ => self.bridge.create_session(None),
        };

        let refine_with_context =
            req.refine_from_session.unwrap_or(false) && !session.turns.is_empty();
        let context_terms = if refine_with_context {
            self.bridge.build_refinement_context(&session.session_id)
        } else {
            Vec::new()
        };

        let prompt_tokens_est = estimate_text_tokens(&prompt);
        let mut walkthrough = Vec::with_capacity(5);

        // If the weight index is empty (e.g., new assets were upserted in D1 during tests), refresh from D1
        let index_arc = {
            let current = self.index.read().clone();
            if current.docs.is_empty() && self.progress.read().state != "building" {
                let _ = self.rebuild_weights_from_ledger();
                self.index.read().clone()
            } else {
                current
            }
        };

        let step1_start = Instant::now();
        let query_params = WeightedQueryParams {
            prompt: prompt.clone(),
            context_terms: context_terms.clone(),
            limit: req.limit.unwrap_or(9).clamp(1, 32),
            deduplicate: req.deduplicate.unwrap_or(true),
            diversity_lambda: req.diversity_lambda.unwrap_or(0.78).clamp(0.15, 1.0),
            source_filter: req.source_filter.clone(),
            aspect_ratio: req.aspect_ratio.clone(),
            style: req.style.clone(),
            mood: req.mood.clone(),
        };
        let step1_ms = step1_start.elapsed().as_millis() as u64;

        let infer_start = Instant::now();
        let output = index_arc.infer(&query_params)?;
        let infer_ms = infer_start.elapsed().as_millis() as u64;

        walkthrough.push(MicroRuntimeBridge::trace_step(
            "normalize",
            EngineProgressPhase::Planning,
            EngineProgressStatus::Completed,
            "Prompt Normalization & Tokenization",
            format!(
                "{} tokens extracted (~{} est. tokens){}",
                output.normalized_tokens.len(),
                prompt_tokens_est,
                if refine_with_context {
                    format!(
                        ", merged {} prior session refinement terms",
                        context_terms.len()
                    )
                } else {
                    String::new()
                }
            ),
            step1_ms,
        ));

        walkthrough.push(MicroRuntimeBridge::trace_step(
            "concepts",
            EngineProgressPhase::Planning,
            EngineProgressStatus::Completed,
            "Visual Ontology & Bigram Expansion",
            format!(
                "{} canonical visual concepts, {} phrase bigrams, {} fuzzy typo recoveries",
                output.expanded_concepts.len(),
                output.bigrams.len(),
                output.fuzzy_recoveries.len()
            ),
            0,
        ));

        walkthrough.push(MicroRuntimeBridge::trace_step(
            "shard_weights",
            EngineProgressPhase::Tool,
            EngineProgressStatus::Completed,
            "Direct Shard Weight Scoring (Zero-LLM)",
            format!(
                "Scored {} candidates across {} unique assets ({} GLXB shards) via BM25F + Cosine + Concept IDF",
                output.candidates_scored, output.total_indexed_docs, output.total_shards_loaded
            ),
            infer_ms,
        ));

        walkthrough.push(MicroRuntimeBridge::trace_step(
            "dedup_mmr",
            EngineProgressPhase::Verifying,
            EngineProgressStatus::Completed,
            "Deduplication & MMR Diversity Rerank",
            format!(
                "Collapsed {} exact/near duplicates; selected top {} diverse matches (lambda={:.2})",
                output.duplicates_collapsed,
                output.results.len(),
                query_params.diversity_lambda
            ),
            0,
        ));

        let mut results = output.results;
        let hero = if results.is_empty() {
            None
        } else {
            Some(results.remove(0))
        };

        let total_ms = started.elapsed().as_millis() as u64;
        walkthrough.push(MicroRuntimeBridge::trace_step(
            "present",
            EngineProgressPhase::Responding,
            EngineProgressStatus::Completed,
            "Present Reverse-Prompted Image",
            match &hero {
                Some(h) => format!(
                    "Hero asset {} ({:.1}% likeness) from {} shard #{:04}",
                    h.image_id, h.likeness_pct, h.source_provider, h.shard_id
                ),
                None => "No matching shard asset exceeded similarity threshold".to_string(),
            },
            total_ms,
        ));

        let turn = MicroInferenceTurn {
            turn_id: format!("mt_{}", uuid::Uuid::new_v4().simple()),
            prompt,
            refined_with_context: refine_with_context,
            prompt_tokens_est,
            latency_ms: total_ms,
            candidates_scored: output.candidates_scored,
            duplicates_collapsed: output.duplicates_collapsed,
            total_indexed_docs: output.total_indexed_docs,
            total_shards_loaded: output.total_shards_loaded,
            normalized_tokens: output.normalized_tokens,
            expanded_concepts: output.expanded_concepts,
            bigrams: output.bigrams,
            fuzzy_recoveries: output.fuzzy_recoveries,
            hero,
            alternatives: results,
            walkthrough,
            execution_backend: Some("local_traditional_ml".to_string()),
            assistant_reply: None,
            composition: None,
            cost_breakdown: None,
            refinement_suggestions: Vec::new(),
            creative_intent: None,
            composition_diff: Vec::new(),
            learned_prompt_boosts: Vec::new(),
            corpus_density: None,
            llm_escalated: false,
            llm_model: None,
            escalation_reason: None,
            created_at: Utc::now(),
        };

        let updated_session = self.bridge.record_turn(&session.session_id, turn.clone())?;
        let weights_state = self.progress.read().state.clone();

        Ok(PseudoInferenceResponse {
            session_id: updated_session.session_id,
            session_title: updated_session.title,
            session_fingerprint: updated_session.session_fingerprint,
            runtime: Self::runtime_label().to_string(),
            zero_llm: true,
            turn,
            weights_state,
        })
    }

    /// Returns the workspace data directory (used to serve locally saved PNG compositions).
    pub fn data_dir(&self) -> Option<&PathBuf> {
        self.data_dir.as_ref()
    }

    /// Returns a cheap `Arc` handle to the current `InvertedWeightIndex` (for tests & benchmarks).
    pub fn index_snapshot(&self) -> Arc<InvertedWeightIndex> {
        self.index.read().clone()
    }

    /// Runs ACI Creative Discovery (`More like this`, `Less like this`, exclusions, vector steering).
    pub fn aci_discover(&self, req: &AciDiscoveryQuery) -> Result<AciDiscoveryResult, FabricError> {
        let index_arc = self.index.read().clone();
        let accel_arc = self.semantic_accel.read().clone();
        if accel_arc.doc_embeddings.len() == index_arc.docs.len() {
            AciDiscoveryEngine::discover_accelerated(&index_arc, &accel_arc, req)
        } else {
            AciDiscoveryEngine::discover(&index_arc, req)
        }
    }

    /// Runs Google Lens-style Image-to-Image visual/semantic similarity across indexed shards.
    pub fn aci_find_similar(
        &self,
        image_id: &str,
        limit: usize,
    ) -> Result<SimilarImagesResult, FabricError> {
        let index_arc = self.index.read().clone();
        let accel_arc = self.semantic_accel.read().clone();
        if accel_arc.doc_embeddings.len() == index_arc.docs.len() {
            AciDiscoveryEngine::find_similar_images_accelerated(
                &index_arc, &accel_arc, image_id, limit,
            )
        } else {
            AciDiscoveryEngine::find_similar_images(&index_arc, image_id, limit)
        }
    }

    /// Extracts a provenance-separated `VisualUnderstandingRecord` for an indexed image in O(1).
    pub fn aci_understand_image(
        &self,
        image_id: &str,
    ) -> Result<VisualUnderstandingRecord, FabricError> {
        let index_arc = self.index.read().clone();
        let accel_arc = self.semantic_accel.read().clone();
        let doc = if accel_arc.doc_embeddings.len() == index_arc.docs.len() {
            accel_arc
                .doc_index(image_id)
                .and_then(|idx| index_arc.docs.get(idx))
        } else {
            index_arc.docs.iter().find(|d| d.image_id == image_id)
        }
        .ok_or_else(|| {
            FabricError::NotFound(format!("image '{image_id}' not found in weight index"))
        })?;
        Ok(VisualUnderstandingExtractor::analyze_doc(doc))
    }

    /// Runs the reproducible 4-strategy scientific comparative evaluation (`KeywordOnly` vs
    /// `EmbeddingOnly` vs `Hybrid` vs `HybridWithRerank`).
    pub fn aci_run_eval(&self, k: usize) -> AciComparativeEvalReport {
        AciRetrievalEvaluator::run_standard_benchmark(k)
    }

    /// Runs ZENITH 2.0 Composed Image Retrieval (CIR) + Multi-Vector `MaxSim` + Adaptive Planner.
    pub fn aci_compose_retrieve(
        &self,
        req: &ComposedRetrievalRequest,
    ) -> Result<ComposedRetrievalResult, FabricError> {
        let index_arc = self.index.read().clone();
        let accel_arc = self.semantic_accel.read().clone();
        if accel_arc.doc_embeddings.len() == index_arc.docs.len() {
            ComposedRetrievalEngine::retrieve_accelerated(&index_arc, &accel_arc, req)
        } else {
            ComposedRetrievalEngine::retrieve(&index_arc, req)
        }
    }

    /// Runs the ZENITH 2.0 Ablation Benchmark comparing `single_vector_global` vs
    /// `multi_vector_late_interaction` vs `zenith2_adaptive_composed`.
    pub fn aci_run_ablation(&self, k: usize) -> Zenith2AblationReport {
        AciRetrievalEvaluator::run_zenith2_ablation_benchmark(k)
    }

    /// Runs the non-saturated ZENITH 3.0 Hard-Negative & Pixel-Grounded Benchmark.
    pub fn aci_run_zenith3_eval(&self, k: usize) -> Zenith3HardEvalReport {
        AciRetrievalEvaluator::run_zenith3_hard_benchmark(k)
    }

    /// Runs the ZENITH 4.0 Forensic Audit (hard negatives + quantization error + spatial fidelity).
    pub fn aci_run_zenith4_audit(&self, k: usize) -> Zenith4AuditReport {
        AciRetrievalEvaluator::run_zenith4_audit(k)
    }

    /// Reports the active vision backbone status and embedding space compatibility contract.
    pub fn aci_vision_status(&self) -> VisionBackboneStatus {
        let cfg = self.text_byok_config.read().clone();
        self.vision_client.status(&cfg)
    }

    /// Reports the formal ZENITH 6.0 cross-modal & region-aware capability status.
    pub fn aci_cross_modal_status(&self) -> CrossModalBackboneStatus {
        self.vision_client.cross_modal_status()
    }

    /// Runs ZENITH 6.0 5-region learned Apple Vision ANE encoding (`--regions`) + RGB pixel cross-check.
    pub async fn aci_encode_image_regions(
        &self,
        image_base64: &str,
        caption: Option<&str>,
    ) -> Result<
        (
            Option<PretrainedImageEncoding>,
            Option<PixelVisualEvidence>,
            Option<PixelCaptionAlignment>,
            bool,
            Option<String>,
        ),
        FabricError,
    > {
        use base64::Engine as _;
        let trimmed = image_base64.trim();
        let cleaned = trimmed
            .split_once(";base64,")
            .map(|(_, b)| b)
            .unwrap_or(trimmed);
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(cleaned)
            .map_err(|e| FabricError::BadRequest(format!("invalid base64 image: {e}")))?;

        let (pretrained, used_fallback, fallback_reason) = match self
            .vision_client
            .encode_image_bytes_with_regions(&bytes)
            .await
        {
            Ok(enc) => (Some(enc), false, None),
            Err(err) => (None, true, Some(err.to_string())),
        };

        let pixel_evidence = RgbImageFrame::from_png_bytes(&bytes)
            .ok()
            .map(|frame| PixelVisualEncoder.encode_pixels(&frame).evidence);

        let alignment = match (
            &pixel_evidence,
            caption.map(str::trim).filter(|c| !c.is_empty()),
        ) {
            (Some(ev), Some(cap)) => Some(verify_pixel_caption_alignment(ev, cap)),
            _ => None,
        };

        Ok((
            pretrained,
            pixel_evidence,
            alignment,
            used_fallback,
            fallback_reason,
        ))
    }

    /// Records explicit user relevance feedback isolated by session.
    pub fn record_relevance_feedback(
        &self,
        session_id: String,
        image_id: String,
        kind: RelevanceFeedbackKind,
        note: Option<String>,
        is_persistent_preference: bool,
    ) -> Result<RelevanceFeedbackEntry, FabricError> {
        if image_id.trim().is_empty() {
            return Err(FabricError::BadRequest(
                "image_id must not be empty".to_string(),
            ));
        }
        let entry = RelevanceFeedbackEntry {
            feedback_id: format!("fb_{}", uuid::Uuid::new_v4().simple()),
            session_id: if session_id.trim().is_empty() {
                "default".to_string()
            } else {
                session_id.trim().to_string()
            },
            image_id: image_id.trim().to_string(),
            kind,
            note: note.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()),
            is_persistent_preference,
            created_at: Utc::now().to_rfc3339(),
        };
        let mut guard = self.feedback_log.write();
        if guard.len() >= 1024 {
            guard.remove(0);
        }
        guard.push(entry.clone());
        Ok(entry)
    }

    /// Lists recorded relevance feedback entries, optionally filtered by `session_id`.
    pub fn list_relevance_feedback(&self, session_id: Option<&str>) -> Vec<RelevanceFeedbackEntry> {
        let guard = self.feedback_log.read();
        match session_id.map(str::trim).filter(|s| !s.is_empty()) {
            Some(sid) => guard
                .iter()
                .filter(|f| f.session_id == sid)
                .cloned()
                .collect(),
            None => guard.clone(),
        }
    }

    /// Indexes a real image (base64 PNG/JPEG) into the operational SigLIP 2 shared image-text
    /// & 5-region space (`POST /api/micro/aci/cross-modal-index`).
    pub async fn aci_index_cross_modal_image(
        &self,
        image_id: String,
        label: String,
        image_base64: &str,
    ) -> Result<(String, usize, usize, u64, bool, CrossModalSpaceContract), FabricError> {
        let id = image_id.trim().to_string();
        if id.is_empty() {
            return Err(FabricError::BadRequest(
                "image_id must not be empty".to_string(),
            ));
        }
        let encoded = self
            .vision_client
            .embed_image_regions_cross_modal(image_base64)
            .await?;
        let dims = encoded.dimensions;
        let region_count = encoded.regions.len();
        let latency_ms = encoded.latency_ms;
        let cache_hit = encoded.cache_hit;
        let contract = encoded.contract.clone();

        let asset = IndexedCrossModalAsset {
            image_id: id.clone(),
            label: label.trim().to_string(),
            contract: encoded.contract,
            global_embedding: encoded.embedding,
            regions: encoded.regions,
        };
        {
            let mut guard = self.cross_modal_index.write();
            if let Some(existing) = guard.iter_mut().find(|a| a.image_id == id) {
                *existing = asset;
            } else {
                guard.push(asset);
            }
        }
        Ok((id, dims, region_count, latency_ms, cache_hit, contract))
    }

    /// Executes genuine cross-modal natural-language retrieval against indexed real images
    /// using live SigLIP 2 (`POST /embed-text`), 5-region spatial `MaxSim`, strict
    /// `CrossModalSpaceContract` validation, and session-isolated relevance feedback reranking.
    pub async fn aci_cross_modal_search(
        &self,
        query: &str,
        session_id: Option<&str>,
        limit: usize,
    ) -> Result<CrossModalSearchResponse, FabricError> {
        let q_enc = self.vision_client.embed_text_cross_modal(query).await?;
        let spatial_target = infer_spatial_target_zone(query);
        let top_k = limit.clamp(1, 32);

        let indexed = self.cross_modal_index.read().clone();
        let total_indexed = indexed.len();

        // Collect session-isolated feedback ONLY for this session (zero cross-session leak)
        let session_fb: Vec<RelevanceFeedbackEntry> =
            match session_id.map(str::trim).filter(|s| !s.is_empty()) {
                Some(sid) => self
                    .feedback_log
                    .read()
                    .iter()
                    .filter(|f| f.session_id == sid)
                    .cloned()
                    .collect(),
                None => Vec::new(),
            };

        let query_region = vec![LearnedRegionEmbedding {
            region_name: "text_query".to_string(),
            bbox: [0.0, 0.0, 1.0, 1.0],
            dimensions: q_enc.dimensions,
            embedding: q_enc.embedding.clone(),
            semantic_labels: Vec::new(),
        }];

        let mut scored: Vec<CrossModalSearchHit> = Vec::with_capacity(indexed.len());
        for asset in &indexed {
            // Strict contract check: never silently compare incompatible embedding spaces
            if q_enc.contract.assert_compatible(&asset.contract).is_err() {
                continue;
            }
            let mut dot = 0.0f64;
            for (&a, &b) in q_enc.embedding.iter().zip(asset.global_embedding.iter()) {
                dot += f64::from(a) * f64::from(b);
            }
            let global_cos = (dot as f32).clamp(-1.0, 1.0);

            let (region_maxsim, matches) = if !asset.regions.is_empty() {
                region_aware_learned_maxsim(&query_region, &asset.regions, spatial_target)?
            } else {
                (global_cos.max(0.0), Vec::new())
            };

            // Session-isolated feedback reranking delta
            let mut fb_delta = 0.0f32;
            for fb in &session_fb {
                if fb.image_id == asset.image_id {
                    match fb.kind {
                        RelevanceFeedbackKind::Reject | RelevanceFeedbackKind::LessLikeThis => {
                            fb_delta -= 0.25;
                        }
                        RelevanceFeedbackKind::Accept
                        | RelevanceFeedbackKind::MoreLikeThis
                        | RelevanceFeedbackKind::PreserveStyle => {
                            fb_delta += 0.15;
                        }
                    }
                } else if let Some(anchor) = indexed.iter().find(|a| a.image_id == fb.image_id) {
                    let mut sim = 0.0f64;
                    for (&x, &y) in asset
                        .global_embedding
                        .iter()
                        .zip(anchor.global_embedding.iter())
                    {
                        sim += f64::from(x) * f64::from(y);
                    }
                    let sim_f = (sim as f32).clamp(0.0, 1.0);
                    match fb.kind {
                        RelevanceFeedbackKind::Accept
                        | RelevanceFeedbackKind::MoreLikeThis
                        | RelevanceFeedbackKind::PreserveStyle => {
                            fb_delta += 0.10 * sim_f;
                        }
                        RelevanceFeedbackKind::Reject | RelevanceFeedbackKind::LessLikeThis => {
                            fb_delta -= 0.08 * sim_f;
                        }
                    }
                }
            }

            // Explicit fusion: when spatial target is specified, weight region MaxSim higher
            let base_score = if spatial_target != SpatialTargetZone::Any {
                0.45 * global_cos + 0.55 * region_maxsim
            } else {
                0.65 * global_cos + 0.35 * region_maxsim
            };
            let final_score = base_score + fb_delta;

            scored.push(CrossModalSearchHit {
                rank: 0,
                image_id: asset.image_id.clone(),
                label: asset.label.clone(),
                global_cosine: (global_cos * 10_000.0).round() / 10_000.0,
                region_maxsim: (region_maxsim * 10_000.0).round() / 10_000.0,
                feedback_delta: (fb_delta * 10_000.0).round() / 10_000.0,
                final_score: (final_score * 10_000.0).round() / 10_000.0,
                best_region_match: matches.into_iter().next(),
            });
        }

        scored.sort_by(|a, b| {
            b.final_score
                .total_cmp(&a.final_score)
                .then_with(|| a.image_id.cmp(&b.image_id))
        });
        scored.truncate(top_k);
        for (i, hit) in scored.iter_mut().enumerate() {
            hit.rank = i + 1;
        }

        Ok(CrossModalSearchResponse {
            query: query.trim().to_string(),
            session_id: session_id.map(ToOwned::to_owned),
            spatial_target,
            contract: q_enc.contract,
            query_cache_hit: q_enc.cache_hit,
            query_encode_ms: q_enc.latency_ms,
            total_indexed,
            session_feedback_applied: session_fb.len(),
            results: scored,
        })
    }

    /// Runs ZENITH 5.0 Hybrid Pretrained (`apple-vision-featureprint-v2`) + RGB Pixel-Native
    /// analysis on actual image bytes with explicit fallback reporting (never silent substitution).
    pub async fn aci_encode_hybrid_image(
        &self,
        image_base64: &str,
        caption: Option<&str>,
    ) -> Result<
        (
            Option<PretrainedImageEncoding>,
            Option<PixelVisualEvidence>,
            Option<PixelCaptionAlignment>,
            bool,
            Option<String>,
        ),
        FabricError,
    > {
        use base64::Engine as _;
        let trimmed = image_base64.trim();
        let cleaned = trimmed
            .split_once(";base64,")
            .map(|(_, b)| b)
            .unwrap_or(trimmed);
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(cleaned)
            .map_err(|e| FabricError::BadRequest(format!("invalid base64 image: {e}")))?;

        let (pretrained, used_fallback, fallback_reason) = match self
            .vision_client
            .encode_image_bytes_pretrained(&bytes)
            .await
        {
            Ok(enc) => (Some(enc), false, None),
            Err(err) => (None, true, Some(err.to_string())),
        };

        // Complementary deterministic RGB pixel cross-check (for PNG inputs)
        let pixel_evidence = RgbImageFrame::from_png_bytes(&bytes)
            .ok()
            .map(|frame| PixelVisualEncoder.encode_pixels(&frame).evidence);

        let alignment = match (
            &pixel_evidence,
            caption.map(str::trim).filter(|c| !c.is_empty()),
        ) {
            (Some(ev), Some(cap)) => Some(verify_pixel_caption_alignment(ev, cap)),
            _ => None,
        };

        Ok((
            pretrained,
            pixel_evidence,
            alignment,
            used_fallback,
            fallback_reason,
        ))
    }

    /// Decodes a real PNG image from base64 bytes, extracts 4x4 pixel-native patch tokens
    /// & VISTA `int8` compression stats, and checks pixel-vs-caption alignment if a caption is given.
    pub fn aci_analyze_png_pixels(
        &self,
        png_base64: &str,
        caption: Option<&str>,
    ) -> Result<
        (
            PixelVisualEvidence,
            usize,
            usize,
            Option<PixelCaptionAlignment>,
        ),
        FabricError,
    > {
        use base64::Engine as _;
        let cleaned = png_base64
            .trim()
            .strip_prefix("data:image/png;base64,")
            .unwrap_or(png_base64.trim());
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(cleaned)
            .map_err(|e| FabricError::BadRequest(format!("invalid base64 PNG: {e}")))?;
        let frame = RgbImageFrame::from_png_bytes(&bytes)?;
        let rep = PixelVisualEncoder.encode_pixels(&frame);
        let alignment = caption
            .map(str::trim)
            .filter(|c| !c.is_empty())
            .map(|c| verify_pixel_caption_alignment(&rep.evidence, c));
        Ok((
            rep.evidence,
            rep.raw_patch_count,
            rep.local_tokens.len(),
            alignment,
        ))
    }

    /// Resolves and validates the local filesystem path for a persisted generated PNG artifact.
    pub fn generated_image_path(&self, filename: &str) -> Result<PathBuf, FabricError> {
        let valid = !filename.is_empty()
            && filename.ends_with(".png")
            && filename
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.');
        if !valid || filename.contains("..") {
            return Err(FabricError::BadRequest(
                "invalid generated image filename".to_string(),
            ));
        }
        let dir = self.data_dir.as_deref().ok_or_else(|| {
            FabricError::NotFound("generated image storage unavailable in memory mode".to_string())
        })?;
        Ok(SunburstClient::generated_dir(dir).join(filename))
    }

    /// Reads a locally persisted `gpt-image-2.6-sunburst` PNG artifact by safe filename.
    pub fn read_generated_png(&self, filename: &str) -> Result<Vec<u8>, FabricError> {
        let path = self.generated_image_path(filename)?;
        std::fs::read(&path)
            .map_err(|_| FabricError::NotFound(format!("generated image '{filename}' not found")))
    }

    fn persist_byok_vault_snapshot(&self) -> Result<(), FabricError> {
        let Some(ref dir) = self.data_dir else {
            return Ok(());
        };
        let image_cfg = self.sunburst_config.read().clone();
        let text_cfg = self.text_byok_config.read().clone();
        let persisted_cfg = PersistedByokConfig {
            image: PersistedByokChannel {
                provider_id: image_cfg.provider_id,
                base_url: image_cfg.base_url,
                model: image_cfg.model,
                api_key: if image_cfg.persisted {
                    image_cfg.api_key
                } else {
                    None
                },
            },
            text: PersistedByokChannel {
                provider_id: text_cfg.provider_id,
                base_url: text_cfg.base_url,
                model: text_cfg.luna_model,
                api_key: if text_cfg.persisted {
                    text_cfg.api_key
                } else {
                    None
                },
            },
            default_mode: *self.default_hybrid_mode.read(),
            default_luna_policy: *self.default_luna_policy.read(),
        };
        save_byok_vault(dir, &persisted_cfg)
    }

    /// Returns the registered BYOK provider catalog from `ByokProviderFactory`
    /// (`GET /api/micro/byok/providers`).
    pub fn byok_provider_catalog(
        &self,
        channel: Option<ByokChannel>,
    ) -> Vec<RegisteredProviderSummary> {
        self.provider_router.catalog(channel)
    }

    /// Returns live health telemetry and circuit-breaker status for all registered BYOK providers.
    pub fn byok_router_health(&self) -> Vec<ByokProviderHealth> {
        self.provider_router.all_health_snapshots()
    }

    /// Resets circuit-breaker failure state for a specific provider (or all providers when `None`).
    pub fn reset_byok_router_circuit(&self, provider_id: Option<&str>) -> Vec<ByokProviderHealth> {
        self.provider_router.reset_circuit(provider_id);
        self.provider_router.all_health_snapshots()
    }

    /// Lists aggregated user-authored experience overviews for BYOK models, optionally
    /// filtered by channel, provider_id, and/or model_id.
    pub fn list_byok_model_experiences(
        &self,
        channel: Option<ByokChannel>,
        provider_id: Option<&str>,
        model_id: Option<&str>,
    ) -> Vec<ByokModelExperienceSummary> {
        let guard = self.model_experiences.read();
        aggregate_byok_model_experiences(&guard, channel, provider_id, model_id)
    }

    /// Validates, records, and atomically persists a user-authored experience overview for a BYOK model.
    pub fn record_byok_model_experience(
        &self,
        req: CreateByokModelExperienceRequest,
    ) -> Result<ByokModelExperienceReview, FabricError> {
        let validated = validate_byok_experience_fields(
            &req.provider_id,
            &req.model_id,
            req.author.as_deref(),
            req.rating,
            &req.headline,
            &req.experience_notes,
            req.prompt_tip.as_deref(),
            &req.best_for_tags,
        )?;

        let review = ByokModelExperienceReview {
            review_id: format!("exp_{}", uuid::Uuid::new_v4().simple()),
            channel: req.channel,
            provider_id: validated.provider_id,
            model_id: validated.model_id,
            author: validated.author,
            rating: validated.rating,
            headline: validated.headline,
            experience_notes: validated.experience_notes,
            prompt_tip: validated.prompt_tip,
            best_for_tags: validated.best_for_tags,
            created_at: Utc::now().to_rfc3339(),
        };

        let snapshot = {
            let mut guard = self.model_experiences.write();
            guard.insert(0, review.clone());
            if guard.len() > MAX_BYOK_MODEL_REVIEWS {
                guard.truncate(MAX_BYOK_MODEL_REVIEWS);
            }
            guard.clone()
        };

        if let Some(ref dir) = self.data_dir {
            save_byok_model_reviews(dir, &snapshot)?;
        }

        Ok(review)
    }

    /// Deletes a recorded BYOK model experience review by ID and persists the updated ledger.
    pub fn delete_byok_model_experience(&self, review_id: &str) -> Result<bool, FabricError> {
        let trimmed = review_id.trim();
        if trimmed.is_empty() {
            return Err(FabricError::BadRequest(
                "review_id must not be empty".to_string(),
            ));
        }

        let (removed, snapshot) = {
            let mut guard = self.model_experiences.write();
            let before = guard.len();
            guard.retain(|r| r.review_id != trimmed);
            let removed = guard.len() < before;
            (removed, guard.clone())
        };

        if removed {
            if let Some(ref dir) = self.data_dir {
                save_byok_model_reviews(dir, &snapshot)?;
            }
        }
        Ok(removed)
    }

    /// Returns scoped BYOK status, presets, verification, and telemetry for a single channel
    /// (`GET /api/micro/byok/image` or `GET /api/micro/byok/text`).
    pub fn byok_channel_info(&self, channel: ByokChannel) -> ByokChannelInfo {
        let (cfg, verification, model, pricing) = match channel {
            ByokChannel::Image => {
                let c = self.sunburst_config.read().clone();
                let v = self.byok_verification.read().clone();
                let m = c.model.clone();
                (c, v, m, Some(SunburstPricing::sunburst_v2_6()))
            }
            ByokChannel::Text => {
                let c = self.text_byok_config.read().clone();
                let v = self.text_byok_verification.read().clone();
                let m = LunaClient::resolve_luna_model_for_config(&c);
                (c, v, m, None)
            }
        };
        let route = self.provider_router.describe_route(channel, &cfg);
        let health = self.provider_router.health_snapshot(&route.provider_id);
        let api_key_configured = cfg.api_key.is_some();
        let key_hint = cfg.api_key.as_deref().map(mask_api_key_hint);
        let telemetry = self.hybrid_telemetry.read().clone();

        ByokChannelInfo {
            channel,
            api_base_path: channel.api_base_path().to_string(),
            page_route: channel.page_route().to_string(),
            provider_id: cfg.provider_id,
            model,
            base_url: cfg.base_url,
            api_key_configured,
            key_source: cfg.key_source,
            key_hint,
            persisted: cfg.persisted,
            persistence_available: self.data_dir.is_some(),
            route,
            health,
            verification,
            presets: builtin_byok_presets_for_channel(channel),
            pricing,
            telemetry,
        }
    }

    /// Returns combined overview across both independent Image and Text BYOK channels (`GET /api/micro/byok`).
    pub fn byok_overview(&self) -> ByokOverview {
        let image = self.byok_channel_info(ByokChannel::Image);
        let text = self.byok_channel_info(ByokChannel::Text);
        let default_luna_policy = *self.default_luna_policy.read();
        let capabilities = ByokCapabilities {
            local_ml_ready: true,
            image_generation_ready: image.api_key_configured,
            luna_director_ready: text.api_key_configured
                && default_luna_policy != LunaEscalationPolicy::Off,
            semantic_vision_ready: text.api_key_configured,
        };
        ByokOverview {
            image,
            text,
            capabilities,
        }
    }

    /// Validates and updates one BYOK channel (`image` or `text`) without altering the other channel.
    pub fn update_byok_channel_config(
        &self,
        channel: ByokChannel,
        update: ByokChannelConfigUpdate,
    ) -> Result<ByokChannelInfo, FabricError> {
        let validated_key = if update.clear_api_key.unwrap_or(false) {
            None
        } else if let Some(ref raw_key) = update.api_key {
            if raw_key.trim().is_empty() {
                None
            } else {
                Some(validate_byok_api_key(raw_key)?)
            }
        } else {
            None
        };

        let validated_base_url = match update.base_url.as_deref() {
            Some(raw_url) if !raw_url.trim().is_empty() => Some(validate_byok_base_url(raw_url)?),
            _ => None,
        };

        let model_field_name = match channel {
            ByokChannel::Image => "image model",
            ByokChannel::Text => "text model",
        };
        let validated_model = match update.model.as_deref() {
            Some(raw_model) if !raw_model.trim().is_empty() => {
                Some(validate_byok_model_id(raw_model, model_field_name)?)
            }
            _ => None,
        };

        let persistence_available = self.data_dir.is_some();
        let mut connection_changed = false;

        let target_state = match channel {
            ByokChannel::Image => &self.sunburst_config,
            ByokChannel::Text => &self.text_byok_config,
        };

        {
            let mut cfg = target_state.write();

            if update.clear_api_key.unwrap_or(false) {
                if cfg.api_key.is_some() {
                    connection_changed = true;
                }
                cfg.api_key = None;
                cfg.key_source = ByokKeySource::None;
                cfg.persisted = false;
            } else if let Some(new_key) = validated_key {
                let want_persist =
                    persistence_available && update.persist_key.unwrap_or(cfg.persisted);
                cfg.api_key = Some(new_key);
                cfg.persisted = want_persist;
                cfg.key_source = if want_persist {
                    ByokKeySource::Vault
                } else {
                    ByokKeySource::Memory
                };
                connection_changed = true;
            } else if let Some(want_persist) = update.persist_key {
                if cfg.api_key.is_some() {
                    let effective_persist = persistence_available && want_persist;
                    cfg.persisted = effective_persist;
                    if effective_persist {
                        cfg.key_source = ByokKeySource::Vault;
                    } else if cfg.key_source == ByokKeySource::Vault {
                        cfg.key_source = ByokKeySource::Memory;
                    }
                } else {
                    cfg.persisted = false;
                }
            }

            if let Some(url) = validated_base_url {
                if cfg.base_url != url {
                    connection_changed = true;
                }
                cfg.base_url = url.clone();
                if update.provider_id.is_none() {
                    cfg.provider_id = infer_provider_id_from_url_for_channel(&url, channel);
                }
            }

            if let Some(ref pid) = update.provider_id {
                if !pid.trim().is_empty() {
                    cfg.provider_id = normalize_byok_provider_id(pid);
                }
            }

            if let Some(model) = validated_model {
                match channel {
                    ByokChannel::Image => {
                        if cfg.model != model {
                            connection_changed = true;
                        }
                        cfg.model = model;
                    }
                    ByokChannel::Text => {
                        if cfg.luna_model != model {
                            connection_changed = true;
                        }
                        cfg.model = model.clone();
                        cfg.luna_model = model;
                    }
                }
            }
        }

        // Keep execution routing & Luna escalation automated whenever keys change.
        if update.clear_api_key.unwrap_or(false) || update.api_key.is_some() {
            match channel {
                ByokChannel::Image => {
                    *self.default_hybrid_mode.write() = HybridExecutionMode::Hybrid;
                }
                ByokChannel::Text => {
                    *self.default_luna_policy.write() = LunaEscalationPolicy::Auto;
                }
            }
        }

        if connection_changed {
            let active_provider_id = target_state.read().provider_id.clone();
            self.provider_router
                .reset_circuit(Some(&active_provider_id));
            match channel {
                ByokChannel::Image => {
                    *self.byok_verification.write() = ByokVerificationState::default()
                }
                ByokChannel::Text => {
                    *self.text_byok_verification.write() = ByokVerificationState::default();
                }
            }
        }

        self.persist_byok_vault_snapshot()?;
        Ok(self.byok_channel_info(channel))
    }

    /// Probes the configured (or candidate) provider for a specific BYOK channel (`image` or `text`).
    pub async fn verify_byok_channel_connection(
        &self,
        channel: ByokChannel,
        req: ByokChannelVerifyRequest,
    ) -> Result<ByokVerificationState, FabricError> {
        let mut candidate = match channel {
            ByokChannel::Image => self.sunburst_config.read().clone(),
            ByokChannel::Text => self.text_byok_config.read().clone(),
        };
        let mut has_overrides = false;

        if let Some(ref raw_url) = req.base_url {
            if !raw_url.trim().is_empty() {
                let normalized = validate_byok_base_url(raw_url)?;
                if normalized != candidate.base_url {
                    has_overrides = true;
                }
                candidate.base_url = normalized;
            }
        }
        if let Some(ref raw_key) = req.api_key {
            if !raw_key.trim().is_empty() {
                let valid_key = validate_byok_api_key(raw_key)?;
                candidate.api_key = Some(valid_key);
                has_overrides = true;
            }
        }
        if let Some(ref raw_model) = req.model {
            if !raw_model.trim().is_empty() {
                let field = match channel {
                    ByokChannel::Image => "image model",
                    ByokChannel::Text => "text model",
                };
                let valid_model = validate_byok_model_id(raw_model, field)?;
                match channel {
                    ByokChannel::Image => {
                        if valid_model != candidate.model {
                            has_overrides = true;
                        }
                        candidate.model = valid_model;
                    }
                    ByokChannel::Text => {
                        if valid_model != candidate.luna_model {
                            has_overrides = true;
                        }
                        candidate.model = valid_model.clone();
                        candidate.luna_model = valid_model;
                    }
                }
            }
        }
        if let Some(ref pid) = req.provider_id {
            if !pid.trim().is_empty() {
                candidate.provider_id = normalize_byok_provider_id(pid);
            }
        }

        let allows_keyless = self.provider_router.allows_keyless(channel, &candidate);
        if candidate.api_key.is_none() && !allows_keyless {
            let state = ByokVerificationState {
                status: ByokVerificationStatus::InvalidKey,
                checked_at: Some(Utc::now().to_rfc3339()),
                latency_ms: Some(0),
                message: Some(
                    "Enter an API key first to verify this provider endpoint.".to_string(),
                ),
                http_status: None,
                models_count: None,
                model_found: None,
                image_model_found: None,
                luna_model_found: None,
            };
            if !has_overrides {
                match channel {
                    ByokChannel::Image => *self.byok_verification.write() = state.clone(),
                    ByokChannel::Text => *self.text_byok_verification.write() = state.clone(),
                }
            }
            return Ok(state);
        }

        let result = self.provider_router.verify(channel, &candidate).await;
        if !has_overrides {
            match channel {
                ByokChannel::Image => *self.byok_verification.write() = result.clone(),
                ByokChannel::Text => *self.text_byok_verification.write() = result.clone(),
            }
        }
        Ok(result)
    }

    /// Returns the `gpt-image-2.6-sunburst` + `gpt-6-luna` hybrid model card, BYOK status,
    /// provider presets, exact rate card, and telemetry.
    pub fn hybrid_model_info(&self) -> HybridModelInfo {
        let cfg = self.sunburst_config.read().clone();
        let text_cfg = self.text_byok_config.read().clone();
        let default_mode = *self.default_hybrid_mode.read();
        let default_luna_policy = *self.default_luna_policy.read();
        let telemetry = self.hybrid_telemetry.read().clone();
        let verification = self.byok_verification.read().clone();
        let api_key_configured = cfg.api_key.is_some();
        let text_key_configured = text_cfg.api_key.is_some();
        let key_hint = cfg.api_key.as_deref().map(mask_api_key_hint);
        let persistence_available = self.data_dir.is_some();
        let capabilities = ByokCapabilities {
            local_ml_ready: true,
            image_generation_ready: api_key_configured,
            luna_director_ready: text_key_configured
                && default_luna_policy != LunaEscalationPolicy::Off,
            semantic_vision_ready: text_key_configured,
        };
        let onboarding_ready = api_key_configured
            && matches!(
                verification.status,
                ByokVerificationStatus::Verified | ByokVerificationStatus::Unverified
            );

        HybridModelInfo {
            runtime: "HEAV3NS-MICRO v1.0.3 · Hybrid ML + Sunburst + Luna".to_string(),
            provider_id: cfg.provider_id.clone(),
            model: cfg.model.clone(),
            luna_model: LunaClient::resolve_luna_model_for_config(&text_cfg),
            base_url: cfg.base_url,
            api_key_configured,
            key_source: cfg.key_source,
            key_hint,
            persisted: cfg.persisted,
            persistence_available,
            onboarding_ready,
            default_mode,
            default_luna_policy,
            capabilities,
            verification,
            presets: builtin_byok_presets(),
            pricing: SunburstPricing::sunburst_v2_6(),
            telemetry,
        }
    }

    /// Validates and updates runtime BYOK configuration (legacy combined endpoint; updates the
    /// image channel and synchronizes shared fields onto the text channel when provided).
    pub fn update_hybrid_config(
        &self,
        update: HybridConfigUpdate,
    ) -> Result<HybridModelInfo, FabricError> {
        let validated_key = if update.clear_api_key.unwrap_or(false) {
            None
        } else if let Some(ref raw_key) = update.api_key {
            if raw_key.trim().is_empty() {
                None
            } else {
                Some(validate_byok_api_key(raw_key)?)
            }
        } else {
            None
        };

        let validated_base_url = match update.base_url.as_deref() {
            Some(raw_url) if !raw_url.trim().is_empty() => Some(validate_byok_base_url(raw_url)?),
            _ => None,
        };

        let validated_model = match update.model.as_deref() {
            Some(raw_model) if !raw_model.trim().is_empty() => {
                Some(validate_byok_model_id(raw_model, "image model")?)
            }
            _ => None,
        };

        let validated_luna_model = match update.luna_model.as_deref() {
            Some(raw_luna) if !raw_luna.trim().is_empty() => {
                Some(validate_byok_model_id(raw_luna, "Luna model")?)
            }
            _ => None,
        };

        let persistence_available = self.data_dir.is_some();
        let mut connection_changed = false;

        {
            let mut cfg = self.sunburst_config.write();
            let mut text_cfg = self.text_byok_config.write();

            if update.clear_api_key.unwrap_or(false) {
                if cfg.api_key.is_some() {
                    connection_changed = true;
                }
                cfg.api_key = None;
                cfg.key_source = ByokKeySource::None;
                cfg.persisted = false;
                text_cfg.api_key = None;
                text_cfg.key_source = ByokKeySource::None;
                text_cfg.persisted = false;
            } else if let Some(new_key) = validated_key {
                let want_persist =
                    persistence_available && update.persist_key.unwrap_or(cfg.persisted);
                cfg.api_key = Some(new_key.clone());
                cfg.persisted = want_persist;
                cfg.key_source = if want_persist {
                    ByokKeySource::Vault
                } else {
                    ByokKeySource::Memory
                };
                text_cfg.api_key = Some(new_key);
                text_cfg.persisted = want_persist;
                text_cfg.key_source = cfg.key_source;
                connection_changed = true;
            } else if let Some(want_persist) = update.persist_key {
                if cfg.api_key.is_some() {
                    let effective_persist = persistence_available && want_persist;
                    cfg.persisted = effective_persist;
                    if effective_persist {
                        cfg.key_source = ByokKeySource::Vault;
                    } else if cfg.key_source == ByokKeySource::Vault {
                        cfg.key_source = ByokKeySource::Memory;
                    }
                } else {
                    cfg.persisted = false;
                }
            }

            if let Some(url) = validated_base_url {
                if cfg.base_url != url {
                    connection_changed = true;
                }
                cfg.base_url = url.clone();
                text_cfg.base_url = url.clone();
                if update.provider_id.is_none() {
                    cfg.provider_id = infer_provider_id_from_url(&url);
                    text_cfg.provider_id =
                        infer_provider_id_from_url_for_channel(&url, ByokChannel::Text);
                }
            }

            if let Some(ref pid) = update.provider_id {
                if !pid.trim().is_empty() {
                    let norm = normalize_byok_provider_id(pid);
                    cfg.provider_id = norm.clone();
                    text_cfg.provider_id = norm;
                }
            }

            if let Some(model) = validated_model {
                if cfg.model != model {
                    connection_changed = true;
                }
                cfg.model = model;
            }

            if let Some(luna_model) = validated_luna_model {
                if text_cfg.luna_model != luna_model {
                    connection_changed = true;
                }
                cfg.luna_model = luna_model.clone();
                text_cfg.model = luna_model.clone();
                text_cfg.luna_model = luna_model;
            }
        }

        if let Some(mode) = update.default_mode {
            *self.default_hybrid_mode.write() = mode;
        } else if update.clear_api_key.unwrap_or(false) || update.api_key.is_some() {
            *self.default_hybrid_mode.write() = HybridExecutionMode::Hybrid;
        }
        if let Some(policy) = update.default_luna_policy {
            *self.default_luna_policy.write() = policy;
        } else if update.clear_api_key.unwrap_or(false) || update.api_key.is_some() {
            *self.default_luna_policy.write() = LunaEscalationPolicy::Auto;
        }
        if connection_changed {
            *self.byok_verification.write() = ByokVerificationState::default();
            *self.text_byok_verification.write() = ByokVerificationState::default();
        }

        self.persist_byok_vault_snapshot()?;
        Ok(self.hybrid_model_info())
    }

    /// Probes the configured (or candidate) OpenAI-compatible BYOK provider via `GET {base_url}/models`
    /// and caches the verification state when testing the active configuration.
    pub async fn verify_hybrid_connection(
        &self,
        req: HybridVerifyRequest,
    ) -> Result<ByokVerificationState, FabricError> {
        let mut candidate = self.sunburst_config.read().clone();
        candidate.luna_model = self.text_byok_config.read().luna_model.clone();
        let mut has_overrides = false;

        if let Some(ref raw_url) = req.base_url {
            if !raw_url.trim().is_empty() {
                let normalized = validate_byok_base_url(raw_url)?;
                if normalized != candidate.base_url {
                    has_overrides = true;
                }
                candidate.base_url = normalized;
            }
        }
        if let Some(ref raw_key) = req.api_key {
            if !raw_key.trim().is_empty() {
                let valid_key = validate_byok_api_key(raw_key)?;
                candidate.api_key = Some(valid_key);
                has_overrides = true;
            }
        }
        if let Some(ref raw_model) = req.model {
            if !raw_model.trim().is_empty() {
                let valid_model = validate_byok_model_id(raw_model, "image model")?;
                if valid_model != candidate.model {
                    has_overrides = true;
                }
                candidate.model = valid_model;
            }
        }
        if let Some(ref raw_luna) = req.luna_model {
            if !raw_luna.trim().is_empty() {
                let valid_luna = validate_byok_model_id(raw_luna, "Luna model")?;
                if valid_luna != candidate.luna_model {
                    has_overrides = true;
                }
                candidate.luna_model = valid_luna;
            }
        }
        if let Some(ref pid) = req.provider_id {
            if !pid.trim().is_empty() {
                candidate.provider_id = normalize_byok_provider_id(pid);
            }
        }

        if candidate.api_key.is_none() && candidate.provider_id != "litellm" {
            let state = ByokVerificationState {
                status: ByokVerificationStatus::InvalidKey,
                checked_at: Some(Utc::now().to_rfc3339()),
                latency_ms: Some(0),
                message: Some(
                    "Enter an API key first to verify this provider endpoint.".to_string(),
                ),
                http_status: None,
                models_count: None,
                model_found: None,
                image_model_found: None,
                luna_model_found: None,
            };
            if !has_overrides {
                *self.byok_verification.write() = state.clone();
            }
            return Ok(state);
        }

        let result = self
            .provider_router
            .verify(ByokChannel::Image, &candidate)
            .await;
        if !has_overrides {
            *self.byok_verification.write() = result.clone();
        }
        Ok(result)
    }

    /// Executes a hybrid Traditional ML + `gpt-image-2.6-sunburst` interactive composition turn
    /// orchestrated through the embedded `HEAV3NS-MICRO` harness.
    pub async fn compose_hybrid(
        &self,
        req: HybridComposeRequest,
    ) -> Result<HybridComposeResponse, FabricError> {
        let started = Instant::now();
        let prompt = req.prompt.trim().to_string();
        if prompt.is_empty() {
            return Err(FabricError::BadRequest(
                "prompt must not be empty".to_string(),
            ));
        }

        let mode = req.mode.unwrap_or_else(|| *self.default_hybrid_mode.read());
        let quality = SunburstQuality::parse_lossy(req.quality.as_deref());
        let use_reference_image = req.use_reference_image.unwrap_or(true);

        // 1. Ensure or create HEAV3NS-MICRO session
        let session = match req.session_id.as_deref() {
            Some(sid) if !sid.trim().is_empty() => match self.bridge.get_session(sid) {
                Some(existing) => existing,
                None => self.bridge.create_session(None),
            },
            _ => self.bridge.create_session(None),
        };

        let refine_with_context =
            req.refine_from_session.unwrap_or(true) && !session.turns.is_empty();
        let context_terms = if refine_with_context {
            self.bridge.build_refinement_context(&session.session_id)
        } else {
            Vec::new()
        };
        let prior_layers = if refine_with_context {
            self.bridge.last_composition_layers(&session.session_id)
        } else {
            None
        };

        // 2. Stage 1 — Local Traditional ML Retrieval & Grounding (Zero-Cost)
        let index_arc = {
            let current = self.index.read().clone();
            if current.docs.is_empty() && self.progress.read().state != "building" {
                let _ = self.rebuild_weights_from_ledger();
                self.index.read().clone()
            } else {
                current
            }
        };

        let ml_start = Instant::now();
        let display_limit = req.limit.unwrap_or(1).clamp(1, 12);
        // Retrieve at least 8 shard neighbors so the creative assistant can mine rich
        // co-occurring lighting, camera, and atmosphere knowledge from the shards.
        let query_params = WeightedQueryParams {
            prompt: prompt.clone(),
            context_terms: context_terms.clone(),
            limit: display_limit.max(8),
            deduplicate: true,
            diversity_lambda: 0.78,
            source_filter: None,
            aspect_ratio: req.aspect_ratio.clone(),
            style: req.style.clone(),
            mood: req.mood.clone(),
        };
        let ml_output = index_arc.infer(&query_params)?;
        let ml_ms = ml_start.elapsed().as_millis() as u64;

        // 3. Stage 2 — Build prefix-cache-optimized Interactive Composition Plan
        let plan_start = Instant::now();
        let mut plan = build_composition_plan(
            &prompt,
            &ml_output,
            prior_layers.as_ref(),
            req.layers.as_ref(),
            req.style.as_deref(),
            req.mood.as_deref(),
            req.aspect_ratio.as_deref(),
            use_reference_image,
        );
        let plan_ms = plan_start.elapsed().as_millis() as u64;

        // 3b. Stage 2b — Deterministic Escalation Gate (offload repeatable tasks to ML;
        // escalate to the configured Text AI BYOK model via `/v1/responses` ONLY when necessary).
        let cfg = self.sunburst_config.read().clone();
        let text_cfg = self.text_byok_config.read().clone();
        let luna_policy = req
            .luna_policy
            .unwrap_or_else(|| *self.default_luna_policy.read());
        let directives = parse_chat_directives(&prompt);
        let top_likeness = ml_output
            .results
            .first()
            .map(|c| c.likeness_pct)
            .unwrap_or(0.0);
        let escalation = evaluate_luna_escalation(
            &directives.cleaned_prompt,
            plan.intent,
            &directives,
            req.layers.is_some(),
            &plan.corpus_density,
            top_likeness,
            luna_policy,
        );

        let mut llm_escalated = false;
        let mut llm_model: Option<String> = None;
        let mut escalation_reason = escalation.reason.clone();

        let luna_start = Instant::now();
        if escalation.should_escalate {
            let luna_cache_key = format!(
                "{}:{:08x}:{}",
                session.session_fingerprint,
                fnv1a_32(prompt.as_bytes()),
                plan.prefix_hash
            );
            let cached_advice = self.luna_response_cache.get(&luna_cache_key, 1);

            if let Some(advice) = cached_advice {
                llm_escalated = false;
                llm_model = Some(LunaClient::resolve_luna_model_for_config(&text_cfg));
                escalation_reason = format!(
                    "{} (served from bounded local Luna cache — $0.00)",
                    escalation.reason
                );
                plan.layers = merge_luna_advice_into_layers(&plan.layers, &advice);
                if !advice.assistant_reply.trim().is_empty() {
                    plan.assistant_reply = advice.assistant_reply;
                }
                if !advice.refinement_suggestions.is_empty() {
                    plan.refinement_suggestions =
                        advice.refinement_suggestions.into_iter().take(4).collect();
                }
                plan.composition_diff =
                    compute_composition_diff(prior_layers.as_ref(), &plan.layers);
            } else if text_cfg.api_key.is_some() {
                let consult_req = LunaConsultRequest {
                    user_prompt: prompt.clone(),
                    layers: plan.layers.clone(),
                    shard_boosts: plan.learned_prompt_boosts.clone(),
                    escalation_reason: escalation.reason.clone(),
                    session_cache_key: format!("dreambees-luna-{}", session.session_fingerprint),
                };
                match self
                    .provider_router
                    .consult_text(&text_cfg, &consult_req)
                    .await
                {
                    Ok(luna_res) => {
                        {
                            let est_bytes =
                                luna_res.advice.assistant_reply.len().saturating_add(512);
                            self.luna_response_cache.insert(
                                luna_cache_key,
                                luna_res.advice.clone(),
                                est_bytes,
                                1,
                            );
                        }
                        llm_escalated = true;
                        llm_model = Some(luna_res.model);
                        plan.layers = merge_luna_advice_into_layers(&plan.layers, &luna_res.advice);
                        if !luna_res.advice.assistant_reply.trim().is_empty() {
                            plan.assistant_reply = luna_res.advice.assistant_reply;
                        }
                        if !luna_res.advice.refinement_suggestions.is_empty() {
                            plan.refinement_suggestions = luna_res
                                .advice
                                .refinement_suggestions
                                .into_iter()
                                .take(4)
                                .collect();
                        }
                        plan.composition_diff =
                            compute_composition_diff(prior_layers.as_ref(), &plan.layers);
                        let neg_clause = if plan.layers.negative_constraints.is_empty() {
                            "clean composition".to_string()
                        } else {
                            format!("avoid {}", plan.layers.negative_constraints.join(", "))
                        };
                        plan.stable_prefix = format!(
                            "Dreambees Nova Sunburst Composition Harness | Style: {} | Lighting & Mood: {} | Framing: {} | Aspect: {} | Constraints: {}",
                            plan.layers.style_medium,
                            plan.layers.lighting_mood,
                            plan.layers.camera_framing,
                            plan.layers.aspect_ratio,
                            neg_clause,
                        );
                        plan.prefix_hash =
                            format!("{:08x}", fnv1a_32(plan.stable_prefix.as_bytes()));
                        let env_clause = if plan.layers.environment.is_empty() {
                            String::new()
                        } else {
                            format!(" | Environment: {}", plan.layers.environment)
                        };
                        plan.dynamic_suffix =
                            format!("Subject: {}{}", plan.layers.subject, env_clause);
                        plan.composed_prompt =
                            format!("{}\n{}", plan.stable_prefix, plan.dynamic_suffix);
                    }
                    Err(err) => {
                        escalation_reason = format!(
                            "{} (gpt-6-luna unavailable: {err} — served via shard-trained ML)",
                            escalation.reason
                        );
                    }
                }
            } else {
                escalation_reason = format!(
                    "{} (no API key — served via shard-trained ML)",
                    escalation.reason
                );
            }
        }
        let luna_ms = luna_start.elapsed().as_millis() as u64;

        // Prefix-cache hit detection via HEAV3NS-MICRO session history & FNV-1a hash
        let session_cache_key = format!(
            "dreambees-{}-{:08x}",
            session.session_fingerprint,
            fnv1a_32(plan.stable_prefix.as_bytes())
        );
        let prefix_was_cached = self
            .bridge
            .has_seen_prefix_hash(&session.session_id, &plan.prefix_hash);
        let ref_image_cached = plan
            .layers
            .reference_image_url
            .as_deref()
            .map(|url| {
                self.bridge
                    .has_seen_reference_image(&session.session_id, url)
            })
            .unwrap_or(false);

        let prefix_tokens_est = estimate_text_tokens(&plan.stable_prefix) as u64;
        let full_text_tokens_est = estimate_text_tokens(&plan.composed_prompt) as u64;
        let cached_text_tokens_est = if prefix_was_cached {
            prefix_tokens_est.min(full_text_tokens_est)
        } else {
            0
        };
        let has_ref_image = plan.layers.reference_image_url.is_some();
        let image_input_tokens_est = estimate_sunburst_image_input_tokens(has_ref_image);
        let cached_image_tokens_est = if ref_image_cached {
            image_input_tokens_est
        } else {
            0
        };
        let image_output_tokens_est =
            estimate_sunburst_image_output_tokens(Some(plan.layers.aspect_ratio.as_str()), quality);

        let mut walkthrough = vec![
            MicroRuntimeBridge::trace_step(
                "ml_grounding",
                EngineProgressPhase::Planning,
                EngineProgressStatus::Completed,
                "Traditional ML Grounding & Style/Mood Classification",
                format!(
                    "{} tokens, {} visual concepts, {} candidates scored across {} shards",
                    ml_output.normalized_tokens.len(),
                    ml_output.expanded_concepts.len(),
                    ml_output.candidates_scored,
                    ml_output.total_shards_loaded
                ),
                ml_ms,
            ),
            MicroRuntimeBridge::trace_step(
                "composition_plan",
                EngineProgressPhase::Planning,
                EngineProgressStatus::Completed,
                "Interactive Composition & Prefix-Cache Planner",
                format!(
                    "Prefix #{} ({} cached/{} text tokens, {} cached/{} image input tokens)",
                    plan.prefix_hash,
                    cached_text_tokens_est,
                    full_text_tokens_est,
                    cached_image_tokens_est,
                    image_input_tokens_est
                ),
                plan_ms,
            ),
            MicroRuntimeBridge::trace_step(
                "luna_escalation_gate",
                EngineProgressPhase::Planning,
                EngineProgressStatus::Completed,
                if llm_escalated {
                    "Escalated to gpt-6-luna (/v1/responses)"
                } else {
                    "Offloaded to Traditional ML (Zero-LLM)"
                },
                escalation_reason.clone(),
                luna_ms,
            ),
        ];

        // 4. Stage 3 — Route to gpt-image-2.6-sunburst or Local Traditional ML
        let pricing = SunburstPricing::sunburst_v2_6();
        let mut results = ml_output.results;
        let mut executed_remote = false;
        let mut fallback_reason: Option<String> = None;

        let mut actual_text_in = full_text_tokens_est;
        let mut actual_text_cached = cached_text_tokens_est;
        let mut actual_img_in = image_input_tokens_est;
        let mut actual_img_cached = cached_image_tokens_est;
        let mut actual_img_out = image_output_tokens_est;

        let should_call_remote = match mode {
            HybridExecutionMode::LocalMl => false,
            HybridExecutionMode::Hybrid => cfg.api_key.is_some(),
            HybridExecutionMode::Sunburst => true,
        };

        let gen_start = Instant::now();
        let hero = if should_call_remote {
            let gen_req = SunburstGenerateRequest {
                prompt: plan.composed_prompt.clone(),
                aspect_ratio: Some(plan.layers.aspect_ratio.clone()),
                quality,
                prompt_cache_key: Some(session_cache_key),
            };
            match self
                .provider_router
                .generate_image(&cfg, &gen_req, self.data_dir.as_deref())
                .await
            {
                Ok(generated) => {
                    executed_remote = true;
                    if let Some(t) = generated.usage.text_input_tokens {
                        actual_text_in = t;
                    }
                    if let Some(tc) = generated.usage.text_cached_input_tokens {
                        actual_text_cached = tc;
                    }
                    if let Some(ii) = generated.usage.image_input_tokens {
                        actual_img_in = ii;
                    }
                    if let Some(ic) = generated.usage.image_cached_input_tokens {
                        actual_img_cached = ic;
                    }
                    if let Some(io) = generated.usage.image_output_tokens {
                        actual_img_out = io;
                    }
                    let gen_ms = gen_start.elapsed().as_millis() as u64;
                    walkthrough.push(MicroRuntimeBridge::trace_step(
                        "sunburst_generate",
                        EngineProgressPhase::Tool,
                        EngineProgressStatus::Completed,
                        format!("Generated via {}", cfg.model),
                        format!(
                            "Rendered {} ({}) in {}ms",
                            generated.image_id, plan.layers.aspect_ratio, gen_ms
                        ),
                        gen_ms,
                    ));
                    Some(WeightedInferenceCandidate {
                        rank: 1,
                        shard_id: 0,
                        image_id: generated.image_id.clone(),
                        creation_id: generated.image_id,
                        original_url: generated.image_url.clone(),
                        object_path: generated.image_url,
                        source_provider: cfg.model.clone(),
                        canonical_description: generated
                            .revised_prompt
                            .unwrap_or_else(|| plan.composed_prompt.clone()),
                        original_prompt: Some(prompt.clone()),
                        tags_preview: ml_output
                            .expanded_concepts
                            .iter()
                            .take(6)
                            .cloned()
                            .collect(),
                        source_count: 1,
                        score: 1.0,
                        likeness_pct: 100.0,
                        breakdown: ScoreBreakdown::default(),
                    })
                }
                Err(err) => {
                    if mode == HybridExecutionMode::Sunburst {
                        return Err(err);
                    }
                    fallback_reason = Some(err.to_string());
                    let gen_ms = gen_start.elapsed().as_millis() as u64;
                    walkthrough.push(MicroRuntimeBridge::trace_step(
                        "sunburst_fallback",
                        EngineProgressPhase::Verifying,
                        EngineProgressStatus::Completed,
                        "Local Traditional ML Fallback",
                        format!("Remote Sunburst unavailable ({err}); served local ML grounding"),
                        gen_ms,
                    ));
                    if results.is_empty() {
                        None
                    } else {
                        Some(results.remove(0))
                    }
                }
            }
        } else {
            if mode == HybridExecutionMode::Hybrid && cfg.api_key.is_none() {
                fallback_reason = Some(
                    "No OPENAI_API_KEY configured — serving instant zero-cost Traditional ML composition".to_string(),
                );
            }
            walkthrough.push(MicroRuntimeBridge::trace_step(
                "local_ml_compose",
                EngineProgressPhase::Tool,
                EngineProgressStatus::Completed,
                "Zero-Cost Local Traditional ML Composition",
                format!(
                    "Synthesized interactive layers & grounded {} visual reference(s)",
                    results.len()
                ),
                0,
            ));
            if results.is_empty() {
                None
            } else {
                Some(results.remove(0))
            }
        };

        let cost_breakdown = calculate_sunburst_cost(
            pricing,
            executed_remote,
            actual_text_in,
            actual_text_cached,
            actual_img_in,
            actual_img_cached,
            actual_img_out,
            plan.prefix_hash.clone(),
        );

        {
            let mut tel = self.hybrid_telemetry.write();
            tel.total_turns += 1;
            if executed_remote {
                tel.remote_sunburst_turns += 1;
            } else {
                tel.local_ml_turns += 1;
            }
            if llm_escalated {
                tel.luna_escalated_turns += 1;
            } else {
                tel.ml_offloaded_turns += 1;
            }
            tel.ml_offload_pct = if tel.total_turns > 0 {
                (tel.ml_offloaded_turns as f32 / tel.total_turns as f32) * 100.0
            } else {
                100.0
            };
            tel.cumulative_cost_usd += cost_breakdown.total_cost_usd;
            tel.cumulative_cache_savings_usd += cost_breakdown.cache_savings_usd;
        }

        let total_ms = started.elapsed().as_millis() as u64;
        walkthrough.push(MicroRuntimeBridge::trace_step(
            "present_hybrid",
            EngineProgressPhase::Responding,
            EngineProgressStatus::Completed,
            "Deliver Hybrid Chat & Composition Turn",
            format!(
                "Backend: {} · Cost: ${:.5} · Saved: ${:.5}",
                if executed_remote {
                    cfg.model.as_str()
                } else {
                    "local_traditional_ml"
                },
                cost_breakdown.total_cost_usd,
                cost_breakdown.cache_savings_usd
            ),
            total_ms,
        ));

        // Trim alternatives to the requested display count after shard knowledge mining
        results.truncate(display_limit.saturating_sub(1));

        let turn = MicroInferenceTurn {
            turn_id: format!("mt_{}", uuid::Uuid::new_v4().simple()),
            prompt,
            refined_with_context: refine_with_context,
            prompt_tokens_est: full_text_tokens_est as usize,
            latency_ms: total_ms,
            candidates_scored: ml_output.candidates_scored,
            duplicates_collapsed: ml_output.duplicates_collapsed,
            total_indexed_docs: ml_output.total_indexed_docs,
            total_shards_loaded: ml_output.total_shards_loaded,
            normalized_tokens: ml_output.normalized_tokens,
            expanded_concepts: ml_output.expanded_concepts,
            bigrams: ml_output.bigrams,
            fuzzy_recoveries: ml_output.fuzzy_recoveries,
            hero,
            alternatives: results,
            walkthrough,
            execution_backend: Some(if executed_remote {
                cfg.model.clone()
            } else {
                "local_traditional_ml".to_string()
            }),
            assistant_reply: Some(plan.assistant_reply),
            composition: Some(plan.layers),
            cost_breakdown: Some(cost_breakdown),
            refinement_suggestions: plan.refinement_suggestions,
            creative_intent: Some(plan.intent),
            composition_diff: plan.composition_diff,
            learned_prompt_boosts: plan.learned_prompt_boosts,
            corpus_density: Some(plan.corpus_density),
            llm_escalated,
            llm_model,
            escalation_reason: Some(escalation_reason),
            created_at: Utc::now(),
        };

        let updated_session = self.bridge.record_turn(&session.session_id, turn.clone())?;

        Ok(HybridComposeResponse {
            session_id: updated_session.session_id,
            session_title: updated_session.title,
            session_fingerprint: updated_session.session_fingerprint,
            runtime: "HEAV3NS-MICRO v1.0.3 · Hybrid Traditional ML + Sunburst".to_string(),
            model: cfg.model,
            mode_requested: mode,
            executed_remote,
            fallback_reason,
            pricing,
            turn,
        })
    }
}
