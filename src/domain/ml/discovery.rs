// [LAYER: DOMAIN]
//! GALX ACI Creative Discovery & Image-to-Image Similarity Engine (0% I/O).
//!
//! Implements Section 3.4, Section 3.5, Section 3.6, and Section V of the Commission:
//! - Image-to-Image visual & semantic similarity (`find_similar_images`).
//! - Contrastive ACI Creative Discovery (`More like this`, `Less like this`,
//!   `Exclude characteristic`, `Preserve composition`, `Style/Mood shift`) via
//!   Hybrid Inverted-Weight + 128-d Rocchio Semantic Vector Steering + MMR reranking.
//! - Preserves the creator's original query and records an explicit, reversible
//!   `DiscoveryRefinementTrace` so automated expansion never hijacks creative intent.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::domain::ml::embeddings::{
    CorpusSemanticAccelerator, EmbeddingProvenance, SemanticEmbedder, SemanticEmbedding,
};
use crate::domain::ml::weight_index::{
    CompactAssetMeta, InvertedWeightIndex, WeightedInferenceCandidate, WeightedQueryParams,
};
use crate::domain::FabricError;

/// Creative Discovery request supporting ACI steering controls.
#[derive(Debug, Clone, Deserialize, Default)]
pub struct AciDiscoveryQuery {
    pub query: String,
    /// Image IDs the creator wants "More like this" (positive Rocchio anchors).
    #[serde(default)]
    pub positive_image_ids: Vec<String>,
    /// Image IDs the creator wants "Less like this" (negative Rocchio repulsors).
    #[serde(default)]
    pub negative_image_ids: Vec<String>,
    /// Characteristics/terms to strictly exclude from results.
    #[serde(default)]
    pub excluded_terms: Vec<String>,
    /// Optional composition framing to preserve across refinements.
    pub preserve_composition: Option<String>,
    pub style: Option<String>,
    pub mood: Option<String>,
    pub aspect_ratio: Option<String>,
    pub limit: Option<usize>,
    pub diversity_lambda: Option<f32>,
}

/// Transparent, reversible trace of how the creator's discovery query was steered.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveryRefinementTrace {
    pub original_query: String,
    pub positive_anchors_used: Vec<String>,
    pub negative_repulsors_used: Vec<String>,
    pub excluded_terms: Vec<String>,
    pub preserved_composition: Option<String>,
    pub embedding_provenance: EmbeddingProvenance,
    pub intent_preserved: bool,
}

/// Single ranked discovery result combining hybrid retrieval + semantic vector steering.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AciDiscoveryItem {
    pub rank: usize,
    pub candidate: WeightedInferenceCandidate,
    pub semantic_cosine: f32,
    pub hybrid_fused_score: f32,
}

/// Full response returned by `AciDiscoveryEngine::discover`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AciDiscoveryResult {
    pub trace: DiscoveryRefinementTrace,
    pub total_candidates_evaluated: usize,
    pub excluded_count: usize,
    pub items: Vec<AciDiscoveryItem>,
}

/// Image-to-Image visual/semantic similarity result.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimilarImageItem {
    pub rank: usize,
    pub image_id: String,
    pub original_url: String,
    pub canonical_description: String,
    pub source_provider: String,
    pub shard_id: u16,
    pub similarity_score: f32,
    pub similarity_pct: f32,
}

/// Response returned by `AciDiscoveryEngine::find_similar_images`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimilarImagesResult {
    pub anchor_image_id: String,
    pub anchor_url: String,
    pub embedding_provenance: EmbeddingProvenance,
    pub total_scanned: usize,
    pub results: Vec<SimilarImageItem>,
}

/// Stateless ACI Creative Discovery orchestrator operating over `InvertedWeightIndex`.
pub struct AciDiscoveryEngine;

impl AciDiscoveryEngine {
    /// Google Lens-style Image-to-Image visual & semantic similarity search across
    /// the indexed shard corpus using 128-d L2-normalized semantic embeddings.
    pub fn find_similar_images(
        index: &InvertedWeightIndex,
        anchor_image_id: &str,
        limit: usize,
    ) -> Result<SimilarImagesResult, FabricError> {
        let anchor_doc = index
            .docs
            .iter()
            .find(|d| d.image_id == anchor_image_id)
            .ok_or_else(|| {
                FabricError::NotFound(format!(
                    "image '{anchor_image_id}' not found in weight index"
                ))
            })?;

        let anchor_vec = SemanticEmbedder::embed_doc(anchor_doc);
        let top_k = limit.clamp(1, 32);

        // Two-stage retrieval: use anchor's description to pull a broad hybrid neighborhood
        // when the corpus is large, or scan directly when compact, then rank by 128-d cosine.
        let candidate_docs: Vec<&CompactAssetMeta> = if index.docs.len() <= 2_500 {
            index
                .docs
                .iter()
                .filter(|d| d.image_id != anchor_image_id)
                .collect()
        } else {
            let seed_prompt = if !anchor_doc.canonical_description.trim().is_empty() {
                anchor_doc.canonical_description.clone()
            } else {
                anchor_doc.tags_preview.join(" ")
            };
            let broad = index.infer(&WeightedQueryParams {
                prompt: seed_prompt,
                limit: (top_k * 8).clamp(32, 160),
                deduplicate: true,
                diversity_lambda: 0.85,
                ..Default::default()
            })?;
            let id_set: HashSet<&str> = broad
                .results
                .iter()
                .map(|r| r.image_id.as_str())
                .filter(|id| *id != anchor_image_id)
                .collect();
            index
                .docs
                .iter()
                .filter(|d| id_set.contains(d.image_id.as_str()))
                .collect()
        };

        let total_scanned = candidate_docs.len();
        let mut scored: Vec<(&CompactAssetMeta, f32)> = candidate_docs
            .into_iter()
            .map(|doc| {
                let vec = SemanticEmbedder::embed_doc(doc);
                let sim = anchor_vec.cosine(&vec).clamp(0.0, 1.0);
                (doc, sim)
            })
            .collect();

        scored.sort_by(|a, b| {
            b.1.total_cmp(&a.1)
                .then_with(|| a.0.image_id.cmp(&b.0.image_id))
        });

        let results = scored
            .into_iter()
            .take(top_k)
            .enumerate()
            .map(|(i, (doc, sim))| SimilarImageItem {
                rank: i + 1,
                image_id: doc.image_id.clone(),
                original_url: doc.original_url.clone(),
                canonical_description: doc.canonical_description.clone(),
                source_provider: doc.source_provider.clone(),
                shard_id: doc.shard_id,
                similarity_score: (sim * 10_000.0).round() / 10_000.0,
                similarity_pct: (sim * 1000.0).round() / 10.0,
            })
            .collect();

        Ok(SimilarImagesResult {
            anchor_image_id: anchor_doc.image_id.clone(),
            anchor_url: anchor_doc.original_url.clone(),
            embedding_provenance: SemanticEmbedder::provenance(),
            total_scanned,
            results,
        })
    }

    /// Accelerated Image-to-Image similarity search using a precomputed `CorpusSemanticAccelerator`
    /// (`O(1)` anchor lookup + contiguous precomputed 128-d dot products, zero per-query re-embedding).
    pub fn find_similar_images_accelerated(
        index: &InvertedWeightIndex,
        accel: &CorpusSemanticAccelerator,
        anchor_image_id: &str,
        limit: usize,
    ) -> Result<SimilarImagesResult, FabricError> {
        let anchor_idx = accel.doc_index(anchor_image_id).ok_or_else(|| {
            FabricError::NotFound(format!(
                "image '{anchor_image_id}' not found in weight index"
            ))
        })?;
        let anchor_doc = &index.docs[anchor_idx];
        let anchor_vec = accel
            .embedding_for_idx(anchor_idx)
            .expect("accelerator aligned with index docs");
        let top_k = limit.clamp(1, 32);

        let candidate_indices: Vec<usize> = if index.docs.len() <= 2_500 {
            (0..index.docs.len()).filter(|&i| i != anchor_idx).collect()
        } else {
            let seed_prompt = if !anchor_doc.canonical_description.trim().is_empty() {
                anchor_doc.canonical_description.clone()
            } else {
                anchor_doc.tags_preview.join(" ")
            };
            let broad = index.infer(&WeightedQueryParams {
                prompt: seed_prompt,
                limit: (top_k * 8).clamp(32, 160),
                deduplicate: true,
                diversity_lambda: 0.85,
                ..Default::default()
            })?;
            broad
                .results
                .iter()
                .filter_map(|r| accel.doc_index(&r.image_id))
                .filter(|&i| i != anchor_idx)
                .collect()
        };

        let total_scanned = candidate_indices.len();
        let mut scored: Vec<(usize, f32)> = candidate_indices
            .into_iter()
            .map(|idx| {
                let sim = anchor_vec
                    .cosine(&accel.doc_embeddings[idx])
                    .clamp(0.0, 1.0);
                (idx, sim)
            })
            .collect();

        scored.sort_by(|a, b| {
            b.1.total_cmp(&a.1)
                .then_with(|| index.docs[a.0].image_id.cmp(&index.docs[b.0].image_id))
        });

        let results = scored
            .into_iter()
            .take(top_k)
            .enumerate()
            .map(|(i, (idx, sim))| {
                let doc = &index.docs[idx];
                SimilarImageItem {
                    rank: i + 1,
                    image_id: doc.image_id.clone(),
                    original_url: doc.original_url.clone(),
                    canonical_description: doc.canonical_description.clone(),
                    source_provider: doc.source_provider.clone(),
                    shard_id: doc.shard_id,
                    similarity_score: (sim * 10_000.0).round() / 10_000.0,
                    similarity_pct: (sim * 1000.0).round() / 10.0,
                }
            })
            .collect();

        Ok(SimilarImagesResult {
            anchor_image_id: anchor_doc.image_id.clone(),
            anchor_url: anchor_doc.original_url.clone(),
            embedding_provenance: SemanticEmbedder::provenance(),
            total_scanned,
            results,
        })
    }

    /// Executes an ACI Creative Discovery query using an optional `CorpusSemanticAccelerator`
    /// for O(1) anchor vector resolution and precomputed candidate embeddings.
    pub fn discover_accelerated(
        index: &InvertedWeightIndex,
        accel: &CorpusSemanticAccelerator,
        req: &AciDiscoveryQuery,
    ) -> Result<AciDiscoveryResult, FabricError> {
        let original_query = req.query.trim().to_string();
        if original_query.is_empty() && req.positive_image_ids.is_empty() {
            return Err(FabricError::BadRequest(
                "query or positive_image_ids must be provided".to_string(),
            ));
        }

        let limit = req.limit.unwrap_or(12).clamp(1, 32);
        let diversity_lambda = req.diversity_lambda.unwrap_or(0.78).clamp(0.2, 1.0);

        let mut pos_vecs: Vec<SemanticEmbedding> = Vec::with_capacity(req.positive_image_ids.len());
        let mut pos_used: Vec<String> = Vec::with_capacity(req.positive_image_ids.len());
        for pid in &req.positive_image_ids {
            if let Some(idx) = accel.doc_index(pid) {
                pos_vecs.push(accel.doc_embeddings[idx].clone());
                pos_used.push(index.docs[idx].image_id.clone());
            }
        }

        let mut neg_vecs: Vec<SemanticEmbedding> = Vec::with_capacity(req.negative_image_ids.len());
        let mut neg_used: Vec<String> = Vec::with_capacity(req.negative_image_ids.len());
        for nid in &req.negative_image_ids {
            if let Some(idx) = accel.doc_index(nid) {
                neg_vecs.push(accel.doc_embeddings[idx].clone());
                neg_used.push(index.docs[idx].image_id.clone());
            }
        }

        let effective_query = match req.preserve_composition.as_deref() {
            Some(comp) if !comp.trim().is_empty() => format!("{original_query} {comp}"),
            _ => original_query.clone(),
        };

        let base_query_vec = SemanticEmbedder::embed_text(
            &effective_query,
            req.style.as_deref(),
            req.mood.as_deref(),
        );
        let steered_vec =
            SemanticEmbedder::steer_vector(&base_query_vec, &pos_vecs, &neg_vecs, 0.68, 0.42, 0.35);

        let pool_limit = (limit * 4).clamp(24, 96);
        let ml_out = index.infer(&WeightedQueryParams {
            prompt: effective_query,
            limit: pool_limit,
            deduplicate: true,
            diversity_lambda,
            aspect_ratio: req.aspect_ratio.clone(),
            style: req.style.clone(),
            mood: req.mood.clone(),
            ..Default::default()
        })?;

        let excluded_lower: Vec<String> = req
            .excluded_terms
            .iter()
            .map(|t| t.trim().to_ascii_lowercase())
            .filter(|t| !t.is_empty())
            .collect();
        let neg_id_set: HashSet<&str> = neg_used.iter().map(String::as_str).collect();

        let mut excluded_count = 0usize;
        let total_candidates_evaluated = ml_out.results.len();
        let mut fused: Vec<(WeightedInferenceCandidate, f32, f32)> =
            Vec::with_capacity(total_candidates_evaluated);

        for cand in ml_out.results {
            if neg_id_set.contains(cand.image_id.as_str()) {
                excluded_count += 1;
                continue;
            }
            if !excluded_lower.is_empty() {
                let hay = format!(
                    "{} {} {}",
                    cand.canonical_description,
                    cand.original_prompt.as_deref().unwrap_or(""),
                    cand.tags_preview.join(" ")
                )
                .to_ascii_lowercase();
                if excluded_lower.iter().any(|ex| hay.contains(ex)) {
                    excluded_count += 1;
                    continue;
                }
            }

            let sem_cos = if let Some(vec) = accel.embedding_for_id(&cand.image_id) {
                steered_vec.cosine(vec).clamp(0.0, 1.0)
            } else {
                let cand_text = format!(
                    "{} {}",
                    cand.canonical_description,
                    cand.tags_preview.join(" ")
                );
                let cand_vec = SemanticEmbedder::embed_text(&cand_text, None, None);
                steered_vec.cosine(&cand_vec).clamp(0.0, 1.0)
            };
            let ml_norm = (cand.likeness_pct / 100.0).clamp(0.0, 1.0);
            let fused_score = 0.62 * ml_norm + 0.38 * sem_cos;
            fused.push((cand, sem_cos, fused_score));
        }

        fused.sort_by(|a, b| {
            b.2.total_cmp(&a.2)
                .then_with(|| a.0.image_id.cmp(&b.0.image_id))
        });

        let items = fused
            .into_iter()
            .take(limit)
            .enumerate()
            .map(|(i, (cand, sem_cos, fused_score))| AciDiscoveryItem {
                rank: i + 1,
                candidate: cand,
                semantic_cosine: (sem_cos * 10_000.0).round() / 10_000.0,
                hybrid_fused_score: (fused_score * 10_000.0).round() / 10_000.0,
            })
            .collect();

        Ok(AciDiscoveryResult {
            trace: DiscoveryRefinementTrace {
                original_query,
                positive_anchors_used: pos_used,
                negative_repulsors_used: neg_used,
                excluded_terms: req.excluded_terms.clone(),
                preserved_composition: req.preserve_composition.clone(),
                embedding_provenance: SemanticEmbedder::provenance(),
                intent_preserved: true,
            },
            total_candidates_evaluated,
            excluded_count,
            items,
        })
    }

    /// Executes an ACI Creative Discovery query fusing:
    /// 1. Hybrid Inverted-Weight retrieval (`BM25F + TF-IDF Cosine + Concept IDF + Style/Mood`)
    /// 2. 128-d Semantic Vector similarity + Rocchio `"More like this"` / `"Less like this"` steering
    /// 3. Strict `"Exclude this characteristic"` filtering
    /// 4. MMR-like diversity balancing while preserving the creator's original query intention.
    pub fn discover(
        index: &InvertedWeightIndex,
        req: &AciDiscoveryQuery,
    ) -> Result<AciDiscoveryResult, FabricError> {
        let original_query = req.query.trim().to_string();
        if original_query.is_empty() && req.positive_image_ids.is_empty() {
            return Err(FabricError::BadRequest(
                "query or positive_image_ids must be provided".to_string(),
            ));
        }

        let limit = req.limit.unwrap_or(12).clamp(1, 32);
        let diversity_lambda = req.diversity_lambda.unwrap_or(0.78).clamp(0.2, 1.0);

        // Resolve positive ("More like this") and negative ("Less like this") anchor vectors
        let mut pos_vecs: Vec<SemanticEmbedding> = Vec::new();
        let mut pos_used: Vec<String> = Vec::new();
        for pid in &req.positive_image_ids {
            if let Some(doc) = index.docs.iter().find(|d| d.image_id == *pid) {
                pos_vecs.push(SemanticEmbedder::embed_doc(doc));
                pos_used.push(doc.image_id.clone());
            }
        }

        let mut neg_vecs: Vec<SemanticEmbedding> = Vec::new();
        let mut neg_used: Vec<String> = Vec::new();
        for nid in &req.negative_image_ids {
            if let Some(doc) = index.docs.iter().find(|d| d.image_id == *nid) {
                neg_vecs.push(SemanticEmbedder::embed_doc(doc));
                neg_used.push(doc.image_id.clone());
            }
        }

        // Preserve original creative query + optional composition framing
        let effective_query = match req.preserve_composition.as_deref() {
            Some(comp) if !comp.trim().is_empty() => format!("{original_query} {comp}"),
            _ => original_query.clone(),
        };

        let base_query_vec = SemanticEmbedder::embed_text(
            &effective_query,
            req.style.as_deref(),
            req.mood.as_deref(),
        );
        // Bounded drift guard: original query keeps weight alpha=0.68 so creative intention is never lost
        let steered_vec =
            SemanticEmbedder::steer_vector(&base_query_vec, &pos_vecs, &neg_vecs, 0.68, 0.42, 0.35);

        // Stage 1: Broad hybrid candidate pool from InvertedWeightIndex
        let pool_limit = (limit * 4).clamp(24, 96);
        let ml_out = index.infer(&WeightedQueryParams {
            prompt: effective_query,
            limit: pool_limit,
            deduplicate: true,
            diversity_lambda,
            aspect_ratio: req.aspect_ratio.clone(),
            style: req.style.clone(),
            mood: req.mood.clone(),
            ..Default::default()
        })?;

        let excluded_lower: Vec<String> = req
            .excluded_terms
            .iter()
            .map(|t| t.trim().to_ascii_lowercase())
            .filter(|t| !t.is_empty())
            .collect();
        let neg_id_set: HashSet<&str> = neg_used.iter().map(String::as_str).collect();

        // Stage 2: Second-stage reranking combining hybrid likeness + steered 128-d semantic cosine
        let mut excluded_count = 0usize;
        let total_candidates_evaluated = ml_out.results.len();
        let mut fused: Vec<(WeightedInferenceCandidate, f32, f32)> = Vec::new();

        for cand in ml_out.results {
            if neg_id_set.contains(cand.image_id.as_str()) {
                excluded_count += 1;
                continue;
            }
            if !excluded_lower.is_empty() {
                let hay = format!(
                    "{} {} {}",
                    cand.canonical_description,
                    cand.original_prompt.as_deref().unwrap_or(""),
                    cand.tags_preview.join(" ")
                )
                .to_ascii_lowercase();
                if excluded_lower.iter().any(|ex| hay.contains(ex)) {
                    excluded_count += 1;
                    continue;
                }
            }

            let cand_text = format!(
                "{} {}",
                cand.canonical_description,
                cand.tags_preview.join(" ")
            );
            let cand_vec = SemanticEmbedder::embed_text(&cand_text, None, None);
            let sem_cos = steered_vec.cosine(&cand_vec).clamp(0.0, 1.0);
            let ml_norm = (cand.likeness_pct / 100.0).clamp(0.0, 1.0);

            // Fused hybrid score: 62% lexical/concept/style/mood + 38% steered semantic vector
            let fused_score = 0.62 * ml_norm + 0.38 * sem_cos;
            fused.push((cand, sem_cos, fused_score));
        }

        fused.sort_by(|a, b| {
            b.2.total_cmp(&a.2)
                .then_with(|| a.0.image_id.cmp(&b.0.image_id))
        });

        let items = fused
            .into_iter()
            .take(limit)
            .enumerate()
            .map(|(i, (cand, sem_cos, fused_score))| AciDiscoveryItem {
                rank: i + 1,
                candidate: cand,
                semantic_cosine: (sem_cos * 10_000.0).round() / 10_000.0,
                hybrid_fused_score: (fused_score * 10_000.0).round() / 10_000.0,
            })
            .collect();

        Ok(AciDiscoveryResult {
            trace: DiscoveryRefinementTrace {
                original_query,
                positive_anchors_used: pos_used,
                negative_repulsors_used: neg_used,
                excluded_terms: req.excluded_terms.clone(),
                preserved_composition: req.preserve_composition.clone(),
                embedding_provenance: SemanticEmbedder::provenance(),
                intent_preserved: true,
            },
            total_candidates_evaluated,
            excluded_count,
            items,
        })
    }
}
