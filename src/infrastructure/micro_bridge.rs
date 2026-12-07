// [LAYER: INFRASTRUCTURE]
//! Embedded HEAV3NS-MICRO zero-LLM runtime bridge & direct GLXB shard loader.
//!
//! Connects `heav3ns-micro`'s conversation session model, token estimator, FNV-1a hashing,
//! and progress phase telemetry directly to Dreambees' sharded media corpus without
//! invoking any external LLM provider.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use chrono::{DateTime, Utc};
use heav3ns_micro::session::{estimate_text_tokens, fnv1a_32};
use heav3ns_micro::{now_ms, EngineProgressPhase, EngineProgressStatus, Role, SessionMessage};
use serde::{Deserialize, Serialize};

use crate::domain::{
    decode_jsonb_shard, normalize_prompt, FabricError, InvertedWeightIndex, MediaAssetRecord,
    ShardedBackupManifest, WeightIndexBuilder, WeightModelConfig, WeightedInferenceCandidate,
    CURRENT_WEIGHT_MODEL_VERSION,
};
use crate::infrastructure::r2_coherence::atomic_write_file;
use crate::plumbing::sync::SharedState;

/// Single step in the HEAV3NS-MICRO zero-LLM execution walkthrough.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MicroTraceStep {
    pub step_id: String,
    pub phase: String,
    pub status: String,
    pub label: String,
    pub detail: String,
    pub duration_ms: u64,
    pub timestamp_ms: u64,
}

/// Recorded pseudo-inference turn inside a HEAV3NS-MICRO session.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MicroInferenceTurn {
    pub turn_id: String,
    pub prompt: String,
    pub refined_with_context: bool,
    pub prompt_tokens_est: usize,
    pub latency_ms: u64,
    pub candidates_scored: usize,
    pub duplicates_collapsed: usize,
    pub total_indexed_docs: usize,
    pub total_shards_loaded: usize,
    pub normalized_tokens: Vec<String>,
    pub expanded_concepts: Vec<String>,
    pub bigrams: Vec<String>,
    pub fuzzy_recoveries: Vec<(String, String)>,
    pub hero: Option<WeightedInferenceCandidate>,
    pub alternatives: Vec<WeightedInferenceCandidate>,
    pub walkthrough: Vec<MicroTraceStep>,
    pub created_at: DateTime<Utc>,
}

/// Summary view of a HEAV3NS-MICRO conversation session for the sidebar.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MicroSessionSummary {
    pub session_id: String,
    pub title: String,
    pub session_fingerprint: String,
    pub turn_count: usize,
    pub total_tokens_est: usize,
    pub preview_image_url: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Full HEAV3NS-MICRO conversation session holding zero-LLM messages and inference turns.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MicroSession {
    pub session_id: String,
    pub title: String,
    pub session_fingerprint: String,
    pub messages: Vec<SessionMessage>,
    pub turns: Vec<MicroInferenceTurn>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl MicroSession {
    pub fn summary(&self) -> MicroSessionSummary {
        let total_tokens_est = self
            .messages
            .iter()
            .map(|m| estimate_text_tokens(&m.content))
            .sum();
        let preview_image_url = self
            .turns
            .last()
            .and_then(|t| t.hero.as_ref())
            .map(|h| h.original_url.clone());
        MicroSessionSummary {
            session_id: self.session_id.clone(),
            title: self.title.clone(),
            session_fingerprint: self.session_fingerprint.clone(),
            turn_count: self.turns.len(),
            total_tokens_est,
            preview_image_url,
            created_at: self.created_at,
            updated_at: self.updated_at,
        }
    }
}

/// Manages embedded HEAV3NS-MICRO sessions, multi-turn deterministic prompt refinement,
/// and structured walkthrough telemetry.
#[derive(Clone, Default)]
pub struct MicroRuntimeBridge {
    sessions: SharedState<HashMap<String, MicroSession>>,
}

impl MicroRuntimeBridge {
    pub fn new() -> Self {
        Self {
            sessions: SharedState::default(),
        }
    }

    pub fn create_session(&self, title: Option<String>) -> MicroSession {
        let now = Utc::now();
        let session_id = format!("ms_{}", uuid::Uuid::new_v4().simple());
        let resolved_title = title
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| "Untitled Prompt Session".to_string());
        let fingerprint = format!("{:08x}", fnv1a_32(session_id.as_bytes()));
        let session = MicroSession {
            session_id: session_id.clone(),
            title: resolved_title,
            session_fingerprint: fingerprint,
            messages: vec![SessionMessage::new(
                Role::System,
                "HEAV3NS-MICRO Zero-LLM Pseudo-Inference Runtime active (direct GLXB shard weights).",
            )],
            turns: Vec::new(),
            created_at: now,
            updated_at: now,
        };
        self.sessions.write().insert(session_id, session.clone());
        session
    }

    pub fn get_session(&self, session_id: &str) -> Option<MicroSession> {
        self.sessions.read().get(session_id).cloned()
    }

    pub fn list_sessions(&self) -> Vec<MicroSessionSummary> {
        let mut items: Vec<MicroSessionSummary> = self
            .sessions
            .read()
            .values()
            .map(MicroSession::summary)
            .collect();
        items.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        items
    }

    pub fn delete_session(&self, session_id: &str) -> bool {
        self.sessions.write().remove(session_id).is_some()
    }

    /// Computes decaying multi-turn refinement tokens from recent user prompts in a session
    /// without invoking any LLM.
    pub fn build_refinement_context(&self, session_id: &str) -> Vec<(String, f32)> {
        let guard = self.sessions.read();
        let Some(session) = guard.get(session_id) else {
            return Vec::new();
        };
        let decays = [0.55f32, 0.32f32, 0.18f32];
        let mut context: HashMap<String, f32> = HashMap::new();
        for (idx, turn) in session.turns.iter().rev().take(decays.len()).enumerate() {
            let decay = decays[idx];
            for tok in normalize_prompt(&turn.prompt) {
                let entry = context.entry(tok).or_insert(0.0);
                *entry = entry.max(decay);
            }
        }
        context.into_iter().collect()
    }

    /// Records a completed pseudo-inference turn into the session's HEAV3NS-MICRO message stream.
    pub fn record_turn(
        &self,
        session_id: &str,
        turn: MicroInferenceTurn,
    ) -> Result<MicroSession, FabricError> {
        let mut guard = self.sessions.write();
        let session = guard.get_mut(session_id).ok_or_else(|| {
            FabricError::NotFound(format!("micro session '{session_id}' not found"))
        })?;

        if session.turns.is_empty() && session.title == "Untitled Prompt Session" {
            let trimmed = turn.prompt.trim();
            if !trimmed.is_empty() {
                let preview: String = trimmed.chars().take(48).collect();
                session.title = if trimmed.chars().count() > 48 {
                    format!("{preview}…")
                } else {
                    preview
                };
            }
        }

        session
            .messages
            .push(SessionMessage::new(Role::User, turn.prompt.clone()));

        let assistant_summary = match &turn.hero {
            Some(hero) => format!(
                "Selected {} ({:.1}% likeness, shard #{:04}, {} candidates scored, {} duplicates collapsed).",
                hero.image_id,
                hero.likeness_pct,
                hero.shard_id,
                turn.candidates_scored,
                turn.duplicates_collapsed
            ),
            None => format!(
                "No matching visual shard found across {} indexed assets.",
                turn.total_indexed_docs
            ),
        };
        session
            .messages
            .push(SessionMessage::new(Role::Assistant, assistant_summary));

        session.turns.push(turn);
        session.updated_at = Utc::now();
        Ok(session.clone())
    }

    /// Constructs a structured HEAV3NS-MICRO progress trace step using the embedded runtime enums.
    pub fn trace_step(
        step_id: &str,
        phase: EngineProgressPhase,
        status: EngineProgressStatus,
        label: impl Into<String>,
        detail: impl Into<String>,
        duration_ms: u64,
    ) -> MicroTraceStep {
        MicroTraceStep {
            step_id: step_id.to_string(),
            phase: format!("{phase:?}"),
            status: format!("{status:?}"),
            label: label.into(),
            detail: detail.into(),
            duration_ms,
            timestamp_ms: now_ms(),
        }
    }
}

/// Default on-disk path for the compressed traditional ML weight snapshot.
pub fn weight_cache_path(data_dir: &Path) -> PathBuf {
    data_dir
        .join("r2")
        .join("lookup")
        .join("weights")
        .join(format!("model_v{CURRENT_WEIGHT_MODEL_VERSION}.glxw"))
}

/// Loads a previously persisted `GLXW` weight model from disk if present and schema-current.
pub fn load_cached_weights(data_dir: &Path) -> Result<Option<InvertedWeightIndex>, FabricError> {
    let path = weight_cache_path(data_dir);
    if !path.exists() {
        return Ok(None);
    }
    let bytes = fs::read(&path)
        .map_err(|e| FabricError::Internal(format!("failed to read weight cache: {e}")))?;
    let index = InvertedWeightIndex::decode_glxw(&bytes)?;
    if index.model_version < CURRENT_WEIGHT_MODEL_VERSION
        || (!index.docs.is_empty()
            && (index.mood_postings.is_empty() || index.style_postings.is_empty()))
    {
        return Ok(None);
    }
    Ok(Some(index))
}

/// Atomically persists a compiled `InvertedWeightIndex` as a `GLXW` compressed artifact
/// and prunes any older `model_v*.glxw` cache files in the weights directory.
pub fn save_cached_weights(
    data_dir: &Path,
    index: &InvertedWeightIndex,
) -> Result<PathBuf, FabricError> {
    let path = weight_cache_path(data_dir);
    let encoded = index.encode_glxw()?;
    atomic_write_file(&path, &encoded)?;
    if let Some(parent) = path.parent() {
        if let Ok(entries) = fs::read_dir(parent) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p != path
                    && p.file_name()
                        .and_then(|n| n.to_str())
                        .map(|n| n.starts_with("model_v") && n.ends_with(".glxw"))
                        .unwrap_or(false)
                {
                    let _ = fs::remove_file(p);
                }
            }
        }
    }
    Ok(path)
}

/// Streams `GLXB` v1/v2 shards directly from `<data_dir>/r2/lookup/shards/` into a fresh
/// [`InvertedWeightIndex`], bypassing the multi-gigabyte `d1/ledger.snapshot.json`.
pub fn build_weights_from_r2_shards<F>(
    data_dir: &Path,
    max_shards: Option<usize>,
    mut on_progress: F,
) -> Result<InvertedWeightIndex, FabricError>
where
    F: FnMut(usize, usize, usize),
{
    let started = Instant::now();
    let shards_dir = data_dir.join("r2").join("lookup").join("shards");
    if !shards_dir.exists() {
        return Err(FabricError::NotFound(format!(
            "shard directory not found at {}",
            shards_dir.display()
        )));
    }

    let manifest_path = shards_dir.join("manifest.json");
    let mut shard_files: Vec<(u16, PathBuf)> = Vec::new();

    if manifest_path.exists() {
        if let Ok(raw) = fs::read(&manifest_path) {
            if let Ok(manifest) = serde_json::from_slice::<ShardedBackupManifest>(&raw) {
                for desc in manifest.shards {
                    let full = data_dir.join("r2").join(&desc.r2_key);
                    if full.exists() {
                        shard_files.push((desc.shard_id.min(u16::MAX as usize) as u16, full));
                    }
                }
            }
        }
    }

    if shard_files.is_empty() {
        let mut entries: Vec<PathBuf> = fs::read_dir(&shards_dir)
            .map_err(|e| FabricError::Internal(format!("failed to read shards dir: {e}")))?
            .filter_map(|e| e.ok().map(|de| de.path()))
            .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("jsonb"))
            .collect();
        entries.sort();
        for (idx, path) in entries.into_iter().enumerate() {
            shard_files.push((idx.min(u16::MAX as usize) as u16, path));
        }
    }

    if let Some(cap) = max_shards {
        shard_files.truncate(cap.max(1));
    }

    let total_shards = shard_files.len();
    let mut builder = WeightIndexBuilder::new(WeightModelConfig::default());
    let mut indexed_docs = 0usize;

    for (idx, (shard_id, path)) in shard_files.into_iter().enumerate() {
        let bytes = match fs::read(&path) {
            Ok(b) => b,
            Err(_) => continue,
        };
        let records: Vec<MediaAssetRecord> = match decode_jsonb_shard(&bytes) {
            Ok(r) => r,
            Err(_) => continue,
        };
        for rec in &records {
            if builder.ingest_record(shard_id, rec) {
                indexed_docs += 1;
            }
        }
        on_progress(idx + 1, total_shards, indexed_docs);
    }

    let elapsed_ms = started.elapsed().as_millis() as u64;
    Ok(builder.finalize(elapsed_ms))
}
