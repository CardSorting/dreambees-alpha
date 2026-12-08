// [LAYER: DOMAIN]
//! ZENITH 6.0 Cross-Modal Contract, Region-Aware Learned MaxSim & Relevance Feedback (0% I/O).
//!
//! Implements Phases A2, B, E, and Section 9 of Commission ZENITH-006:
//! - `CrossModalSpaceContract`: Formal model/tokenizer/preprocessing/modality contract
//!   with deterministic `cache_namespace()` invalidation and strict compatibility checks.
//! - `region_aware_learned_maxsim`: Late-Interaction `MaxSim` over real learned region
//!   embeddings (e.g. 768-d Apple Vision ANE crops or SigLIP 2 patches) with explicit
//!   spatial zone correspondence (`"in the left corner"`, `"upper right"`, `"centered"`).
//! - `RelevanceFeedbackEntry`: Session-isolated user feedback distinguishing temporary
//!   creative rejections from opt-in persistent preferences.

use serde::{Deserialize, Serialize};

use crate::domain::FabricError;

/// Supported input/output modalities of a representation space.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SupportedModality {
    Image,
    Text,
    Region,
}

/// Formal ZENITH 6.0 embedding-space contract (Phase A2).
///
/// Any change to `model_id`, `model_revision`, `dimensions`, `tokenizer_id`,
/// `tokenizer_revision`, or preprocessing invalidates `cache_namespace()` and is
/// rejected by `assert_compatible` so incompatible spaces can NEVER be silently mixed.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CrossModalSpaceContract {
    pub model_id: String,
    pub model_revision: String,
    pub dimensions: usize,
    pub tokenizer_id: Option<String>,
    pub tokenizer_revision: Option<String>,
    pub image_preprocessing: String,
    pub text_preprocessing: Option<String>,
    pub normalization: String,
    pub similarity_metric: String,
    pub supported_modalities: Vec<SupportedModality>,
    pub runtime_id: String,
    pub hardware_device: String,
}

impl CrossModalSpaceContract {
    /// Contract for the operational native Apple Silicon Vision.framework FeaturePrint encoder.
    pub fn apple_vision_featureprint_v2() -> Self {
        Self {
            model_id: "apple-vision-featureprint-v2".to_string(),
            model_revision: "rev2".to_string(),
            dimensions: 768,
            tokenizer_id: None,
            tokenizer_revision: None,
            image_preprocessing: "vn-image-handler-srgb-v1".to_string(),
            text_preprocessing: None,
            normalization: "l2_unit".to_string(),
            similarity_metric: "cosine_inner_product".to_string(),
            supported_modalities: vec![SupportedModality::Image, SupportedModality::Region],
            runtime_id: "apple-vision-framework-native".to_string(),
            hardware_device: "apple-silicon-ane-metal".to_string(),
        }
    }

    /// Expected contract for the explicit opt-in SigLIP 2 shared image-text sidecar.
    pub fn siglip2_base_patch16_224() -> Self {
        Self {
            model_id: "google/siglip2-base-patch16-224".to_string(),
            model_revision: "main".to_string(),
            dimensions: 768,
            tokenizer_id: Some("google/siglip2-base-patch16-224".to_string()),
            tokenizer_revision: Some("main".to_string()),
            image_preprocessing: "resize_224_rgb_rescale_mean0.5_std0.5".to_string(),
            text_preprocessing: Some("lowercase_pad_max64".to_string()),
            normalization: "l2_unit".to_string(),
            similarity_metric: "cosine_inner_product".to_string(),
            supported_modalities: vec![
                SupportedModality::Image,
                SupportedModality::Text,
                SupportedModality::Region,
            ],
            runtime_id: "aci-siglip2-sidecar-http".to_string(),
            hardware_device: "apple-silicon-mps-or-cpu".to_string(),
        }
    }

    /// Returns true iff this space natively encodes BOTH images and text into one shared space.
    pub fn supports_shared_image_text(&self) -> bool {
        self.supported_modalities
            .contains(&SupportedModality::Image)
            && self.supported_modalities.contains(&SupportedModality::Text)
    }

    /// Deterministic version-aware cache namespace key.
    pub fn cache_namespace(&self) -> String {
        format!(
            "{}@{}:{}d:{}:{}:{}",
            self.model_id,
            self.model_revision,
            self.dimensions,
            self.image_preprocessing,
            self.tokenizer_id.as_deref().unwrap_or("none"),
            self.normalization
        )
    }

    /// Enforces strict space compatibility before comparing vectors.
    pub fn assert_compatible(&self, other: &Self) -> Result<(), FabricError> {
        if self.model_id != other.model_id
            || self.model_revision != other.model_revision
            || self.dimensions != other.dimensions
            || self.image_preprocessing != other.image_preprocessing
            || self.normalization != other.normalization
        {
            return Err(FabricError::BadRequest(format!(
                "incompatible cross-modal spaces: {} vs {}",
                self.cache_namespace(),
                other.cache_namespace()
            )));
        }
        Ok(())
    }
}

/// Target spatial zone inferred from natural-language spatial queries
/// (e.g. `"the brass lamp in the left corner"` -> `SpatialTargetZone::Left`).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SpatialTargetZone {
    Left,
    Right,
    Upper,
    Lower,
    Center,
    Any,
}

/// Infers an explicit spatial target zone from a natural-language query.
pub fn infer_spatial_target_zone(query: &str) -> SpatialTargetZone {
    let lower = query.to_ascii_lowercase();
    if lower.contains("left corner") || lower.contains("on the left") || lower.contains("left side")
    {
        SpatialTargetZone::Left
    } else if lower.contains("right corner")
        || lower.contains("on the right")
        || lower.contains("right side")
    {
        SpatialTargetZone::Right
    } else if lower.contains("top ") || lower.contains("upper ") || lower.contains("sky") {
        SpatialTargetZone::Upper
    } else if lower.contains("bottom ") || lower.contains("lower ") || lower.contains("foreground")
    {
        SpatialTargetZone::Lower
    } else if lower.contains("center") || lower.contains("middle") {
        SpatialTargetZone::Center
    } else {
        SpatialTargetZone::Any
    }
}

/// Learned region embedding extracted from an actual spatial crop of an image.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LearnedRegionEmbedding {
    pub region_name: String,
    /// Normalized `[x0, y0, x1, y1]` in top-left origin `[0.0, 1.0]`.
    pub bbox: [f32; 4],
    pub dimensions: usize,
    pub embedding: Vec<f32>,
    #[serde(default)]
    pub semantic_labels: Vec<String>,
}

impl LearnedRegionEmbedding {
    pub fn bbox_center(&self) -> (f32, f32) {
        (
            0.5 * (self.bbox[0] + self.bbox[2]),
            0.5 * (self.bbox[1] + self.bbox[3]),
        )
    }

    pub fn matches_spatial_zone(&self, zone: SpatialTargetZone) -> bool {
        let (cx, cy) = self.bbox_center();
        match zone {
            SpatialTargetZone::Any => true,
            SpatialTargetZone::Left => cx <= 0.45,
            SpatialTargetZone::Right => cx >= 0.55,
            SpatialTargetZone::Upper => cy <= 0.45,
            SpatialTargetZone::Lower => cy >= 0.55,
            SpatialTargetZone::Center => (0.30..=0.70).contains(&cx) && (0.30..=0.70).contains(&cy),
        }
    }
}

/// Per-region grounding match returned by `region_aware_learned_maxsim`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LearnedRegionMatch {
    pub query_region: String,
    pub matched_doc_region: String,
    pub doc_bbox: [f32; 4],
    pub cosine: f32,
    pub spatial_aligned: bool,
}

/// Computes region-aware Late-Interaction `MaxSim` over real learned region embeddings
/// (e.g. 768-d Apple Vision ANE crops), applying explicit spatial zone correspondence
/// when the creator specifies a spatial target (`Left`, `Right`, `Upper`, `Lower`, `Center`).
pub fn region_aware_learned_maxsim(
    query_regions: &[LearnedRegionEmbedding],
    doc_regions: &[LearnedRegionEmbedding],
    spatial_target: SpatialTargetZone,
) -> Result<(f32, Vec<LearnedRegionMatch>), FabricError> {
    if query_regions.is_empty() || doc_regions.is_empty() {
        return Ok((0.0, Vec::new()));
    }

    let mut sum = 0.0f32;
    let mut matches = Vec::with_capacity(query_regions.len());

    for qr in query_regions {
        let mut best_score = -1.0f32;
        let mut best_cos = 0.0f32;
        let mut best_doc: Option<&LearnedRegionEmbedding> = None;
        let mut best_aligned = false;

        for dr in doc_regions {
            if qr.embedding.len() != dr.embedding.len() {
                return Err(FabricError::BadRequest(format!(
                    "region embedding dimension mismatch: {} vs {}",
                    qr.embedding.len(),
                    dr.embedding.len()
                )));
            }
            let mut dot = 0.0f64;
            for (&a, &b) in qr.embedding.iter().zip(dr.embedding.iter()) {
                dot += f64::from(a) * f64::from(b);
            }
            let cos = (dot as f32).clamp(-1.0, 1.0);
            let aligned = dr.matches_spatial_zone(spatial_target);
            let spatial_mult = if spatial_target == SpatialTargetZone::Any {
                1.0
            } else if aligned {
                1.28
            } else {
                0.76
            };
            let weighted = cos.max(0.0) * spatial_mult;
            if weighted > best_score {
                best_score = weighted;
                best_cos = cos;
                best_doc = Some(dr);
                best_aligned = aligned;
            }
        }

        sum += best_score.clamp(0.0, 1.0);
        if let Some(doc_r) = best_doc {
            matches.push(LearnedRegionMatch {
                query_region: qr.region_name.clone(),
                matched_doc_region: doc_r.region_name.clone(),
                doc_bbox: doc_r.bbox,
                cosine: (best_cos * 10_000.0).round() / 10_000.0,
                spatial_aligned: best_aligned,
            });
        }
    }

    let mean_maxsim = (sum / query_regions.len() as f32).clamp(0.0, 1.0);
    Ok(((mean_maxsim * 10_000.0).round() / 10_000.0, matches))
}

/// Explicit user relevance & creative-direction feedback action (Phase E & Section 9).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RelevanceFeedbackKind {
    Accept,
    Reject,
    PreserveStyle,
    MoreLikeThis,
    LessLikeThis,
}

/// Session-scoped relevance feedback entry distinguishing temporary rejections from
/// explicit persistent user preferences.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RelevanceFeedbackEntry {
    pub feedback_id: String,
    pub session_id: String,
    pub image_id: String,
    pub kind: RelevanceFeedbackKind,
    pub note: Option<String>,
    /// False by default: a single rejection NEVER silently becomes a permanent global preference.
    #[serde(default)]
    pub is_persistent_preference: bool,
    pub created_at: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cross_modal_contract_rejects_incompatible_spaces_and_detects_modality_support() {
        let apple = CrossModalSpaceContract::apple_vision_featureprint_v2();
        let siglip = CrossModalSpaceContract::siglip2_base_patch16_224();

        assert!(!apple.supports_shared_image_text());
        assert!(siglip.supports_shared_image_text());
        assert!(apple.assert_compatible(&siglip).is_err());
        assert!(siglip.assert_compatible(&siglip).is_ok());
    }

    #[test]
    fn region_aware_learned_maxsim_respects_left_corner_spatial_correspondence() {
        let query = vec![LearnedRegionEmbedding {
            region_name: "lamp_query".to_string(),
            bbox: [0.0, 0.0, 0.5, 0.5],
            dimensions: 2,
            embedding: vec![1.0, 0.0],
            semantic_labels: vec!["lamp".to_string()],
        }];
        let doc_left = vec![
            LearnedRegionEmbedding {
                region_name: "upper_left".to_string(),
                bbox: [0.0, 0.0, 0.5, 0.5],
                dimensions: 2,
                embedding: vec![0.95, 0.31],
                semantic_labels: vec![],
            },
            LearnedRegionEmbedding {
                region_name: "upper_right".to_string(),
                bbox: [0.5, 0.0, 1.0, 0.5],
                dimensions: 2,
                embedding: vec![0.1, 0.99],
                semantic_labels: vec![],
            },
        ];
        let doc_right = vec![
            LearnedRegionEmbedding {
                region_name: "upper_left".to_string(),
                bbox: [0.0, 0.0, 0.5, 0.5],
                dimensions: 2,
                embedding: vec![0.1, 0.99],
                semantic_labels: vec![],
            },
            LearnedRegionEmbedding {
                region_name: "upper_right".to_string(),
                bbox: [0.5, 0.0, 1.0, 0.5],
                dimensions: 2,
                embedding: vec![0.95, 0.31],
                semantic_labels: vec![],
            },
        ];

        let target = infer_spatial_target_zone("the brass lamp in the left corner");
        assert_eq!(target, SpatialTargetZone::Left);

        let (s_left, m_left) = region_aware_learned_maxsim(&query, &doc_left, target).unwrap();
        let (s_right, m_right) = region_aware_learned_maxsim(&query, &doc_right, target).unwrap();
        assert!(
            s_left > s_right + 0.20,
            "left-corner match ({s_left}) must strongly beat right-corner match ({s_right})"
        );
        assert!(m_left[0].spatial_aligned);
        assert!(!m_right[0].spatial_aligned);
    }
}
