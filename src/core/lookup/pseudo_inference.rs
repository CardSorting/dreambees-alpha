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
    build_composition_plan, calculate_sunburst_cost, compute_composition_diff,
    estimate_sunburst_image_input_tokens, estimate_sunburst_image_output_tokens,
    evaluate_luna_escalation, infer_spatial_target_zone, merge_luna_advice_into_layers,
    parse_chat_directives, region_aware_learned_maxsim, verify_pixel_caption_alignment,
    AciComparativeEvalReport, AciDiscoveryEngine, AciDiscoveryQuery, AciDiscoveryResult,
    AciRetrievalEvaluator, ComposedRetrievalEngine, ComposedRetrievalRequest,
    ComposedRetrievalResult, CompositionLayerPatch, CorpusSemanticAccelerator,
    CrossModalSpaceContract, FabricError, HybridExecutionMode, IAlphaCapabilityAdapter,
    InvertedWeightIndex, LearnedRegionEmbedding, LearnedRegionMatch, LunaEscalationPolicy,
    MoodCollectionItem, PixelCaptionAlignment, PixelVisualEncoder, PixelVisualEvidence,
    RelevanceFeedbackEntry, RelevanceFeedbackKind, RgbImageFrame, ScoreBreakdown,
    SimilarImagesResult, SpatialTargetZone, StyleCollectionItem, SunburstPricing, SunburstQuality,
    VisionBackbone, VisualUnderstandingExtractor, VisualUnderstandingRecord, WeightIndexBuilder,
    WeightIndexStats, WeightModelConfig, WeightedInferenceCandidate, WeightedQueryParams,
    Zenith2AblationReport, Zenith3HardEvalReport, Zenith4AuditReport,
};
use crate::infrastructure::{
    build_weights_from_r2_shards, load_cached_weights, save_cached_weights, weight_cache_path,
    CrossModalBackboneStatus, LunaClient, LunaConsultRequest, MicroInferenceTurn,
    MicroRuntimeBridge, MicroSession, MicroSessionSummary, PretrainedImageEncoding,
    PretrainedVisionClient, SunburstClient, SunburstClientConfig, SunburstGenerateRequest,
    VisionBackboneStatus,
};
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

/// Public model card, pricing table, and configuration status (`GET /api/micro/hybrid/model`).
#[derive(Debug, Clone, Serialize)]
pub struct HybridModelInfo {
    pub runtime: String,
    pub model: String,
    pub luna_model: String,
    pub base_url: String,
    pub api_key_configured: bool,
    pub default_mode: HybridExecutionMode,
    pub default_luna_policy: LunaEscalationPolicy,
    pub pricing: SunburstPricing,
    pub telemetry: HybridTelemetry,
}

/// Runtime config update payload (`POST /api/micro/hybrid/config`).
#[derive(Debug, Clone, Deserialize)]
pub struct HybridConfigUpdate {
    pub api_key: Option<String>,
    pub clear_api_key: Option<bool>,
    pub base_url: Option<String>,
    pub default_mode: Option<HybridExecutionMode>,
    pub default_luna_policy: Option<LunaEscalationPolicy>,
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
    sunburst_client: SunburstClient,
    luna_client: LunaClient,
    vision_client: PretrainedVisionClient,
    sunburst_config: SharedState<SunburstClientConfig>,
    default_hybrid_mode: SharedState<HybridExecutionMode>,
    default_luna_policy: SharedState<LunaEscalationPolicy>,
    hybrid_telemetry: SharedState<HybridTelemetry>,
    luna_response_cache: Arc<EpochBoundedLru<crate::domain::LunaCreativeAdvice>>,
    feedback_log: SharedState<Vec<RelevanceFeedbackEntry>>,
    cross_modal_index: SharedState<Vec<IndexedCrossModalAsset>>,
}

impl PseudoInferenceEngine {
    /// Creates a new `PseudoInferenceEngine` and bootstraps its weight model:
    /// - If `data_dir` has a `GLXW` weight cache, loads it immediately.
    /// - Else if `data_dir` has `r2/lookup/shards`, builds weights directly from shards in a background thread.
    /// - Else builds weights eagerly from `D1Ledger` (ideal for `--in-memory` and tests).
    pub fn new(kernel: GalxLookupKernel, data_dir: Option<PathBuf>) -> Self {
        let capability = kernel.capability().clone();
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
            sunburst_client: SunburstClient::new(),
            luna_client: LunaClient::new(),
            vision_client: PretrainedVisionClient::new(),
            sunburst_config: SharedState::new(SunburstClientConfig::default()),
            default_hybrid_mode: SharedState::new(HybridExecutionMode::Hybrid),
            default_luna_policy: SharedState::new(LunaEscalationPolicy::Auto),
            hybrid_telemetry: SharedState::new(HybridTelemetry::default()),
            luna_response_cache: Arc::new(EpochBoundedLru::new(128, 2 * 1024 * 1024)),
            feedback_log: SharedState::new(Vec::new()),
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
        let cfg = self.sunburst_config.read().clone();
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

    /// Returns the `gpt-image-2.6-sunburst` + `gpt-6-luna` hybrid model card, exact rate card, and telemetry.
    pub fn hybrid_model_info(&self) -> HybridModelInfo {
        let cfg = self.sunburst_config.read().clone();
        let default_mode = *self.default_hybrid_mode.read();
        let default_luna_policy = *self.default_luna_policy.read();
        let telemetry = self.hybrid_telemetry.read().clone();
        HybridModelInfo {
            runtime: "HEAV3NS-MICRO v1.0.3 · Hybrid ML + Sunburst + Luna".to_string(),
            model: cfg.model,
            luna_model: LunaClient::resolve_luna_model(),
            base_url: cfg.base_url,
            api_key_configured: cfg.api_key.is_some(),
            default_mode,
            default_luna_policy,
            pricing: SunburstPricing::sunburst_v2_6(),
            telemetry,
        }
    }

    /// Updates runtime configuration (API key in memory, base URL, default hybrid mode & Luna policy).
    pub fn update_hybrid_config(&self, update: HybridConfigUpdate) -> HybridModelInfo {
        {
            let mut cfg = self.sunburst_config.write();
            if update.clear_api_key.unwrap_or(false) {
                cfg.api_key = None;
            } else if let Some(key) = update.api_key {
                let trimmed = key.trim().to_string();
                if !trimmed.is_empty() {
                    cfg.api_key = Some(trimmed);
                }
            }
            if let Some(url) = update.base_url {
                let trimmed = url.trim().trim_end_matches('/').to_string();
                if !trimmed.is_empty() {
                    cfg.base_url = trimmed;
                }
            }
        }
        if let Some(mode) = update.default_mode {
            *self.default_hybrid_mode.write() = mode;
        }
        if let Some(policy) = update.default_luna_policy {
            *self.default_luna_policy.write() = policy;
        }
        self.hybrid_model_info()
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
        // escalate to `gpt-6-luna` via `/v1/responses` ONLY when genuinely necessary).
        let cfg = self.sunburst_config.read().clone();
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
                llm_model = Some(LunaClient::resolve_luna_model());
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
            } else if cfg.api_key.is_some() {
                let consult_req = LunaConsultRequest {
                    user_prompt: prompt.clone(),
                    layers: plan.layers.clone(),
                    shard_boosts: plan.learned_prompt_boosts.clone(),
                    escalation_reason: escalation.reason.clone(),
                    session_cache_key: format!("dreambees-luna-{}", session.session_fingerprint),
                };
                match self.luna_client.consult(&cfg, &consult_req).await {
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
                .sunburst_client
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
