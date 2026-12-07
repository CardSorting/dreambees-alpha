// [LAYER: DOMAIN]
//! Prompt normalization, synonym/concept canonicalization, similarity scoring,
//! and canonical seed asset factory for the GALX lookup kernel.

use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, Utc};

use crate::domain::lookup::mage_trace::parse_mage_url;
use crate::domain::lookup::types::{
    AnnotationProvenance, DerivedRetrievalIndex, ExtractionStatus, FileMetadata, LookupMatch,
    MediaAssetRecord, SourceReference, VisualAttributes, LOOKUP_SCHEMA_VERSION, SEED_ASSET_URL,
};

const STOPWORDS: &[&str] = &[
    "a", "an", "and", "are", "as", "at", "by", "for", "from", "in", "into", "is", "it", "of", "on",
    "or", "style", "the", "to", "with",
];

fn stem_token(token: &str) -> String {
    if token.len() <= 3 {
        return token.to_string();
    }
    if let Some(stem) = token.strip_suffix("ies") {
        if stem.len() >= 2 {
            return format!("{stem}y");
        }
    }
    if let Some(stem) = token.strip_suffix("ing") {
        if stem.len() >= 3 {
            return stem.to_string();
        }
    }
    if let Some(stem) = token.strip_suffix("ed") {
        if stem.len() >= 3 {
            return stem.to_string();
        }
    }
    if let Some(stem) = token.strip_suffix("es") {
        if stem.len() >= 3 && !token.ends_with("sses") {
            return stem.to_string();
        }
    }
    if let Some(stem) = token.strip_suffix('s') {
        if stem.len() >= 3 && !token.ends_with("ss") {
            return stem.to_string();
        }
    }
    token.to_string()
}

/// Normalizes a natural-language prompt into deduplicated, stemmed tokens.
pub fn normalize_prompt(input: &str) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let mut tokens = Vec::new();

    for raw in input.split(|c: char| !c.is_ascii_alphanumeric()) {
        let lower = raw.trim().to_ascii_lowercase();
        if lower.is_empty() || STOPWORDS.contains(&lower.as_str()) {
            continue;
        }
        let stemmed = stem_token(&lower);
        if stemmed.is_empty() || STOPWORDS.contains(&stemmed.as_str()) {
            continue;
        }
        if seen.insert(stemmed.clone()) {
            tokens.push(stemmed);
        }
    }

    tokens
}

/// Tokenizes a prompt into stemmed tokens **preserving exact positional order and repeats**
/// so bigram adjacency ("oil lamp in an oil painting") and multi-clause negation guards
/// ("no text, no anime") are never lost to deduplication.
pub fn tokenize_positional(input: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    for raw in input.split(|c: char| !c.is_ascii_alphanumeric()) {
        let lower = raw.trim().to_ascii_lowercase();
        if lower.is_empty() || STOPWORDS.contains(&lower.as_str()) {
            continue;
        }
        let stemmed = stem_token(&lower);
        if stemmed.is_empty() || STOPWORDS.contains(&stemmed.as_str()) {
            continue;
        }
        tokens.push(stemmed);
    }
    tokens
}

/// Maps visual terms and synonyms to canonical GALX retrieval concepts.
pub fn canonicalize_concepts(tokens: &[String]) -> Vec<String> {
    let mut concepts = BTreeSet::new();

    for token in tokens {
        let mapped = match token.as_str() {
            "silver" | "white" | "platinum" | "snow" => Some("concept:silver_white"),
            "hair" | "haired" => Some("concept:hair"),
            "android" | "cyborg" | "cybernetic" | "robot" | "bionic" | "synthetic" => {
                Some("concept:cybernetic")
            }
            "woman" | "girl" | "female" | "lady" => Some("concept:female_subject"),
            "man" | "boy" | "male" | "guy" => Some("concept:male_subject"),
            "glass" | "glasses" | "glasse" | "eyewear" | "spectacle" | "spectacles" | "goggle"
            | "goggles" | "visor" => Some("concept:eyewear"),
            "tint" | "tinted" | "color" | "colored" | "translucent" => Some("concept:tinted"),
            "armor" | "armour" | "exosuit" | "suit" | "plating" | "bodysuit" => {
                Some("concept:armor")
            }
            "scifi" | "sci" | "fi" | "futuristic" | "cyberpunk" | "dystopian" => {
                Some("concept:scifi")
            }
            "anime" | "manga" | "illustrat" | "illustration" | "digital" | "artwork" | "art" => {
                Some("concept:anime_illustration")
            }
            "portrait" | "bust" | "upper" | "closeup" | "headshot" => Some("concept:portrait"),
            "implant" | "mechanical" | "prosthetic" | "augmentation" => {
                Some("concept:mechanical_implants")
            }
            "dramatic" | "cinematic" | "moody" | "chiaroscuro" => Some("concept:dramatic_lighting"),
            "glossy" | "shiny" | "reflective" | "lacquer" | "sleek" => Some("concept:glossy"),
            "eye" | "eyes" => Some("concept:eyes"),
            "red" | "crimson" | "scarlet" => Some("concept:red"),
            "black" | "obsidian" | "dark" => Some("concept:dark"),
            _ => None,
        };
        if let Some(concept) = mapped {
            concepts.insert(concept.to_string());
        }
    }

    concepts.into_iter().collect()
}

fn add_weighted_text(weights: &mut BTreeMap<String, f64>, text: &str, field_weight: f64) {
    let tokens = normalize_prompt(text);
    for token in &tokens {
        let entry = weights.entry(token.clone()).or_insert(0.0);
        *entry += field_weight;
    }
    for concept in canonicalize_concepts(&tokens) {
        let entry = weights.entry(concept).or_insert(0.0);
        *entry += field_weight * 1.25;
    }
}

/// Builds or regenerates the derived similarity index from a `MediaAssetRecord`
/// without mutating its original source metadata or provenance.
pub fn build_derived_index(record: &MediaAssetRecord) -> DerivedRetrievalIndex {
    let mut weights: BTreeMap<String, f64> = BTreeMap::new();

    add_weighted_text(&mut weights, &record.canonical_description, 1.5);

    for alias in &record.prompt_aliases {
        add_weighted_text(&mut weights, alias, 1.4);
    }
    for tag in &record.retrieval_tags {
        add_weighted_text(&mut weights, tag, 1.2);
    }
    if let Some(ref orig) = record.original_prompt {
        add_weighted_text(&mut weights, orig, 1.0);
    }

    let attrs = &record.visual_attributes;
    if let Some(ref s) = attrs.subject {
        add_weighted_text(&mut weights, s, 1.3);
    }
    for item in &attrs.appearance {
        add_weighted_text(&mut weights, item, 1.3);
    }
    for item in &attrs.clothing_objects {
        add_weighted_text(&mut weights, item, 1.3);
    }
    if let Some(ref s) = attrs.environment {
        add_weighted_text(&mut weights, s, 1.2);
    }
    if let Some(ref s) = attrs.composition {
        add_weighted_text(&mut weights, s, 1.1);
    }
    if let Some(ref s) = attrs.camera_viewpoint {
        add_weighted_text(&mut weights, s, 1.1);
    }
    for item in &attrs.color_palette {
        add_weighted_text(&mut weights, item, 1.2);
    }
    if let Some(ref s) = attrs.lighting {
        add_weighted_text(&mut weights, s, 1.1);
    }
    if let Some(ref s) = attrs.artistic_style {
        add_weighted_text(&mut weights, s, 1.3);
    }
    if let Some(ref s) = attrs.mood {
        add_weighted_text(&mut weights, s, 1.1);
    }
    for item in &attrs.distinctive_details {
        add_weighted_text(&mut weights, item, 1.3);
    }

    let canonical_tokens = normalize_prompt(&record.canonical_description);
    let alias_tokens = record
        .prompt_aliases
        .iter()
        .map(|a| normalize_prompt(a))
        .collect();

    DerivedRetrievalIndex {
        canonical_tokens,
        concept_weights: weights,
        alias_tokens,
    }
}

/// Scores a natural-language user prompt against an indexed `MediaAssetRecord`.
pub fn score_query_against_asset(query: &str, asset: &MediaAssetRecord) -> Option<LookupMatch> {
    if matches!(asset.status, ExtractionStatus::Failed { .. }) {
        return None;
    }

    let query_tokens = normalize_prompt(query);
    if query_tokens.is_empty() {
        return None;
    }
    let query_concepts = canonicalize_concepts(&query_tokens);

    let mut query_weights: BTreeMap<String, f64> = BTreeMap::new();
    for token in &query_tokens {
        *query_weights.entry(token.clone()).or_insert(0.0) += 1.0;
    }
    for concept in &query_concepts {
        *query_weights.entry(concept.clone()).or_insert(0.0) += 1.25;
    }

    let doc_weights = &asset.derived_index.concept_weights;
    let mut dot = 0.0;
    let mut query_norm_sq = 0.0;
    let mut doc_norm_sq = 0.0;
    let mut matched_terms = Vec::new();
    let mut matched_concepts = Vec::new();

    for (k, q_w) in &query_weights {
        query_norm_sq += q_w * q_w;
        if let Some(d_w) = doc_weights.get(k) {
            dot += q_w * d_w;
            if k.starts_with("concept:") {
                matched_concepts.push(k.clone());
            } else {
                matched_terms.push(k.clone());
            }
        }
    }

    for d_w in doc_weights.values() {
        doc_norm_sq += d_w * d_w;
    }

    if dot <= 0.0 || query_norm_sq <= 0.0 || doc_norm_sq <= 0.0 {
        return None;
    }

    let cosine = dot / (query_norm_sq.sqrt() * doc_norm_sq.sqrt());

    let mut matched_aliases = Vec::new();
    let query_set: BTreeSet<&str> = query_tokens.iter().map(String::as_str).collect();
    let query_concept_set: BTreeSet<&str> = query_concepts.iter().map(String::as_str).collect();
    let mut best_alias_ratio = 0.0_f64;

    for (idx, alias_toks) in asset.derived_index.alias_tokens.iter().enumerate() {
        if alias_toks.is_empty() {
            continue;
        }
        let alias_concepts = canonicalize_concepts(alias_toks);
        let token_hits = alias_toks
            .iter()
            .filter(|t| query_set.contains(t.as_str()))
            .count();
        let concept_hits = alias_concepts
            .iter()
            .filter(|c| query_concept_set.contains(c.as_str()))
            .count();
        let denom = (alias_toks.len() + alias_concepts.len()).max(1) as f64;
        let ratio = (token_hits + concept_hits) as f64 / denom;
        if ratio >= 0.35 {
            if let Some(alias_text) = asset.prompt_aliases.get(idx) {
                matched_aliases.push(alias_text.clone());
            }
            if ratio > best_alias_ratio {
                best_alias_ratio = ratio;
            }
        }
    }

    let coverage = (matched_terms.len() + matched_concepts.len()) as f64
        / (query_tokens.len() + query_concepts.len()).max(1) as f64;
    let score = (cosine * 0.65) + (coverage * 0.25) + (best_alias_ratio * 0.10);

    Some(LookupMatch {
        image_id: asset.image_id.clone(),
        creation_id: asset.creation_id.clone(),
        original_url: asset.original_url.clone(),
        object_path: asset.object_path.clone(),
        score: (score * 10_000.0).round() / 10_000.0,
        canonical_description: asset.canonical_description.clone(),
        matched_terms,
        matched_concepts,
        matched_aliases,
        source_count: asset.source_references.len().max(1),
        status: asset.status.clone(),
    })
}

/// Returns the canonical seed asset record defined in `lookup.md`.
pub fn seed_media_asset_record(now: DateTime<Utc>) -> MediaAssetRecord {
    let trace = parse_mage_url(SEED_ASSET_URL).expect("valid seed asset URL");
    let mut record = MediaAssetRecord {
        image_id: trace.image_id.clone(),
        creation_id: trace.creation_id.clone(),
        original_url: trace.original_url.clone(),
        object_path: trace.object_path.clone(),
        source_references: vec![SourceReference {
            source_project: "dreambees-seed".to_string(),
            record_id: "lookup-md-seed-001".to_string(),
            original_url: trace.original_url,
            discovered_at: now,
        }],
        file_metadata: FileMetadata {
            file_format: trace.file_format,
            width: None,
            height: None,
            file_size_bytes: None,
            content_hash: None,
            perceptual_hash: None,
        },
        original_prompt: None,
        canonical_description: "Anime-style cybernetic woman with silver-white hair, red eyes, red tinted round glasses, mechanical facial implants and glossy black futuristic armor with red accents. Three-quarter upper-body portrait, dramatic lighting, highly detailed sci-fi digital illustration.".to_string(),
        visual_attributes: VisualAttributes {
            subject: Some("cybernetic woman".to_string()),
            subject_count: Some(1),
            appearance: vec![
                "silver-white hair".to_string(),
                "red eyes".to_string(),
                "mechanical facial implants".to_string(),
            ],
            clothing_objects: vec![
                "red tinted round glasses".to_string(),
                "glossy black futuristic armor with red accents".to_string(),
            ],
            environment: Some("dark futuristic sci-fi backdrop".to_string()),
            composition: Some("three-quarter upper-body portrait".to_string()),
            camera_viewpoint: Some("eye-level three-quarter angle".to_string()),
            color_palette: vec![
                "silver-white".to_string(),
                "crimson red".to_string(),
                "glossy black".to_string(),
            ],
            lighting: Some("dramatic lighting".to_string()),
            artistic_style: Some("highly detailed anime sci-fi digital illustration".to_string()),
            mood: Some("intense futuristic".to_string()),
            distinctive_details: vec![
                "red tinted eyewear".to_string(),
                "cybernetic facial plating".to_string(),
            ],
        },
        prompt_aliases: vec![
            "Silver-haired cybernetic girl with red glasses.".to_string(),
            "Anime android woman in black armor.".to_string(),
            "Cyberpunk female cyborg portrait.".to_string(),
            "White-haired futuristic robot girl.".to_string(),
            "Red-eyed anime character with mechanical facial implants.".to_string(),
        ],
        retrieval_tags: vec![
            "cybernetic".to_string(),
            "android".to_string(),
            "silver-haired".to_string(),
            "red-glasses".to_string(),
            "anime".to_string(),
            "sci-fi".to_string(),
        ],
        derived_index: DerivedRetrievalIndex::default(),
        provenance: AnnotationProvenance {
            schema_version: LOOKUP_SCHEMA_VERSION,
            extraction_source: "lookup.md".to_string(),
            annotation_method: "canonical_seed_v1".to_string(),
            extracted_at: now,
            annotated_at: Some(now),
            indexed_at: Some(now),
        },
        status: ExtractionStatus::Indexed,
        updated_at: now,
    };
    record.derived_index = build_derived_index(&record);
    record
}
