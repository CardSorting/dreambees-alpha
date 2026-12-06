// [LAYER: DOMAIN]
//! Pure domain types for the GALX Pseudo-Inference Lookup Kernel.

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

pub const LOOKUP_SCHEMA_VERSION: u32 = 1;

pub const SEED_IMAGE_ID: &str = "95ce15e9d598d3a180c23d31a9bcbf99";
pub const SEED_CREATION_ID: &str = "Xp8hv8eRdGcjrs1hR7L5GKqULyj1";
pub const SEED_ASSET_URL: &str =
    "https://cdn3.mage.space/creations/Xp8hv8eRdGcjrs1hR7L5GKqULyj1/image/95ce15e9d598d3a180c23d31a9bcbf99.jpg";

/// Parsed identity and object-storage trace for a Mage.space media URL.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MageAssetTrace {
    pub original_url: String,
    pub cdn_host: String,
    pub creation_id: String,
    pub image_id: String,
    pub file_format: String,
    pub object_path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExtractionStatus {
    Pending,
    Recovered,
    Annotated,
    Indexed,
    Failed { reason: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceReference {
    pub source_project: String,
    pub record_id: String,
    pub original_url: String,
    pub discovered_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileMetadata {
    pub file_format: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub file_size_bytes: Option<u64>,
    pub content_hash: Option<String>,
    pub perceptual_hash: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VisualAttributes {
    pub subject: Option<String>,
    pub subject_count: Option<u32>,
    #[serde(default)]
    pub appearance: Vec<String>,
    #[serde(default)]
    pub clothing_objects: Vec<String>,
    pub environment: Option<String>,
    pub composition: Option<String>,
    pub camera_viewpoint: Option<String>,
    #[serde(default)]
    pub color_palette: Vec<String>,
    pub lighting: Option<String>,
    pub artistic_style: Option<String>,
    pub mood: Option<String>,
    #[serde(default)]
    pub distinctive_details: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnnotationProvenance {
    pub schema_version: u32,
    pub extraction_source: String,
    pub annotation_method: String,
    pub extracted_at: DateTime<Utc>,
    pub annotated_at: Option<DateTime<Utc>>,
    pub indexed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DerivedRetrievalIndex {
    #[serde(default)]
    pub canonical_tokens: Vec<String>,
    #[serde(default)]
    pub concept_weights: BTreeMap<String, f64>,
    #[serde(default)]
    pub alias_tokens: Vec<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaAssetRecord {
    pub image_id: String,
    pub creation_id: String,
    pub original_url: String,
    pub object_path: String,
    #[serde(default)]
    pub source_references: Vec<SourceReference>,
    pub file_metadata: FileMetadata,
    /// Original generation prompt if recovered; kept strictly separate from reconstructed descriptions.
    pub original_prompt: Option<String>,
    pub canonical_description: String,
    #[serde(default)]
    pub visual_attributes: VisualAttributes,
    #[serde(default)]
    pub prompt_aliases: Vec<String>,
    #[serde(default)]
    pub retrieval_tags: Vec<String>,
    #[serde(default)]
    pub derived_index: DerivedRetrievalIndex,
    pub provenance: AnnotationProvenance,
    pub status: ExtractionStatus,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpsertMediaAssetRequest {
    pub original_url: String,
    pub source_project: Option<String>,
    pub source_record_id: Option<String>,
    pub file_metadata: Option<FileMetadata>,
    pub original_prompt: Option<String>,
    pub canonical_description: String,
    #[serde(default)]
    pub visual_attributes: VisualAttributes,
    #[serde(default)]
    pub prompt_aliases: Vec<String>,
    #[serde(default)]
    pub retrieval_tags: Vec<String>,
    pub extraction_source: Option<String>,
    pub annotation_method: Option<String>,
    pub failure_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LookupMatch {
    pub image_id: String,
    pub creation_id: String,
    pub original_url: String,
    pub object_path: String,
    pub score: f64,
    pub canonical_description: String,
    pub matched_terms: Vec<String>,
    pub matched_concepts: Vec<String>,
    pub matched_aliases: Vec<String>,
    pub source_count: usize,
    pub status: ExtractionStatus,
}

#[derive(Debug, Clone, Serialize)]
pub struct LookupResponse {
    pub query: String,
    pub normalized_tokens: Vec<String>,
    pub expanded_concepts: Vec<String>,
    pub total_indexed: usize,
    pub matches: Vec<LookupMatch>,
}

#[derive(Debug, Clone, Serialize)]
pub struct BatchIngestItemResult {
    pub original_url: String,
    pub image_id: Option<String>,
    pub outcome: String,
    pub deduplicated: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct BatchIngestReport {
    pub total_submitted: usize,
    pub ingested_count: usize,
    pub deduplicated_count: usize,
    pub failed_count: usize,
    pub results: Vec<BatchIngestItemResult>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct CorpusStats {
    pub total_assets: usize,
    pub indexed_count: usize,
    pub failed_count: usize,
    pub pending_count: usize,
    pub recovered_count: usize,
    pub annotated_count: usize,
    pub total_source_references: usize,
    pub assets_with_original_prompt: usize,
    pub assets_with_content_hash: usize,
    pub unique_creation_ids: usize,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct EvalCase {
    pub query: String,
    pub expected_image_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct EvalCaseResult {
    pub query: String,
    pub expected_image_ids: Vec<String>,
    pub retrieved_image_ids: Vec<String>,
    pub top_score: Option<f64>,
    pub precision_at_k: f64,
    pub recall_at_k: f64,
    pub hit_at_1: bool,
    pub latency_us: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct RetrievalEvalReport {
    pub k: usize,
    pub total_cases: usize,
    pub mean_precision_at_k: f64,
    pub mean_recall_at_k: f64,
    pub hit_at_1_rate: f64,
    pub mean_latency_us: u64,
    pub cases: Vec<EvalCaseResult>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShardDescriptor {
    pub shard_id: usize,
    pub r2_key: String,
    pub record_count: usize,
    pub byte_size: usize,
    #[serde(default)]
    pub raw_byte_size: usize,
    #[serde(default)]
    pub compressed: bool,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShardedBackupManifest {
    pub schema_version: u32,
    pub shard_count: usize,
    pub total_records: usize,
    pub total_bytes: usize,
    #[serde(default)]
    pub total_raw_bytes: usize,
    pub created_at: DateTime<Utc>,
    pub shards: Vec<ShardDescriptor>,
}
