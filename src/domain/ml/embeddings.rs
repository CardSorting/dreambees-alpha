// [LAYER: DOMAIN]
//! Reproducible Multimodal Semantic Embeddings & Vector Similarity Engine (0% I/O).
//!
//! Implements Section 3.3 & Section 3.4 of the GALX ACI Commission:
//! - Deterministic 128-dimensional L2-normalized dense vector representation (`SemanticEmbedding`)
//!   mapping text prompts and image understanding records into a shared semantic space.
//! - Multi-channel signed feature projection across stemmed tokens, positional bigrams,
//!   character trigrams, visual ontology concepts, style/mood classifiers, and visual attributes.
//! - Stores explicit `EmbeddingProvenance` (model id, version, dim, L2-normalized) so
//!   embedding migrations are 100% reproducible.
//! - Supports Text-to-Image cosine retrieval, Image-to-Image visual/semantic similarity,
//!   and Rocchio contrastive query steering (`More like this` / `Less like this`).

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::domain::ml::mood_classifier::detect_query_moods;
use crate::domain::ml::style_classifier::detect_query_styles;
use crate::domain::ml::text_processing::{
    canonicalize_concepts, normalize_prompt, tokenize_positional,
};
use crate::domain::ml::weight_index::CompactAssetMeta;

/// Embedding vector dimensionality (compact, cache-friendly, SIMD-autovectorizable).
pub const EMBEDDING_DIM: usize = 128;

/// Reproducible embedding model identifier & version stored alongside vector artifacts.
pub const EMBEDDING_MODEL_ID: &str = "aci-multimodal-semantic-v1";
pub const EMBEDDING_MODEL_VERSION: u32 = 1;

/// Provenance descriptor for reproducible embedding migrations.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct EmbeddingProvenance {
    pub model_id: String,
    pub model_version: u32,
    pub dimensions: usize,
    pub l2_normalized: bool,
}

impl Default for EmbeddingProvenance {
    fn default() -> Self {
        Self {
            model_id: EMBEDDING_MODEL_ID.to_string(),
            model_version: EMBEDDING_MODEL_VERSION,
            dimensions: EMBEDDING_DIM,
            l2_normalized: true,
        }
    }
}

/// Compact L2-normalized dense semantic embedding vector.
#[derive(Debug, Clone, PartialEq)]
pub struct SemanticEmbedding {
    pub values: [f32; EMBEDDING_DIM],
}

impl Default for SemanticEmbedding {
    fn default() -> Self {
        Self {
            values: [0.0; EMBEDDING_DIM],
        }
    }
}

impl SemanticEmbedding {
    /// Cosine similarity (= inner product for L2-normalized vectors), clamped to `[-1.0, 1.0]`.
    #[inline]
    pub fn cosine(&self, other: &Self) -> f32 {
        let mut dot = 0.0f32;
        for i in 0..EMBEDDING_DIM {
            dot += self.values[i] * other.values[i];
        }
        dot.clamp(-1.0, 1.0)
    }

    /// Normalizes the vector in-place to unit L2 norm.
    pub fn normalize_in_place(&mut self) {
        let norm_sq: f32 = self.values.iter().map(|v| v * v).sum();
        if norm_sq > 1e-12 {
            let inv = 1.0 / norm_sq.sqrt();
            for v in &mut self.values {
                *v *= inv;
            }
        }
    }
}

/// Streaming zero-allocation FNV-1a 64-bit hash over `namespace:feature` in registers.
#[inline]
fn fnv1a_64_namespaced(namespace: &[u8], feature: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in namespace {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash ^= u64::from(b':');
    hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    for &b in feature {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

#[inline]
fn project_feature(vec: &mut [f32; EMBEDDING_DIM], namespace: &str, feature: &str, weight: f32) {
    if feature.is_empty() || weight == 0.0 {
        return;
    }
    let h1 = fnv1a_64_namespaced(namespace.as_bytes(), feature.as_bytes());
    let idx1 = (h1 as usize) % EMBEDDING_DIM;
    let sign1 = if (h1 >> 63) == 0 { 1.0f32 } else { -1.0f32 };
    vec[idx1] += sign1 * weight;

    // Second independent projection bucket (Count-Sketch / Achlioptas sparsity) reduces hash collisions
    let h2 = h1.wrapping_mul(0x9e37_79b9_7f4a_7c15).rotate_left(27);
    let idx2 = (h2 as usize) % EMBEDDING_DIM;
    let sign2 = if (h2 >> 63) == 0 { 1.0f32 } else { -1.0f32 };
    vec[idx2] += sign2 * (weight * 0.5);
}

/// Stateless multimodal/semantic encoder mapping both text prompts and indexed image documents
/// into the shared 128-d L2-normalized semantic space.
pub struct SemanticEmbedder;

impl SemanticEmbedder {
    pub fn provenance() -> EmbeddingProvenance {
        EmbeddingProvenance::default()
    }

    /// Encodes a natural-language query (plus optional style/mood filters) into the shared space.
    pub fn embed_text(
        text: &str,
        style_hint: Option<&str>,
        mood_hint: Option<&str>,
    ) -> SemanticEmbedding {
        let mut out = SemanticEmbedding::default();
        let positional = tokenize_positional(text);
        let normalized = normalize_prompt(text);
        let concepts = canonicalize_concepts(&positional);
        let styles = detect_query_styles(&positional);
        let moods = detect_query_moods(&positional);

        // 1. Stemmed unigrams
        for tok in &normalized {
            project_feature(&mut out.values, "tok", tok, 1.0);
            // Character trigrams for subword & typo resilience
            if tok.len() >= 4 {
                let bytes = tok.as_bytes();
                for w in bytes.windows(3) {
                    if let Ok(tri) = std::str::from_utf8(w) {
                        project_feature(&mut out.values, "tri", tri, 0.25);
                    }
                }
            }
        }

        // 2. Positional bigrams (phrase structure)
        for pair in positional.windows(2) {
            let bg = format!("{}_{}", pair[0], pair[1]);
            project_feature(&mut out.values, "bg", &bg, 1.35);
        }

        // 3. Visual Ontology concepts (cross-synonym semantic bridge)
        for concept in &concepts {
            project_feature(&mut out.values, "con", concept, 1.55);
        }

        // 4. Style & Mood distributions
        for (style_id, score) in &styles {
            project_feature(
                &mut out.values,
                "sty",
                style_id,
                1.4 * score.clamp(0.1, 1.0),
            );
        }
        for (mood_id, score) in &moods {
            project_feature(&mut out.values, "mod", mood_id, 1.3 * score.clamp(0.1, 1.0));
        }
        if let Some(s) = style_hint.map(str::trim).filter(|s| !s.is_empty()) {
            let canonical = if s.starts_with("style:") {
                s.to_string()
            } else {
                format!("style:{s}")
            };
            project_feature(&mut out.values, "sty", &canonical, 1.8);
        }
        if let Some(m) = mood_hint.map(str::trim).filter(|m| !m.is_empty()) {
            let canonical = if m.starts_with("mood:") {
                m.to_string()
            } else {
                format!("mood:{m}")
            };
            project_feature(&mut out.values, "mod", &canonical, 1.6);
        }

        out.normalize_in_place();
        out
    }

    /// Encodes an indexed shard image document into the same shared 128-d semantic space.
    pub fn embed_doc(doc: &CompactAssetMeta) -> SemanticEmbedding {
        let mut combined = String::with_capacity(
            doc.canonical_description.len()
                + doc.original_prompt.as_deref().map_or(0, str::len)
                + 64,
        );
        combined.push_str(&doc.canonical_description);
        if let Some(ref orig) = doc.original_prompt {
            combined.push(' ');
            combined.push_str(orig);
        }
        for tag in &doc.tags_preview {
            combined.push(' ');
            combined.push_str(tag);
        }
        Self::embed_text(&combined, None, None)
    }

    /// Rocchio-style contrastive query steering in embedding space:
    /// `v' = normalize(alpha * query + beta * mean(positives) - gamma * mean(negatives))`.
    ///
    /// Powers ACI `"More like this"` and `"Less like this"` while preserving the
    /// creator's original query direction (`alpha >= 0.55`).
    pub fn steer_vector(
        query: &SemanticEmbedding,
        positives: &[SemanticEmbedding],
        negatives: &[SemanticEmbedding],
        alpha: f32,
        beta: f32,
        gamma: f32,
    ) -> SemanticEmbedding {
        let mut steered = SemanticEmbedding::default();
        let pos_scale = if positives.is_empty() {
            0.0
        } else {
            beta / positives.len() as f32
        };
        let neg_scale = if negatives.is_empty() {
            0.0
        } else {
            gamma / negatives.len() as f32
        };

        for i in 0..EMBEDDING_DIM {
            let mut val = alpha * query.values[i];
            for p in positives {
                val += pos_scale * p.values[i];
            }
            for n in negatives {
                val -= neg_scale * n.values[i];
            }
            steered.values[i] = val;
        }
        steered.normalize_in_place();
        steered
    }
}

/// Epoch-bound O(1) document-ID lookup and contiguous 128-d semantic embedding matrix.
/// Built once per `InvertedWeightIndex` weight epoch to eliminate per-query linear scans and
/// redundant `SemanticEmbedder::embed_doc` recomputations on cold distinct queries.
#[derive(Debug, Clone, Default)]
pub struct CorpusSemanticAccelerator {
    pub image_id_to_doc: HashMap<String, usize>,
    pub doc_embeddings: Vec<SemanticEmbedding>,
}

impl CorpusSemanticAccelerator {
    pub fn build(docs: &[CompactAssetMeta]) -> Self {
        let mut image_id_to_doc = HashMap::with_capacity(docs.len());
        let mut doc_embeddings = Vec::with_capacity(docs.len());
        for (idx, doc) in docs.iter().enumerate() {
            image_id_to_doc.insert(doc.image_id.clone(), idx);
            doc_embeddings.push(SemanticEmbedder::embed_doc(doc));
        }
        Self {
            image_id_to_doc,
            doc_embeddings,
        }
    }

    #[inline]
    pub fn doc_index(&self, image_id: &str) -> Option<usize> {
        self.image_id_to_doc.get(image_id).copied()
    }

    #[inline]
    pub fn embedding_for_idx(&self, doc_idx: usize) -> Option<&SemanticEmbedding> {
        self.doc_embeddings.get(doc_idx)
    }

    #[inline]
    pub fn embedding_for_id(&self, image_id: &str) -> Option<&SemanticEmbedding> {
        self.doc_index(image_id)
            .and_then(|idx| self.doc_embeddings.get(idx))
    }
}

/// Lightweight in-memory dense vector index supporting Text-to-Image and Image-to-Image
/// cosine similarity search across a collection of indexed documents.
#[derive(Debug, Clone, Default)]
pub struct SemanticVectorIndex {
    pub provenance: EmbeddingProvenance,
    pub vectors: Vec<(String, SemanticEmbedding)>,
}

impl SemanticVectorIndex {
    /// Builds a dense semantic vector index from a slice of `CompactAssetMeta`s.
    pub fn build_from_docs(docs: &[CompactAssetMeta]) -> Self {
        let vectors = docs
            .iter()
            .map(|d| (d.image_id.clone(), SemanticEmbedder::embed_doc(d)))
            .collect();
        Self {
            provenance: EmbeddingProvenance::default(),
            vectors,
        }
    }

    /// Returns the stored embedding for a given `image_id`, if present.
    pub fn get(&self, image_id: &str) -> Option<&SemanticEmbedding> {
        self.vectors
            .iter()
            .find(|(id, _)| id == image_id)
            .map(|(_, v)| v)
    }

    /// Top-K cosine similarity search for any query vector, optionally excluding image IDs.
    pub fn search_vector(
        &self,
        query: &SemanticEmbedding,
        limit: usize,
        exclude_ids: &[&str],
    ) -> Vec<(usize, String, f32)> {
        let mut scored: Vec<(usize, String, f32)> = self
            .vectors
            .iter()
            .enumerate()
            .filter(|(_, (id, _))| !exclude_ids.contains(&id.as_str()))
            .map(|(doc_idx, (id, vec))| (doc_idx, id.clone(), query.cosine(vec)))
            .collect();
        scored.sort_by(|a, b| b.2.total_cmp(&a.2).then_with(|| a.0.cmp(&b.0)));
        scored.truncate(limit);
        scored
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_semantic_space_ranks_related_concepts_above_unrelated() {
        let q = SemanticEmbedder::embed_text(
            "atmospheric fantasy cathedral with warm golden lighting",
            None,
            None,
        );
        let good = SemanticEmbedder::embed_text(
            "monumental ancient fantasy temple bathed in warm golden hour sunlight",
            None,
            None,
        );
        let bad = SemanticEmbedder::embed_text(
            "minimalist monochrome corporate spreadsheet icon",
            None,
            None,
        );
        assert!(
            q.cosine(&good) > q.cosine(&bad) + 0.15,
            "expected good ({:.3}) > bad ({:.3})",
            q.cosine(&good),
            q.cosine(&bad)
        );
    }

    #[test]
    fn rocchio_steering_pulls_toward_positives_and_away_from_negatives() {
        let query = SemanticEmbedder::embed_text("cyberpunk city", None, None);
        let pos =
            SemanticEmbedder::embed_text("neon rain reflections in cyberpunk alley", None, None);
        let neg = SemanticEmbedder::embed_text("bright sunny desert highway", None, None);
        let steered =
            SemanticEmbedder::steer_vector(&query, &[pos.clone()], &[neg.clone()], 0.7, 0.4, 0.35);
        assert!(steered.cosine(&pos) > query.cosine(&pos));
        assert!(steered.cosine(&neg) < query.cosine(&neg));
    }
}
