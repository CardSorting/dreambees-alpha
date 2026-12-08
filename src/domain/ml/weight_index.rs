// [LAYER: DOMAIN]
//! Traditional ML Pseudo-Inference Weight Engine (zero-LLM).
//!
//! Builds a compact inverted weight model directly from `GLXB` media shards using
//! BM25F + TF-IDF Cosine + Visual Concept Ontology + Bigram Phrase Proximity +
//! Levenshtein Fuzzy Recovery + Perceptual/Near-Duplicate Deduplication + MMR Reranking.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use heav3ns_micro::parser::levenshtein;
use serde::{Deserialize, Serialize};

use crate::domain::lookup::mood_classifier::{
    detect_query_moods, finalize_document_moods, score_mood_tokens, MOOD_CATALOG,
};
use crate::domain::lookup::similarity::{
    canonicalize_concepts, normalize_prompt, tokenize_positional,
};
use crate::domain::lookup::style_classifier::{
    detect_query_styles, finalize_document_styles, score_structured_style_tags, score_style_tokens,
    STYLE_CATALOG,
};
use crate::domain::lookup::types::{ExtractionStatus, MediaAssetRecord};
use crate::domain::FabricError;
use crate::plumbing::compression::{compress_winner_take_all, decompress_checked};

const WEIGHT_MAGIC: &[u8; 4] = b"GLXW";
const WEIGHT_VERSION_V1: u16 = 1;
pub const CURRENT_WEIGHT_MODEL_VERSION: u32 = 9;
const MAX_TOP_TOKENS_PER_DOC: usize = 24;
const MAX_BIGRAM_POSTINGS: usize = 8_000;

/// Tunable hyperparameters for the traditional ML pseudo-inference ranker.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WeightModelConfig {
    pub bm25_k1: f32,
    pub bm25_b: f32,
    pub weight_bm25: f32,
    pub weight_cosine: f32,
    pub weight_concept: f32,
    pub weight_bigram: f32,
    pub weight_fuzzy: f32,
    pub weight_completeness: f32,
    #[serde(default = "default_weight_style")]
    pub weight_style: f32,
    #[serde(default = "default_weight_mood")]
    pub weight_mood: f32,
    pub dedup_jaccard_threshold: f32,
    pub default_mmr_lambda: f32,
}

fn default_weight_style() -> f32 {
    1.55
}

fn default_weight_mood() -> f32 {
    1.45
}

impl Default for WeightModelConfig {
    fn default() -> Self {
        Self {
            bm25_k1: 1.5,
            bm25_b: 0.75,
            weight_bm25: 1.0,
            weight_cosine: 2.2,
            weight_concept: 1.15,
            weight_bigram: 0.95,
            weight_fuzzy: 0.45,
            weight_completeness: 0.65,
            weight_style: default_weight_style(),
            weight_mood: default_weight_mood(),
            dedup_jaccard_threshold: 0.85,
            default_mmr_lambda: 0.78,
        }
    }
}

/// Compact per-document metadata stored inside the inverted weight index.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompactAssetMeta {
    pub doc_id: u32,
    pub shard_id: u16,
    pub image_id: String,
    pub creation_id: String,
    pub original_url: String,
    pub object_path: String,
    pub canonical_description: String,
    pub original_prompt: Option<String>,
    pub source_provider: String,
    pub source_count: u16,
    pub content_hash: Option<String>,
    pub perceptual_hash: Option<String>,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    pub doc_len: u16,
    pub l2_norm: f32,
    pub completeness_score: f32,
    /// Sorted top-weighted term IDs used for fast near-duplicate detection and MMR diversity.
    pub top_tokens: Vec<u32>,
    pub tags_preview: Vec<String>,
}

/// Transparent per-feature score breakdown for the inspector UI.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ScoreBreakdown {
    pub bm25_score: f32,
    pub cosine_score: f32,
    pub concept_score: f32,
    pub bigram_score: f32,
    pub fuzzy_score: f32,
    #[serde(default)]
    pub style_score: f32,
    #[serde(default)]
    pub mood_score: f32,
    pub completeness_prior: f32,
    pub raw_total: f32,
    pub likeness_pct: f32,
    pub query_coverage_pct: f32,
    pub dedup_cluster_size: usize,
    pub matched_terms: Vec<String>,
    pub matched_concepts: Vec<String>,
    pub matched_bigrams: Vec<String>,
    pub matched_fuzzy_terms: Vec<String>,
}

/// Ranked candidate returned by the pseudo-inference weight engine.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WeightedInferenceCandidate {
    pub rank: usize,
    pub shard_id: u16,
    pub image_id: String,
    pub creation_id: String,
    pub original_url: String,
    pub object_path: String,
    pub source_provider: String,
    pub canonical_description: String,
    pub original_prompt: Option<String>,
    pub tags_preview: Vec<String>,
    pub source_count: usize,
    pub score: f32,
    pub likeness_pct: f32,
    pub breakdown: ScoreBreakdown,
}

/// Parameters controlling a single zero-LLM pseudo-inference query.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WeightedQueryParams {
    pub prompt: String,
    /// Optional prior-turn context tokens with decaying weights (for multi-turn refinement).
    #[serde(default)]
    pub context_terms: Vec<(String, f32)>,
    pub limit: usize,
    pub deduplicate: bool,
    /// `0.0` = maximum diversity, `1.0` = pure relevance (MMR lambda).
    pub diversity_lambda: f32,
    pub source_filter: Option<String>,
    #[serde(default)]
    pub aspect_ratio: Option<String>,
    #[serde(default)]
    pub style: Option<String>,
    #[serde(default)]
    pub mood: Option<String>,
}

impl Default for WeightedQueryParams {
    fn default() -> Self {
        Self {
            prompt: String::new(),
            context_terms: Vec::new(),
            limit: 8,
            deduplicate: true,
            diversity_lambda: 0.78,
            source_filter: None,
            aspect_ratio: None,
            style: None,
            mood: None,
        }
    }
}

/// Visual style preset derived dynamically from the loaded shard corpus.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StyleCollectionItem {
    pub id: String,
    pub label: String,
    pub prompt_boost: String,
    pub preview_url: String,
    pub count: usize,
}

/// Emotional/atmospheric mood & vibe preset derived dynamically from the loaded shard corpus.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MoodCollectionItem {
    pub id: String,
    pub label: String,
    pub tagline: String,
    pub accent_hex: String,
    pub preview_url: String,
    pub count: usize,
}

/// Summary of a single weighted inference execution.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WeightedInferenceOutput {
    pub normalized_tokens: Vec<String>,
    pub expanded_concepts: Vec<String>,
    pub bigrams: Vec<String>,
    pub fuzzy_recoveries: Vec<(String, String)>,
    pub candidates_scored: usize,
    pub duplicates_collapsed: usize,
    pub total_indexed_docs: usize,
    pub total_shards_loaded: usize,
    pub results: Vec<WeightedInferenceCandidate>,
}

/// Telemetry snapshot describing the built traditional ML weight index.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WeightIndexStats {
    pub model_version: u32,
    pub total_docs: usize,
    pub vocab_size: usize,
    pub concept_count: usize,
    pub bigram_count: usize,
    pub total_shards_loaded: usize,
    pub total_records_scanned: usize,
    pub deduped_at_index_time: usize,
    pub build_duration_ms: u64,
    pub avg_doc_len: f32,
    pub source_distribution: BTreeMap<String, usize>,
}

/// Finalized, read-optimized traditional ML inverted weight index.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InvertedWeightIndex {
    pub model_version: u32,
    pub config: WeightModelConfig,
    pub terms: Vec<String>,
    #[serde(skip)]
    pub vocab: HashMap<String, u32>,
    #[serde(skip)]
    pub prefix_buckets: HashMap<u8, Vec<u32>>,
    pub idf: Vec<f32>,
    pub postings: Vec<Vec<(u32, f32)>>,
    pub concept_idf: HashMap<String, f32>,
    pub concept_postings: HashMap<String, Vec<(u32, f32)>>,
    #[serde(default)]
    pub mood_idf: HashMap<String, f32>,
    #[serde(default)]
    pub mood_postings: HashMap<String, Vec<(u32, f32)>>,
    #[serde(default)]
    pub style_idf: HashMap<String, f32>,
    #[serde(default)]
    pub style_postings: HashMap<String, Vec<(u32, f32)>>,
    pub bigram_postings: HashMap<u64, Vec<u32>>,
    pub docs: Vec<CompactAssetMeta>,
    pub avg_doc_len: f32,
    pub total_shards_loaded: usize,
    pub total_records_scanned: usize,
    pub deduped_at_index_time: usize,
    pub build_duration_ms: u64,
    pub source_distribution: BTreeMap<String, usize>,
}

impl Default for InvertedWeightIndex {
    fn default() -> Self {
        Self {
            model_version: 1,
            config: WeightModelConfig::default(),
            terms: Vec::new(),
            vocab: HashMap::new(),
            prefix_buckets: HashMap::new(),
            idf: Vec::new(),
            postings: Vec::new(),
            concept_idf: HashMap::new(),
            concept_postings: HashMap::new(),
            mood_idf: HashMap::new(),
            mood_postings: HashMap::new(),
            style_idf: HashMap::new(),
            style_postings: HashMap::new(),
            bigram_postings: HashMap::new(),
            docs: Vec::new(),
            avg_doc_len: 1.0,
            total_shards_loaded: 0,
            total_records_scanned: 0,
            deduped_at_index_time: 0,
            build_duration_ms: 0,
            source_distribution: BTreeMap::new(),
        }
    }
}

/// Streaming builder that constructs an [`InvertedWeightIndex`] directly from shard records.
pub struct WeightIndexBuilder {
    config: WeightModelConfig,
    terms: Vec<String>,
    vocab: HashMap<String, u32>,
    postings: Vec<Vec<(u32, f32)>>,
    concept_postings: HashMap<String, Vec<(u32, f32)>>,
    mood_postings: HashMap<String, Vec<(u32, f32)>>,
    style_postings: HashMap<String, Vec<(u32, f32)>>,
    bigram_postings: HashMap<u64, Vec<u32>>,
    docs: Vec<CompactAssetMeta>,
    seen_image_ids: HashMap<String, u32>,
    seen_hashes: HashMap<String, u32>,
    seen_urls: HashMap<String, u32>,
    total_doc_len: u64,
    total_records_scanned: usize,
    deduped_at_index_time: usize,
    shards_seen: HashSet<u16>,
    source_distribution: BTreeMap<String, usize>,
}

impl Default for WeightIndexBuilder {
    fn default() -> Self {
        Self::new(WeightModelConfig::default())
    }
}

impl WeightIndexBuilder {
    pub fn new(config: WeightModelConfig) -> Self {
        Self {
            config,
            terms: Vec::new(),
            vocab: HashMap::new(),
            postings: Vec::new(),
            concept_postings: HashMap::new(),
            mood_postings: HashMap::new(),
            style_postings: HashMap::new(),
            bigram_postings: HashMap::new(),
            docs: Vec::new(),
            seen_image_ids: HashMap::new(),
            seen_hashes: HashMap::new(),
            seen_urls: HashMap::new(),
            total_doc_len: 0,
            total_records_scanned: 0,
            deduped_at_index_time: 0,
            shards_seen: HashSet::new(),
            source_distribution: BTreeMap::new(),
        }
    }

    /// Streams a single `MediaAssetRecord` from a shard into the weight builder.
    /// Returns `true` if indexed as a new unique document, `false` if skipped/deduplicated.
    pub fn ingest_record(&mut self, shard_id: u16, record: &MediaAssetRecord) -> bool {
        self.total_records_scanned += 1;
        self.shards_seen.insert(shard_id);

        if matches!(record.status, ExtractionStatus::Failed { .. }) {
            return false;
        }
        if record.original_url.trim().is_empty() || is_blocked_media_url(&record.original_url) {
            return false;
        }

        let norm_url = normalize_url_key(&record.original_url);
        let dedup_existing = self
            .seen_image_ids
            .get(&record.image_id)
            .copied()
            .or_else(|| {
                record
                    .file_metadata
                    .content_hash
                    .as_deref()
                    .and_then(|h| self.seen_hashes.get(h).copied())
            })
            .or_else(|| {
                record
                    .file_metadata
                    .perceptual_hash
                    .as_deref()
                    .and_then(|h| self.seen_hashes.get(h).copied())
            })
            .or_else(|| self.seen_urls.get(&norm_url).copied());

        if let Some(existing_doc_id) = dedup_existing {
            self.deduped_at_index_time += 1;
            if let Some(meta) = self.docs.get_mut(existing_doc_id as usize) {
                meta.source_count = meta
                    .source_count
                    .saturating_add(record.source_references.len().max(1) as u16);
                if meta.original_prompt.is_none() && record.original_prompt.is_some() {
                    meta.original_prompt = record.original_prompt.clone();
                }
            }
            return false;
        }

        let doc_id = self.docs.len() as u32;
        let source_provider = detect_source_provider(&record.original_url, &record.creation_id);
        let placeholder = is_placeholder_description(&record.canonical_description);

        let mut term_weights: HashMap<u32, f32> = HashMap::new();
        let mut concept_weights: HashMap<String, f32> = HashMap::new();
        let mut mood_weights: HashMap<String, f32> = HashMap::new();
        let mut style_weights: HashMap<String, f32> = HashMap::new();
        let mut bigrams_seen: HashSet<u64> = HashSet::new();

        // 1. Original prompt (highest signal when present)
        if let Some(ref prompt) = record.original_prompt {
            let cleaned = strip_prompt_boilerplate(prompt);
            self.accumulate_field(
                &cleaned,
                1.9,
                &mut term_weights,
                &mut concept_weights,
                &mut mood_weights,
                &mut style_weights,
                &mut bigrams_seen,
            );
        }

        // 2. Canonical description (down-weighted if bare crawler placeholder)
        let desc_weight = if placeholder { 0.35 } else { 1.6 };
        let cleaned_desc = strip_prompt_boilerplate(&record.canonical_description);
        self.accumulate_field(
            &cleaned_desc,
            desc_weight,
            &mut term_weights,
            &mut concept_weights,
            &mut mood_weights,
            &mut style_weights,
            &mut bigrams_seen,
        );

        // 3. Prompt aliases
        for alias in &record.prompt_aliases {
            self.accumulate_field(
                alias,
                1.5,
                &mut term_weights,
                &mut concept_weights,
                &mut mood_weights,
                &mut style_weights,
                &mut bigrams_seen,
            );
        }

        // 4. Retrieval tags (both text tokens and structured checkpoint/Booru provenance tags)
        score_structured_style_tags(&record.retrieval_tags, &mut style_weights);
        for tag in &record.retrieval_tags {
            self.accumulate_field(
                tag,
                1.4,
                &mut term_weights,
                &mut concept_weights,
                &mut mood_weights,
                &mut style_weights,
                &mut bigrams_seen,
            );
        }

        // 5. Visual attributes
        let attrs = &record.visual_attributes;
        for opt in [
            &attrs.subject,
            &attrs.environment,
            &attrs.composition,
            &attrs.camera_viewpoint,
            &attrs.lighting,
            &attrs.artistic_style,
            &attrs.mood,
        ]
        .into_iter()
        .flatten()
        {
            self.accumulate_field(
                opt,
                1.3,
                &mut term_weights,
                &mut concept_weights,
                &mut mood_weights,
                &mut style_weights,
                &mut bigrams_seen,
            );
        }
        for list in [
            &attrs.appearance,
            &attrs.clothing_objects,
            &attrs.color_palette,
            &attrs.distinctive_details,
        ] {
            for item in list {
                self.accumulate_field(
                    item,
                    1.2,
                    &mut term_weights,
                    &mut concept_weights,
                    &mut mood_weights,
                    &mut style_weights,
                    &mut bigrams_seen,
                );
            }
        }

        let doc_len = term_weights.len().min(u16::MAX as usize) as u16;
        self.total_doc_len += doc_len as u64;

        // Compute top tokens for fast MMR and near-duplicate Jaccard
        let mut ranked_terms: Vec<(u32, f32)> =
            term_weights.iter().map(|(&k, &v)| (k, v)).collect();
        ranked_terms.sort_by(|a, b| {
            b.1.partial_cmp(&a.1)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.0.cmp(&b.0))
        });
        let mut top_tokens: Vec<u32> = ranked_terms
            .iter()
            .take(MAX_TOP_TOKENS_PER_DOC)
            .map(|(tid, _)| *tid)
            .collect();
        top_tokens.sort_unstable();

        // Populate postings
        for (tid, w) in term_weights {
            self.postings[tid as usize].push((doc_id, w));
        }
        for (concept, w) in concept_weights {
            self.concept_postings
                .entry(concept)
                .or_default()
                .push((doc_id, w));
        }
        // Apply 4-layer Zenith Mood Classifier: opposition damping + L1 purity + top-3 pruning
        for (mood, w) in finalize_document_moods(mood_weights) {
            self.mood_postings
                .entry(mood)
                .or_default()
                .push((doc_id, w));
        }
        // Apply 4-layer Zenith Style Classifier: opposition damping + L1 purity + top-2 pruning
        for (style, w) in finalize_document_styles(style_weights) {
            self.style_postings
                .entry(style)
                .or_default()
                .push((doc_id, w));
        }
        for bg in bigrams_seen {
            let list = self.bigram_postings.entry(bg).or_default();
            if list.len() < MAX_BIGRAM_POSTINGS {
                list.push(doc_id);
            }
        }

        // Metadata completeness prior in [0.0, 1.0]
        let mut completeness = 0.0f32;
        if record
            .original_prompt
            .as_deref()
            .map(|p| p.trim().len() >= 12)
            .unwrap_or(false)
        {
            completeness += 0.55;
        }
        if !placeholder && record.canonical_description.trim().len() >= 20 {
            completeness += 0.25;
        }
        if !record.retrieval_tags.is_empty() {
            completeness += 0.12;
        }
        if !record.prompt_aliases.is_empty() {
            completeness += 0.08;
        }
        completeness = completeness.min(1.0);

        let tags_preview: Vec<String> = record.retrieval_tags.iter().take(8).cloned().collect();

        self.seen_image_ids.insert(record.image_id.clone(), doc_id);
        if let Some(ref ch) = record.file_metadata.content_hash {
            self.seen_hashes.insert(ch.clone(), doc_id);
        }
        if let Some(ref ph) = record.file_metadata.perceptual_hash {
            self.seen_hashes.insert(ph.clone(), doc_id);
        }
        self.seen_urls.insert(norm_url, doc_id);
        *self
            .source_distribution
            .entry(source_provider.clone())
            .or_insert(0) += 1;

        self.docs.push(CompactAssetMeta {
            doc_id,
            shard_id,
            image_id: record.image_id.clone(),
            creation_id: record.creation_id.clone(),
            original_url: record.original_url.clone(),
            object_path: record.object_path.clone(),
            canonical_description: truncate_chars(&record.canonical_description, 360),
            original_prompt: record
                .original_prompt
                .as_deref()
                .map(|p| truncate_chars(p, 360)),
            source_provider,
            source_count: record.source_references.len().max(1).min(u16::MAX as usize) as u16,
            content_hash: record.file_metadata.content_hash.clone(),
            perceptual_hash: record.file_metadata.perceptual_hash.clone(),
            width: record.file_metadata.width,
            height: record.file_metadata.height,
            doc_len,
            l2_norm: 1.0,
            completeness_score: completeness,
            top_tokens,
            tags_preview,
        });

        true
    }

    #[allow(clippy::too_many_arguments)]
    fn accumulate_field(
        &mut self,
        text: &str,
        field_weight: f32,
        term_weights: &mut HashMap<u32, f32>,
        concept_weights: &mut HashMap<String, f32>,
        mood_weights: &mut HashMap<String, f32>,
        style_weights: &mut HashMap<String, f32>,
        bigrams_seen: &mut HashSet<u64>,
    ) {
        if text.trim().is_empty() {
            return;
        }
        let positional = tokenize_positional(text);
        if positional.is_empty() {
            return;
        }
        let mut unique_tokens = Vec::with_capacity(positional.len());
        let mut seen = HashSet::with_capacity(positional.len());
        for tok in &positional {
            let tid = self.intern_term(tok);
            *term_weights.entry(tid).or_insert(0.0) += field_weight;
            if seen.insert(tok.as_str()) {
                unique_tokens.push(tok.clone());
            }
        }
        for pair in positional.windows(2) {
            bigrams_seen.insert(hash_bigram(&pair[0], &pair[1]));
        }
        for concept in expand_visual_concepts(&unique_tokens) {
            *concept_weights.entry(concept).or_insert(0.0) += field_weight;
        }
        score_mood_tokens(&positional, field_weight, mood_weights);
        score_style_tokens(&positional, field_weight, style_weights);
    }

    fn intern_term(&mut self, token: &str) -> u32 {
        if let Some(&id) = self.vocab.get(token) {
            return id;
        }
        let id = self.terms.len() as u32;
        self.terms.push(token.to_string());
        self.vocab.insert(token.to_string(), id);
        self.postings.push(Vec::new());
        id
    }

    /// Finalizes IDF tables, L2 cosine norms, and statistics into a query-ready index.
    pub fn finalize(mut self, build_duration_ms: u64) -> InvertedWeightIndex {
        let n = self.docs.len().max(1) as f32;
        let avg_doc_len = if self.docs.is_empty() {
            1.0
        } else {
            (self.total_doc_len as f32 / n).max(1.0)
        };

        let mut idf = vec![0.0f32; self.terms.len()];
        let mut doc_sq_norms = vec![0.0f32; self.docs.len()];

        for (tid, posting) in self.postings.iter().enumerate() {
            let df = posting.len() as f32;
            let term_idf = (((n - df + 0.5) / (df + 0.5)) + 1.0).ln().max(0.05);
            idf[tid] = term_idf;
            for &(doc_id, tf) in posting {
                let w = (1.0 + tf.ln().max(0.0)) * term_idf;
                doc_sq_norms[doc_id as usize] += w * w;
            }
        }

        for (doc, sq) in self.docs.iter_mut().zip(doc_sq_norms.into_iter()) {
            doc.l2_norm = sq.sqrt().max(1e-6);
        }

        let mut concept_idf = HashMap::with_capacity(self.concept_postings.len());
        for (concept, posting) in &self.concept_postings {
            let df = posting.len() as f32;
            let c_idf = (((n - df + 0.5) / (df + 0.5)) + 1.0).ln().max(0.1);
            concept_idf.insert(concept.clone(), c_idf);
        }

        let mut mood_idf = HashMap::with_capacity(self.mood_postings.len());
        for (mood, posting) in &mut self.mood_postings {
            // Sort each mood's postings by descending purity weight so top exemplars are O(1)
            posting.sort_by(|a, b| {
                b.1.partial_cmp(&a.1)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| a.0.cmp(&b.0))
            });
            let df = posting.len() as f32;
            let m_idf = (((n - df + 0.5) / (df + 0.5)) + 1.0).ln().max(0.1);
            mood_idf.insert(mood.clone(), m_idf);
        }

        let mut style_idf = HashMap::with_capacity(self.style_postings.len());
        for (style, posting) in &mut self.style_postings {
            posting.sort_by(|a, b| {
                b.1.partial_cmp(&a.1)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| a.0.cmp(&b.0))
            });
            let df = posting.len() as f32;
            let s_idf = (((n - df + 0.5) / (df + 0.5)) + 1.0).ln().max(0.1);
            style_idf.insert(style.clone(), s_idf);
        }

        let mut index = InvertedWeightIndex {
            model_version: CURRENT_WEIGHT_MODEL_VERSION,
            config: self.config,
            terms: self.terms,
            vocab: self.vocab,
            prefix_buckets: HashMap::new(),
            idf,
            postings: self.postings,
            concept_idf,
            concept_postings: self.concept_postings,
            mood_idf,
            mood_postings: self.mood_postings,
            style_idf,
            style_postings: self.style_postings,
            bigram_postings: self.bigram_postings,
            docs: self.docs,
            avg_doc_len,
            total_shards_loaded: self.shards_seen.len(),
            total_records_scanned: self.total_records_scanned,
            deduped_at_index_time: self.deduped_at_index_time,
            build_duration_ms,
            source_distribution: self.source_distribution,
        };
        index.rebuild_prefix_buckets();
        index
    }
}

impl InvertedWeightIndex {
    /// Rebuilds the in-memory `vocab`, prefix buckets, and backfills mood postings if loading a v1 cache.
    pub fn rebuild_vocab_map(&mut self) {
        self.vocab.clear();
        self.vocab.reserve(self.terms.len());
        for (idx, term) in self.terms.iter().enumerate() {
            self.vocab.insert(term.clone(), idx as u32);
        }
        self.rebuild_prefix_buckets();
        if self.mood_postings.is_empty() && !self.docs.is_empty() {
            self.backfill_mood_postings_from_docs();
        }
        if self.style_postings.is_empty() && !self.docs.is_empty() {
            self.backfill_style_postings_from_docs();
        }
    }

    fn backfill_style_postings_from_docs(&mut self) {
        let mut postings: HashMap<String, Vec<(u32, f32)>> = HashMap::new();
        for doc in &self.docs {
            let mut raw: HashMap<String, f32> = HashMap::new();
            score_structured_style_tags(&doc.tags_preview, &mut raw);
            if let Some(ref prompt) = doc.original_prompt {
                score_style_tokens(&tokenize_positional(prompt), 1.9, &mut raw);
            }
            score_style_tokens(
                &tokenize_positional(&doc.canonical_description),
                1.4,
                &mut raw,
            );
            for (style, w) in finalize_document_styles(raw) {
                postings.entry(style).or_default().push((doc.doc_id, w));
            }
        }
        let n = self.docs.len().max(1) as f32;
        let mut style_idf = HashMap::with_capacity(postings.len());
        for (style, list) in &mut postings {
            list.sort_by(|a, b| {
                b.1.partial_cmp(&a.1)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| a.0.cmp(&b.0))
            });
            let df = list.len() as f32;
            let s_idf = (((n - df + 0.5) / (df + 0.5)) + 1.0).ln().max(0.1);
            style_idf.insert(style.clone(), s_idf);
        }
        self.style_postings = postings;
        self.style_idf = style_idf;
        self.model_version = CURRENT_WEIGHT_MODEL_VERSION;
    }

    fn backfill_mood_postings_from_docs(&mut self) {
        let mut postings: HashMap<String, Vec<(u32, f32)>> = HashMap::new();
        for doc in &self.docs {
            let mut raw: HashMap<String, f32> = HashMap::new();
            if let Some(ref prompt) = doc.original_prompt {
                score_mood_tokens(&tokenize_positional(prompt), 1.9, &mut raw);
            }
            score_mood_tokens(
                &tokenize_positional(&doc.canonical_description),
                1.4,
                &mut raw,
            );
            for (mood, w) in finalize_document_moods(raw) {
                postings.entry(mood).or_default().push((doc.doc_id, w));
            }
        }
        let n = self.docs.len().max(1) as f32;
        let mut mood_idf = HashMap::with_capacity(postings.len());
        for (mood, list) in &mut postings {
            list.sort_by(|a, b| {
                b.1.partial_cmp(&a.1)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| a.0.cmp(&b.0))
            });
            let df = list.len() as f32;
            let m_idf = (((n - df + 0.5) / (df + 0.5)) + 1.0).ln().max(0.1);
            mood_idf.insert(mood.clone(), m_idf);
        }
        self.mood_postings = postings;
        self.mood_idf = mood_idf;
        self.model_version = CURRENT_WEIGHT_MODEL_VERSION;
    }

    fn rebuild_prefix_buckets(&mut self) {
        self.prefix_buckets.clear();
        for (idx, term) in self.terms.iter().enumerate() {
            if let Some(&first) = term.as_bytes().first() {
                self.prefix_buckets
                    .entry(first)
                    .or_default()
                    .push(idx as u32);
            }
        }
    }

    pub fn stats(&self) -> WeightIndexStats {
        WeightIndexStats {
            model_version: self.model_version,
            total_docs: self.docs.len(),
            vocab_size: self.terms.len(),
            concept_count: self.concept_postings.len(),
            bigram_count: self.bigram_postings.len(),
            total_shards_loaded: self.total_shards_loaded,
            total_records_scanned: self.total_records_scanned,
            deduped_at_index_time: self.deduped_at_index_time,
            build_duration_ms: self.build_duration_ms,
            avg_doc_len: self.avg_doc_len,
            source_distribution: self.source_distribution.clone(),
        }
    }

    /// Serializes the weight index into a compressed `GLXW` v1 binary envelope.
    pub fn encode_glxw(&self) -> Result<Vec<u8>, FabricError> {
        let raw = serde_json::to_vec(self)
            .map_err(|e| FabricError::Internal(format!("failed to serialize weight index: {e}")))?;
        let raw_len: u32 = raw.len().try_into().map_err(|_| {
            FabricError::BadRequest("weight index exceeds u32::MAX bytes".to_string())
        })?;
        let (encoding, payload) = compress_winner_take_all(&raw).map_err(FabricError::Internal)?;
        let mut out = Vec::with_capacity(11 + payload.len());
        out.extend_from_slice(WEIGHT_MAGIC);
        out.extend_from_slice(&WEIGHT_VERSION_V1.to_le_bytes());
        out.push(encoding);
        out.extend_from_slice(&raw_len.to_le_bytes());
        out.extend_from_slice(&payload);
        Ok(out)
    }

    /// Decodes a compressed `GLXW` v1 weight index and rebuilds its lookup table.
    pub fn decode_glxw(bytes: &[u8]) -> Result<Self, FabricError> {
        if bytes.len() < 11 {
            return Err(FabricError::BadRequest(
                "GLXW weight file too short for header".to_string(),
            ));
        }
        if &bytes[0..4] != WEIGHT_MAGIC {
            return Err(FabricError::BadRequest(
                "invalid GLXW weight file magic header".to_string(),
            ));
        }
        let version = u16::from_le_bytes([bytes[4], bytes[5]]);
        if version != WEIGHT_VERSION_V1 {
            return Err(FabricError::BadRequest(format!(
                "unsupported GLXW weight version {version}"
            )));
        }
        let encoding = bytes[6];
        let raw_len = u32::from_le_bytes([bytes[7], bytes[8], bytes[9], bytes[10]]) as usize;
        let raw =
            decompress_checked(encoding, raw_len, &bytes[11..]).map_err(FabricError::BadRequest)?;
        let mut index: Self = serde_json::from_slice(&raw)
            .map_err(|e| FabricError::BadRequest(format!("invalid GLXW payload: {e}")))?;
        index.rebuild_vocab_map();
        Ok(index)
    }

    /// Executes high-velocity zero-LLM traditional ML pseudo-inference against the shard weights.
    pub fn infer(
        &self,
        params: &WeightedQueryParams,
    ) -> Result<WeightedInferenceOutput, FabricError> {
        let trimmed = params.prompt.trim();
        if trimmed.is_empty() {
            return Err(FabricError::BadRequest(
                "prompt must not be empty".to_string(),
            ));
        }
        let limit = params.limit.clamp(1, 32);
        let primary_tokens = normalize_prompt(trimmed);
        if primary_tokens.is_empty() {
            return Err(FabricError::BadRequest(
                "prompt contains no searchable visual terms".to_string(),
            ));
        }

        // Merge primary prompt tokens (weight 1.0) with optional multi-turn context tokens
        let mut query_term_weights: BTreeMap<String, f32> = BTreeMap::new();
        for (tok, w) in &params.context_terms {
            if *w > 0.05 {
                let entry = query_term_weights.entry(tok.clone()).or_insert(0.0);
                *entry = entry.max(*w);
            }
        }
        for tok in &primary_tokens {
            query_term_weights.insert(tok.clone(), 1.0);
        }

        let all_query_tokens: Vec<String> = query_term_weights.keys().cloned().collect();
        let expanded_concepts = expand_visual_concepts(&all_query_tokens);

        let positional_query = tokenize_positional(trimmed);
        let mut query_bigrams: Vec<(u64, String)> = Vec::new();
        let mut seen_bg: HashSet<u64> = HashSet::new();
        for pair in positional_query.windows(2) {
            let h = hash_bigram(&pair[0], &pair[1]);
            if seen_bg.insert(h) {
                query_bigrams.push((h, format!("{} {}", pair[0], pair[1])));
            }
        }

        if self.docs.is_empty() {
            return Ok(WeightedInferenceOutput {
                normalized_tokens: primary_tokens,
                expanded_concepts,
                bigrams: query_bigrams.into_iter().map(|(_, s)| s).collect(),
                fuzzy_recoveries: Vec::new(),
                candidates_scored: 0,
                duplicates_collapsed: 0,
                total_indexed_docs: 0,
                total_shards_loaded: self.total_shards_loaded,
                results: Vec::new(),
            });
        }

        // Zero-allocation hot accumulators per candidate doc_id (bitmasks instead of Vec<String>!)
        #[derive(Default, Clone, Copy)]
        struct Acc {
            bm25: f32,
            cosine_dot: f32,
            concept: f32,
            bigram: f32,
            fuzzy: f32,
            style: f32,
            mood: f32,
            term_mask: u64,
            concept_mask: u32,
            bigram_mask: u32,
            fuzzy_mask: u16,
        }

        let query_terms_vec: Vec<(String, f32)> = query_term_weights.into_iter().collect();
        let primary_term_indices: Vec<usize> = query_terms_vec
            .iter()
            .enumerate()
            .filter(|(_, (t, _))| primary_tokens.contains(t))
            .map(|(idx, _)| idx)
            .collect();

        let mut accs: HashMap<u32, Acc> = HashMap::new();
        let mut query_sq_norm = 0.0f32;
        let mut fuzzy_recoveries: Vec<(String, String)> = Vec::new();

        let k1 = self.config.bm25_k1;
        let b = self.config.bm25_b;
        let avgdl = self.avg_doc_len.max(1.0);

        // 1. Exact BM25F + Cosine TF-IDF accumulation
        for (q_idx, (term, q_weight)) in query_terms_vec.iter().enumerate() {
            if let Some(&tid) = self.vocab.get(term) {
                let idf = self.idf[tid as usize];
                let q_tfidf = *q_weight * idf;
                query_sq_norm += q_tfidf * q_tfidf;
                let bit = if q_idx < 64 { 1u64 << q_idx } else { 0 };

                for &(doc_id, tf) in &self.postings[tid as usize] {
                    let dl = self.docs[doc_id as usize].doc_len.max(1) as f32;
                    let denom = tf + k1 * (1.0 - b + b * (dl / avgdl));
                    let bm25_contrib = *q_weight * idf * ((tf * (k1 + 1.0)) / denom.max(1e-6));
                    let d_tfidf = (1.0 + tf.ln().max(0.0)) * idf;

                    let entry = accs.entry(doc_id).or_default();
                    entry.bm25 += bm25_contrib;
                    entry.cosine_dot += q_tfidf * d_tfidf;
                    entry.term_mask |= bit;
                }
            } else if term.len() >= 4 {
                // 2. Prefix-bucketed Levenshtein fuzzy typo recovery via HEAV3NS-MICRO
                if let Some((best_tid, best_term, dist)) = self.find_fuzzy_vocab_match(term) {
                    let f_idx = fuzzy_recoveries.len();
                    fuzzy_recoveries.push((term.clone(), best_term));
                    let f_bit = if f_idx < 16 { 1u16 << f_idx } else { 0 };
                    let idf = self.idf[best_tid as usize];
                    let decay = if dist == 1 { 0.65 } else { 0.38 };
                    for &(doc_id, tf) in &self.postings[best_tid as usize] {
                        let dl = self.docs[doc_id as usize].doc_len.max(1) as f32;
                        let denom = tf + k1 * (1.0 - b + b * (dl / avgdl));
                        let fuzzy_contrib =
                            *q_weight * decay * idf * ((tf * (k1 + 1.0)) / denom.max(1e-6));
                        let entry = accs.entry(doc_id).or_default();
                        entry.fuzzy += fuzzy_contrib;
                        entry.fuzzy_mask |= f_bit;
                    }
                }
            }
        }

        // 3. Visual Concept Ontology IDF accumulation
        for (c_idx, concept) in expanded_concepts.iter().enumerate() {
            if let Some(postings) = self.concept_postings.get(concept) {
                let c_idf = self.concept_idf.get(concept).copied().unwrap_or(0.5);
                let c_bit = if c_idx < 32 { 1u32 << c_idx } else { 0 };
                for &(doc_id, cw) in postings {
                    let entry = accs.entry(doc_id).or_default();
                    entry.concept += c_idf * (1.0 + cw.ln().max(0.0));
                    entry.concept_mask |= c_bit;
                }
            }
        }

        // 4. First-class Zenith Style axis weight (orthogonal to prompt & mood!)
        if let Some(raw_style) = params
            .style
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("any"))
        {
            let style_key = if raw_style.starts_with("style:") {
                raw_style.to_string()
            } else {
                format!("style:{raw_style}")
            };
            if let Some(postings) = self.style_postings.get(&style_key) {
                let s_idf = self.style_idf.get(&style_key).copied().unwrap_or(1.2);
                let mut matched_existing = 0usize;
                for &(doc_id, sw) in postings {
                    if let Some(entry) = accs.get_mut(&doc_id) {
                        entry.style += s_idf * (1.8 + sw.ln().max(0.0));
                        matched_existing += 1;
                    }
                }
                // Cold-start guard: if sparse prompt matched < limit docs in this style,
                // admit top pre-sorted high-purity exemplars so explicit style never returns empty.
                if matched_existing < limit {
                    for &(doc_id, sw) in postings.iter().take(limit.saturating_mul(6).min(120)) {
                        let entry = accs.entry(doc_id).or_default();
                        if entry.style == 0.0 {
                            entry.style = s_idf * (1.2 + sw.ln().max(0.0));
                        }
                    }
                }
            }
        } else {
            // Subtle organic style alignment when prompt explicitly names an artistic medium
            for (style, q_sw) in detect_query_styles(&positional_query) {
                if let Some(postings) = self.style_postings.get(&style) {
                    let s_idf = self.style_idf.get(&style).copied().unwrap_or(0.6);
                    for &(doc_id, sw) in postings {
                        if let Some(entry) = accs.get_mut(&doc_id) {
                            entry.style += 0.35 * q_sw * s_idf * (1.0 + sw.ln().max(0.0));
                        }
                    }
                }
            }
        }

        // 5. First-class Mood / Vibe emotional axis weight (invokes unique mood-aligned shards!)
        let active_mood_key = params
            .mood
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("any"))
            .map(|m| {
                if m.starts_with("mood:") {
                    m.to_string()
                } else {
                    format!("mood:{m}")
                }
            });
        if let Some(ref mood_key) = active_mood_key {
            if let Some(postings) = self.mood_postings.get(mood_key) {
                let m_idf = self.mood_idf.get(mood_key).copied().unwrap_or(1.2);
                let mut matched_existing = 0usize;
                for &(doc_id, mw) in postings {
                    if let Some(entry) = accs.get_mut(&doc_id) {
                        // Strong multiplicative resonance with existing prompt relevance
                        entry.mood += m_idf * (1.8 + mw.ln().max(0.0));
                        matched_existing += 1;
                    }
                }
                if matched_existing < limit {
                    for &(doc_id, mw) in postings.iter().take(limit.saturating_mul(6).min(120)) {
                        let entry = accs.entry(doc_id).or_default();
                        if entry.mood == 0.0 {
                            entry.mood = m_idf * (1.2 + mw.ln().max(0.0));
                        }
                    }
                }
            }
        } else {
            // Subtle organic mood alignment when prompt itself expresses emotion
            for (mood, q_mw) in detect_query_moods(&positional_query) {
                if let Some(postings) = self.mood_postings.get(&mood) {
                    let m_idf = self.mood_idf.get(&mood).copied().unwrap_or(0.6);
                    for &(doc_id, mw) in postings {
                        if let Some(entry) = accs.get_mut(&doc_id) {
                            entry.mood += 0.35 * q_mw * m_idf * (1.0 + mw.ln().max(0.0));
                        }
                    }
                }
            }
        }

        // 6. Bigram phrase proximity boost
        for (b_idx, (bg_hash, _)) in query_bigrams.iter().enumerate() {
            if let Some(doc_ids) = self.bigram_postings.get(bg_hash) {
                let b_bit = if b_idx < 32 { 1u32 << b_idx } else { 0 };
                for &doc_id in doc_ids {
                    if let Some(entry) = accs.get_mut(&doc_id) {
                        entry.bigram += 1.0;
                        entry.bigram_mask |= b_bit;
                    }
                }
            }
        }

        let query_norm = query_sq_norm.sqrt().max(1e-6);
        let source_filter_norm = params
            .source_filter
            .as_deref()
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty() && s != "all");

        let total_primary = primary_tokens.len().max(1) as f32;
        let total_concepts = expanded_concepts.len().max(1) as f32;
        let candidates_scored = accs.len();

        // 7. Score lightweight candidate tuples (no String allocations yet!)
        struct ScoredLite {
            doc_id: u32,
            raw_total: f32,
            bm25_w: f32,
            cosine: f32,
            cosine_w: f32,
            concept_w: f32,
            bigram_w: f32,
            fuzzy_w: f32,
            style_w: f32,
            mood_w: f32,
            completeness_w: f32,
            acc: Acc,
        }

        let explicit_style = params
            .style
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("any"))
            .is_some();
        let explicit_mood = active_mood_key.is_some();

        let mut lite_pool: Vec<ScoredLite> = Vec::with_capacity(accs.len().min(4096));
        for (doc_id, acc) in accs {
            let meta = &self.docs[doc_id as usize];
            if let Some(ref sf) = source_filter_norm {
                if !meta.source_provider.to_ascii_lowercase().contains(sf) {
                    continue;
                }
            }
            let cosine = (acc.cosine_dot / (query_norm * meta.l2_norm)).clamp(0.0, 1.0);
            let bm25_w = acc.bm25 * self.config.weight_bm25;
            let cosine_w = cosine * self.config.weight_cosine;
            let concept_w = acc.concept * self.config.weight_concept;
            let bigram_w = acc.bigram * self.config.weight_bigram;
            let fuzzy_w = acc.fuzzy * self.config.weight_fuzzy;
            let style_w = acc.style * self.config.weight_style;
            let mood_w = acc.mood * self.config.weight_mood;
            let completeness_w = meta.completeness_score * self.config.weight_completeness;
            let aspect_bonus = params
                .aspect_ratio
                .as_deref()
                .map(|ar| aspect_ratio_match_bonus(ar, meta))
                .unwrap_or(0.0);

            let base_total = bm25_w
                + cosine_w
                + concept_w
                + bigram_w
                + fuzzy_w
                + style_w
                + mood_w
                + completeness_w
                + aspect_bonus;

            // Multiplicative resonance steering + soft mismatch damping + joint Style×Mood synergy
            let mut resonance = 1.0f32;
            if explicit_style {
                resonance *= if style_w > 0.0 { 1.38 } else { 0.52 };
            }
            if explicit_mood {
                resonance *= if mood_w > 0.0 { 1.32 } else { 0.60 };
            }
            if explicit_style && explicit_mood && style_w > 0.0 && mood_w > 0.0 {
                resonance *= 1.25;
            }

            let raw_total = base_total * resonance;
            if raw_total <= 0.01 {
                continue;
            }

            lite_pool.push(ScoredLite {
                doc_id,
                raw_total,
                bm25_w,
                cosine,
                cosine_w,
                concept_w,
                bigram_w,
                fuzzy_w,
                style_w,
                mood_w,
                completeness_w,
                acc,
            });
        }

        // Sort descending by raw_total, tie-break deterministically by image_id
        lite_pool.sort_by(|a, b| {
            b.raw_total
                .partial_cmp(&a.raw_total)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| {
                    self.docs[a.doc_id as usize]
                        .image_id
                        .cmp(&self.docs[b.doc_id as usize].image_id)
                })
        });

        // Truncate BEFORE materializing String breakdowns (3x-5x less work at 500K scale!)
        let window_cap = (limit * 16).max(160);
        lite_pool.truncate(window_cap);

        let mut pool: Vec<(u32, f32, ScoreBreakdown)> = Vec::with_capacity(lite_pool.len());
        for item in lite_pool {
            let matched_primary = primary_term_indices
                .iter()
                .filter(|&&idx| idx < 64 && (item.acc.term_mask & (1u64 << idx)) != 0)
                .count() as f32;
            let term_cov = (matched_primary / total_primary).clamp(0.0, 1.0);
            let concept_cov =
                (item.acc.concept_mask.count_ones() as f32 / total_concepts).clamp(0.0, 1.0);
            let bigram_cov = if query_bigrams.is_empty() {
                0.0
            } else {
                (item.acc.bigram_mask.count_ones() as f32 / query_bigrams.len() as f32)
                    .clamp(0.0, 1.0)
            };
            let fuzzy_cov = if item.acc.fuzzy_mask == 0 {
                0.0
            } else {
                (item.acc.fuzzy_mask.count_ones() as f32 / total_primary).min(0.5)
            };
            let filter_bonus = if item.style_w > 0.0 || item.mood_w > 0.0 {
                0.06
            } else {
                0.0
            };

            let signal_strength = (item.raw_total / (item.raw_total + 4.5)).clamp(0.0, 1.0);
            let likeness_pct = ((0.42 * term_cov
                + 0.22 * signal_strength
                + 0.16 * item.cosine
                + 0.10 * concept_cov
                + 0.07 * bigram_cov
                + 0.05 * fuzzy_cov
                + filter_bonus)
                .clamp(0.05, 0.995)
                * 100.0
                * 10.0)
                .round()
                / 10.0;

            let matched_terms: Vec<String> = query_terms_vec
                .iter()
                .enumerate()
                .filter(|(idx, _)| *idx < 64 && (item.acc.term_mask & (1u64 << idx)) != 0)
                .map(|(_, (t, _))| t.clone())
                .collect();
            let matched_concepts: Vec<String> = expanded_concepts
                .iter()
                .enumerate()
                .filter(|(idx, _)| *idx < 32 && (item.acc.concept_mask & (1u32 << idx)) != 0)
                .map(|(_, c)| c.clone())
                .collect();
            let matched_bigrams: Vec<String> = query_bigrams
                .iter()
                .enumerate()
                .filter(|(idx, _)| *idx < 32 && (item.acc.bigram_mask & (1u32 << idx)) != 0)
                .map(|(_, (_, label))| label.clone())
                .collect();
            let matched_fuzzy_terms: Vec<String> = fuzzy_recoveries
                .iter()
                .enumerate()
                .filter(|(idx, _)| *idx < 16 && (item.acc.fuzzy_mask & (1u16 << idx)) != 0)
                .map(|(_, (q, m))| format!("{q}~{m}"))
                .collect();

            let breakdown = ScoreBreakdown {
                bm25_score: round3(item.bm25_w),
                cosine_score: round3(item.cosine_w),
                concept_score: round3(item.concept_w),
                bigram_score: round3(item.bigram_w),
                fuzzy_score: round3(item.fuzzy_w),
                style_score: round3(item.style_w),
                mood_score: round3(item.mood_w),
                completeness_prior: round3(item.completeness_w),
                raw_total: round3(item.raw_total),
                likeness_pct,
                query_coverage_pct: ((term_cov * 1000.0).round() / 10.0),
                dedup_cluster_size: 1,
                matched_terms,
                matched_concepts,
                matched_bigrams,
                matched_fuzzy_terms,
            };
            pool.push((item.doc_id, item.raw_total, breakdown));
        }

        // 6. Query-time exact + near-duplicate deduplication
        let mut deduped: Vec<(u32, f32, ScoreBreakdown)> = Vec::with_capacity(pool.len());
        let mut duplicates_collapsed = 0usize;

        if params.deduplicate {
            for (doc_id, score, breakdown) in pool {
                let cand = &self.docs[doc_id as usize];
                let dup_idx = deduped.iter().position(|(kept_id, _, _)| {
                    let kept = &self.docs[*kept_id as usize];
                    is_near_duplicate(cand, kept, self.config.dedup_jaccard_threshold)
                });
                if let Some(idx) = dup_idx {
                    duplicates_collapsed += 1;
                    deduped[idx].2.dedup_cluster_size += 1;
                } else {
                    deduped.push((doc_id, score, breakdown));
                }
            }
        } else {
            deduped = pool;
        }

        // 7. Maximal Marginal Relevance (MMR) reranking:
        // Rank #1 is always the highest-likeness hero match; ranks #2..#limit balance likeness + diversity.
        let lambda = params.diversity_lambda.clamp(0.15, 1.0);
        let mut selected: Vec<(u32, f32, ScoreBreakdown)> = Vec::with_capacity(limit);
        let max_raw = deduped.first().map(|x| x.1).unwrap_or(1.0).max(1e-6);

        if !deduped.is_empty() {
            selected.push(deduped.remove(0));
        }

        while selected.len() < limit && !deduped.is_empty() {
            let mut best_pos = 0usize;
            let mut best_mmr = f32::NEG_INFINITY;

            for (idx, (doc_id, raw, _)) in deduped.iter().enumerate() {
                let norm_rel = (*raw / max_raw).clamp(0.0, 1.0);
                let cand_tokens = &self.docs[*doc_id as usize].top_tokens;
                let max_sim = selected
                    .iter()
                    .map(|(sel_id, _, _)| {
                        sorted_jaccard(cand_tokens, &self.docs[*sel_id as usize].top_tokens)
                    })
                    .fold(0.0f32, f32::max);
                let mmr = lambda * norm_rel - (1.0 - lambda) * max_sim;
                if mmr > best_mmr {
                    best_mmr = mmr;
                    best_pos = idx;
                }
            }
            selected.push(deduped.remove(best_pos));
        }

        let results: Vec<WeightedInferenceCandidate> = selected
            .into_iter()
            .enumerate()
            .map(|(idx, (doc_id, raw, breakdown))| {
                let meta = &self.docs[doc_id as usize];
                WeightedInferenceCandidate {
                    rank: idx + 1,
                    shard_id: meta.shard_id,
                    image_id: meta.image_id.clone(),
                    creation_id: meta.creation_id.clone(),
                    original_url: meta.original_url.clone(),
                    object_path: meta.object_path.clone(),
                    source_provider: meta.source_provider.clone(),
                    canonical_description: meta.canonical_description.clone(),
                    original_prompt: meta.original_prompt.clone(),
                    tags_preview: meta.tags_preview.clone(),
                    source_count: meta.source_count as usize,
                    score: round3(raw),
                    likeness_pct: breakdown.likeness_pct,
                    breakdown,
                }
            })
            .collect();

        Ok(WeightedInferenceOutput {
            normalized_tokens: primary_tokens,
            expanded_concepts,
            bigrams: query_bigrams.into_iter().map(|(_, s)| s).collect(),
            fuzzy_recoveries,
            candidates_scored,
            duplicates_collapsed,
            total_indexed_docs: self.docs.len(),
            total_shards_loaded: self.total_shards_loaded,
            results,
        })
    }

    /// Returns orthogonal artistic Style & Medium presets derived from the available shards.
    pub fn available_styles(&self) -> Vec<StyleCollectionItem> {
        let mut used_urls: HashSet<String> = HashSet::new();
        let mut styles = Vec::new();

        for spec in STYLE_CATALOG {
            let Some(postings) = self.style_postings.get(spec.key) else {
                continue;
            };
            if postings.is_empty() {
                continue;
            }
            // Postings are pre-sorted descending by style purity; inspect top 200 pure exemplars.
            let mut best_unique: Option<(f32, &CompactAssetMeta)> = None;
            let mut best_any: Option<(f32, &CompactAssetMeta)> = None;
            for &(doc_id, sw) in postings.iter().take(200) {
                let Some(meta) = self.docs.get(doc_id as usize) else {
                    continue;
                };
                if meta.original_url.is_empty() {
                    continue;
                }
                let rank_score = sw * 2.0 + meta.completeness_score * 2.5;
                if best_any.map(|(s, _)| rank_score > s).unwrap_or(true) {
                    best_any = Some((rank_score, meta));
                }
                if !used_urls.contains(&meta.original_url)
                    && best_unique.map(|(s, _)| rank_score > s).unwrap_or(true)
                {
                    best_unique = Some((rank_score, meta));
                }
            }
            if let Some((_, meta)) = best_unique.or(best_any) {
                used_urls.insert(meta.original_url.clone());
                styles.push(StyleCollectionItem {
                    id: spec.id.to_string(),
                    label: spec.label.to_string(),
                    prompt_boost: spec.prompt_boost.to_string(),
                    preview_url: meta.original_url.clone(),
                    count: postings.len(),
                });
            }
        }

        styles.sort_by(|a, b| b.count.cmp(&a.count));
        styles
    }

    /// Returns emotional/atmospheric Mood & Vibe presets derived from the available shards.
    pub fn available_moods(&self) -> Vec<MoodCollectionItem> {
        let mut used_urls: HashSet<String> = HashSet::new();
        let mut moods = Vec::new();

        for spec in MOOD_CATALOG {
            let Some(postings) = self.mood_postings.get(spec.key) else {
                continue;
            };
            if postings.is_empty() {
                continue;
            }
            // Postings are pre-sorted descending by mood purity; inspect top 200 pure exemplars.
            let mut best_unique: Option<(f32, &CompactAssetMeta)> = None;
            let mut best_any: Option<(f32, &CompactAssetMeta)> = None;
            for &(doc_id, mw) in postings.iter().take(200) {
                let Some(meta) = self.docs.get(doc_id as usize) else {
                    continue;
                };
                if meta.original_url.is_empty() {
                    continue;
                }
                let rank_score = mw * 2.0 + meta.completeness_score * 2.5;
                if best_any.map(|(s, _)| rank_score > s).unwrap_or(true) {
                    best_any = Some((rank_score, meta));
                }
                if !used_urls.contains(&meta.original_url)
                    && best_unique.map(|(s, _)| rank_score > s).unwrap_or(true)
                {
                    best_unique = Some((rank_score, meta));
                }
            }
            if let Some((_, meta)) = best_unique.or(best_any) {
                used_urls.insert(meta.original_url.clone());
                moods.push(MoodCollectionItem {
                    id: spec.id.to_string(),
                    label: spec.label.to_string(),
                    tagline: spec.tagline.to_string(),
                    accent_hex: spec.accent_hex.to_string(),
                    preview_url: meta.original_url.clone(),
                    count: postings.len(),
                });
            }
        }

        moods.sort_by(|a, b| b.count.cmp(&a.count));
        moods
    }

    fn find_fuzzy_vocab_match(&self, query_term: &str) -> Option<(u32, String, usize)> {
        let max_dist = if query_term.len() >= 7 { 2 } else { 1 };
        let q_first = query_term.as_bytes().first().copied()?;
        let q_len = query_term.len();
        let bucket = self.prefix_buckets.get(&q_first)?;

        let mut best: Option<(u32, usize, usize)> = None; // (tid, dist, df)
        for &tid in bucket {
            let candidate = &self.terms[tid as usize];
            if candidate.len().abs_diff(q_len) > max_dist {
                continue;
            }
            let dist = levenshtein(query_term, candidate);
            if dist > 0 && dist <= max_dist {
                let df = self.postings[tid as usize].len();
                let better = match best {
                    None => true,
                    Some((_, b_dist, b_df)) => dist < b_dist || (dist == b_dist && df > b_df),
                };
                if better {
                    best = Some((tid, dist, df));
                }
            }
        }
        best.map(|(tid, dist, _)| (tid, self.terms[tid as usize].clone(), dist))
    }
}

/// Extended visual concept ontology combining the core GALX concepts with broader art/scene vocabulary.
pub fn expand_visual_concepts(tokens: &[String]) -> Vec<String> {
    let mut concepts: BTreeSet<String> = canonicalize_concepts(tokens).into_iter().collect();

    for tok in tokens {
        let extra = match tok.as_str() {
            "neon" | "glow" | "glowing" | "luminous" | "hologram" | "holographic" | "laser" => {
                Some("concept:neon_glow")
            }
            "rain" | "rainy" | "wet" | "storm" | "puddle" | "drizzle" => Some("concept:rain"),
            "night" | "midnight" | "nocturnal" | "moonlight" | "starry" => Some("concept:night"),
            "sunset" | "sunrise" | "golden" | "dusk" | "dawn" | "twilight" => {
                Some("concept:golden_hour")
            }
            "city" | "cityscape" | "urban" | "street" | "alley" | "skyscraper" | "metropolis" => {
                Some("concept:urban_city")
            }
            "forest" | "wood" | "woods" | "tree" | "jungle" | "foliage" => Some("concept:forest"),
            "mountain" | "peak" | "alpine" | "cliff" | "valley" | "landscape" => {
                Some("concept:landscape")
            }
            "ocean" | "sea" | "beach" | "wave" | "underwater" | "water" => Some("concept:ocean"),
            "space" | "galaxy" | "nebula" | "cosmos" | "cosmic" | "planet" | "astronaut" => {
                Some("concept:space_cosmos")
            }
            "fantasy" | "magic" | "magical" | "mystic" | "arcane" | "enchant" | "wizard" => {
                Some("concept:fantasy_magic")
            }
            "dragon" | "monster" | "creature" | "beast" | "demon" | "angel" => {
                Some("concept:mythic_creature")
            }
            "samurai" | "katana" | "warrior" | "knight" | "sword" | "blade" => {
                Some("concept:warrior_blade")
            }
            "photo" | "photoreal" | "photorealistic" | "realistic" | "hyperreal" | "photograph"
            | "camera" | "lens" | "8k" => Some("concept:photorealistic"),
            "watercolor" | "oil" | "painting" | "brushstroke" | "canvas" | "pastel" | "sketch"
            | "charcoal" | "ink" => Some("concept:traditional_media"),
            "3d" | "render" | "octane" | "unreal" | "blender" | "cgi" | "isometric" => {
                Some("concept:3d_render")
            }
            "pixel" | "retro" | "8bit" | "16bit" | "vaporwave" | "synthwave" => {
                Some("concept:retro_pixel")
            }
            "logo" | "typography" | "text" | "poster" | "badge" | "emblem" | "blackboard"
            | "chalkboard" | "sticker" => Some("concept:graphic_typography"),
            "food" | "pizza" | "coffee" | "cake" | "ramen" | "burger" | "sushi" | "kitchen" => {
                Some("concept:culinary")
            }
            "cat" | "dog" | "wolf" | "fox" | "bird" | "owl" | "animal" | "pet" => {
                Some("concept:animal")
            }
            "blue" | "azure" | "cobalt" | "cyan" | "teal" | "sapphire" => Some("concept:blue"),
            "purple" | "violet" | "lavender" | "magenta" | "amethyst" => Some("concept:purple"),
            "green" | "emerald" | "jade" | "mint" | "lime" => Some("concept:green"),
            "gold" | "yellow" | "amber" | "orange" | "flame" | "fire" => Some("concept:warm_gold"),
            "pink" | "rose" | "blush" | "coral" | "fuchsia" => Some("concept:pink"),
            "cute" | "kawaii" | "chibi" | "whimsical" | "adorable" => Some("concept:whimsical"),
            "horror" | "gothic" | "creepy" | "eerie" | "haunted" | "skull" => {
                Some("concept:dark_gothic")
            }
            "car" | "vehicle" | "motorcycle" | "spaceship" | "mecha" | "mech" => {
                Some("concept:vehicle_mech")
            }
            _ => None,
        };
        if let Some(c) = extra {
            concepts.insert(c.to_string());
        }
    }

    concepts.into_iter().collect()
}

fn hash_bigram(a: &str, b: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for byte in a.as_bytes() {
        h ^= *byte as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h ^= 0xff;
    h = h.wrapping_mul(0x100000001b3);
    for byte in b.as_bytes() {
        h ^= *byte as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn strip_prompt_boilerplate(raw: &str) -> String {
    let trimmed = raw.trim();
    let without_imagine = trimmed
        .strip_prefix("/imagine prompt:")
        .or_else(|| trimmed.strip_prefix("/imagine"))
        .unwrap_or(trimmed);
    without_imagine.trim().to_string()
}

fn is_placeholder_description(desc: &str) -> bool {
    let lower = desc.trim().to_ascii_lowercase();
    lower.starts_with("mage.space creation by ") || lower.starts_with("civitai image ")
}

fn is_blocked_media_url(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    lower.contains("discordapp.com")
        || lower.contains("discordapp.net")
        || lower.contains("discord.com")
}

pub fn detect_source_provider(url: &str, creation_id: &str) -> String {
    let lower = url.to_ascii_lowercase();
    if lower.contains("mage.space") {
        "Mage.space".to_string()
    } else if lower.contains("ideogram.ai") {
        "Ideogram".to_string()
    } else if lower.contains("pixai.art") || lower.contains("pixai") {
        "PixAI".to_string()
    } else if lower.contains("civitai") {
        "CivitAI".to_string()
    } else if !creation_id.is_empty() {
        "GALX Shard".to_string()
    } else {
        "Unknown".to_string()
    }
}

fn normalize_url_key(url: &str) -> String {
    let trimmed = url.trim().to_ascii_lowercase();
    trimmed.split('?').next().unwrap_or(&trimmed).to_string()
}

fn is_near_duplicate(a: &CompactAssetMeta, b: &CompactAssetMeta, jaccard_threshold: f32) -> bool {
    if a.image_id == b.image_id {
        return true;
    }
    if let (Some(ha), Some(hb)) = (&a.content_hash, &b.content_hash) {
        if !ha.is_empty() && ha == hb {
            return true;
        }
    }
    if let (Some(pa), Some(pb)) = (&a.perceptual_hash, &b.perceptual_hash) {
        if !pa.is_empty() && pa == pb {
            return true;
        }
    }
    if normalize_url_key(&a.original_url) == normalize_url_key(&b.original_url) {
        return true;
    }
    if a.top_tokens.len() >= 4 && b.top_tokens.len() >= 4 {
        let sim = sorted_jaccard(&a.top_tokens, &b.top_tokens);
        if sim >= jaccard_threshold {
            return true;
        }
    }
    false
}

fn sorted_jaccard(a: &[u32], b: &[u32]) -> f32 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let mut i = 0usize;
    let mut j = 0usize;
    let mut inter = 0usize;
    while i < a.len() && j < b.len() {
        if a[i] == b[j] {
            inter += 1;
            i += 1;
            j += 1;
        } else if a[i] < b[j] {
            i += 1;
        } else {
            j += 1;
        }
    }
    let union = a.len() + b.len() - inter;
    if union == 0 {
        0.0
    } else {
        inter as f32 / union as f32
    }
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

fn round3(v: f32) -> f32 {
    (v * 1000.0).round() / 1000.0
}

fn aspect_ratio_match_bonus(aspect_ratio: &str, meta: &CompactAssetMeta) -> f32 {
    let target = match aspect_ratio.trim().to_ascii_lowercase().as_str() {
        "1:1" | "square" => 1.0f32,
        "16:9" | "landscape" => 16.0 / 9.0,
        "9:16" | "portrait" => 9.0 / 16.0,
        "4:3" => 4.0 / 3.0,
        "3:4" => 3.0 / 4.0,
        _ => return 0.0,
    };

    if let (Some(w), Some(h)) = (meta.width, meta.height) {
        if w > 0 && h > 0 {
            let actual = w as f32 / h as f32;
            let diff = (actual - target).abs();
            if diff < 0.15 {
                return 2.4;
            }
            if diff < 0.35 {
                return 1.1;
            }
            return -0.6;
        }
    }

    // Fallback to textual orientation cues when file dimensions are absent
    let text = meta
        .original_prompt
        .as_deref()
        .unwrap_or(&meta.canonical_description)
        .to_ascii_lowercase();
    if target > 1.2 {
        if text.contains("16:9")
            || text.contains("wide shot")
            || text.contains("landscape")
            || text.contains("panoramic")
            || text.contains("cinematic wide")
        {
            return 1.6;
        }
    } else if target < 0.85 {
        if text.contains("9:16")
            || text.contains("portrait")
            || text.contains("vertical")
            || text.contains("full-body")
            || text.contains("full body")
        {
            return 1.6;
        }
    } else if text.contains("1:1") || text.contains("square") || text.contains("icon") {
        return 1.2;
    }
    0.0
}
