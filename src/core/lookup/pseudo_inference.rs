// [LAYER: CORE]
//! Zero-LLM Pseudo-Inference orchestration powered by embedded HEAV3NS-MICRO
//! and direct `GLXB` shard traditional ML weights.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use chrono::Utc;
use heav3ns_micro::session::estimate_text_tokens;
use heav3ns_micro::{EngineProgressPhase, EngineProgressStatus};
use serde::{Deserialize, Serialize};

use crate::core::lookup::kernel::GalxLookupKernel;
use crate::domain::{
    FabricError, InvertedWeightIndex, MoodCollectionItem, StyleCollectionItem, WeightIndexBuilder,
    WeightIndexStats, WeightModelConfig, WeightedQueryParams,
};
use crate::infrastructure::{
    build_weights_from_r2_shards, load_cached_weights, save_cached_weights, weight_cache_path,
    MicroInferenceTurn, MicroRuntimeBridge, MicroSession, MicroSessionSummary,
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

/// Core orchestrator for reverse image prompting (pseudo-inference) using
/// embedded HEAV3NS-MICRO without any LLM.
#[derive(Clone)]
pub struct PseudoInferenceEngine {
    index: SharedState<Arc<InvertedWeightIndex>>,
    bridge: MicroRuntimeBridge,
    kernel: GalxLookupKernel,
    data_dir: Option<PathBuf>,
    progress: SharedState<BuildProgress>,
}

impl PseudoInferenceEngine {
    /// Creates a new `PseudoInferenceEngine` and bootstraps its weight model:
    /// - If `data_dir` has a `GLXW` weight cache, loads it immediately.
    /// - Else if `data_dir` has `r2/lookup/shards`, builds weights directly from shards in a background thread.
    /// - Else builds weights eagerly from `D1Ledger` (ideal for `--in-memory` and tests).
    pub fn new(kernel: GalxLookupKernel, data_dir: Option<PathBuf>) -> Self {
        let engine = Self {
            index: SharedState::new(Arc::new(InvertedWeightIndex::default())),
            bridge: MicroRuntimeBridge::new(),
            kernel,
            data_dir: data_dir.clone(),
            progress: SharedState::new(BuildProgress {
                state: "initializing".to_string(),
                ..Default::default()
            }),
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
                        *engine_bg.index.write() = Arc::new(cached);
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
        *self.index.write() = Arc::new(built);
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
                *self.index.write() = Arc::new(index);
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
}
