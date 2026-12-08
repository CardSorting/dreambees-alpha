// [LAYER: DOMAIN]
//! Automated Visual Understanding & Provenance-Separated Attribute Extraction (0% I/O).
//!
//! Implements Section 3.2 & Section X of the GALX ACI Commission:
//! - Produces structured, machine-readable `VisualUnderstandingRecord` representations.
//! - Strictly separates `AnnotationOrigin::VerifiedMetadata` from `AnnotationOrigin::ModelInferred`.
//! - Attaches explicit confidence scores (`0.0..=1.0`) so uncertain classifications are never
//!   treated as established facts.

use serde::{Deserialize, Serialize};

use crate::domain::ml::mood_classifier::detect_query_moods;
use crate::domain::ml::style_classifier::detect_query_styles;
use crate::domain::ml::text_processing::{canonicalize_concepts, tokenize_positional};
use crate::domain::ml::weight_index::CompactAssetMeta;

/// Distinguishes verified source metadata from automated model-inferred interpretations.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AnnotationOrigin {
    VerifiedMetadata,
    ModelInferred,
}

/// A single extracted attribute paired with its confidence score and origin.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ConfidentAttribute {
    pub value: String,
    pub confidence: f32,
    pub origin: AnnotationOrigin,
}

/// Quality & governance signals evaluated automatically during ingestion or inspection.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct VisualQualitySignals {
    pub completeness_score: f32,
    pub boilerplate_ratio: f32,
    pub has_provenance_source: bool,
    pub source_provider: String,
    pub source_count: usize,
    pub needs_human_review: bool,
    pub review_reason: Option<String>,
}

/// Structured visual understanding record for an indexed image asset.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VisualUnderstandingRecord {
    pub image_id: String,
    pub original_url: String,
    pub primary_subject: ConfidentAttribute,
    pub environment: Option<ConfidentAttribute>,
    pub lighting_profile: Option<ConfidentAttribute>,
    pub dominant_palette: Vec<ConfidentAttribute>,
    pub composition_framing: Option<ConfidentAttribute>,
    pub style_classifications: Vec<ConfidentAttribute>,
    pub mood_classifications: Vec<ConfidentAttribute>,
    pub semantic_categories: Vec<ConfidentAttribute>,
    pub quality: VisualQualitySignals,
}

const ENVIRONMENT_LEXICON: &[(&str, &str)] = &[
    ("garden", "garden"),
    ("forest", "forest"),
    ("woods", "forest"),
    ("city", "urban cityscape"),
    ("street", "city street"),
    ("alley", "urban alley"),
    ("rooftop", "rooftop"),
    ("ocean", "coastal ocean"),
    ("sea", "coastal sea"),
    ("beach", "beach"),
    ("mountain", "alpine mountains"),
    ("desert", "desert dunes"),
    ("temple", "ancient temple"),
    ("cathedral", "cathedral interior"),
    ("castle", "castle architecture"),
    ("interior", "architectural interior"),
    ("studio", "controlled studio"),
    ("space", "cosmic space"),
    ("nebula", "deep space nebula"),
    ("cafe", "cozy cafe"),
    ("library", "library interior"),
];

const LIGHTING_LEXICON: &[(&str, &str)] = &[
    ("golden hour", "warm golden hour"),
    ("sunset", "warm sunset light"),
    ("sunrise", "dawn light"),
    ("neon", "electric neon lighting"),
    ("volumetric", "volumetric god rays"),
    ("moonlight", "cool moonlight"),
    ("candlelight", "warm candlelight"),
    ("chiaroscuro", "dramatic chiaroscuro"),
    ("rim light", "edge rim lighting"),
    ("backlit", "backlit silhouette"),
    ("bioluminescent", "bioluminescent glow"),
    ("natural light", "natural daylight"),
    ("soft light", "soft diffused light"),
    ("overcast", "even overcast light"),
];

const PALETTE_LEXICON: &[(&str, &str)] = &[
    ("golden", "warm gold"),
    ("amber", "amber"),
    ("crimson", "crimson"),
    ("red", "red"),
    ("emerald", "emerald green"),
    ("green", "natural green"),
    ("cyan", "electric cyan"),
    ("teal", "teal"),
    ("blue", "deep blue"),
    ("violet", "violet"),
    ("purple", "purple"),
    ("pastel", "soft pastel"),
    ("monochrome", "monochrome"),
    ("black and white", "monochrome"),
    ("silver", "metallic silver"),
    ("warm", "warm tones"),
    ("cool", "cool tones"),
];

const COMPOSITION_LEXICON: &[(&str, &str)] = &[
    ("close-up", "close-up portrait"),
    ("closeup", "close-up portrait"),
    ("portrait", "centered portrait"),
    ("wide shot", "wide establishing shot"),
    ("wide-angle", "wide-angle perspective"),
    ("panoramic", "panoramic vista"),
    ("aerial", "aerial vantage"),
    ("isometric", "isometric diorama"),
    ("symmetrical", "symmetrical composition"),
    ("macro", "macro detail"),
    ("low angle", "low-angle monumental"),
    ("full body", "full-body framing"),
];

const BOILERPLATE_TERMS: &[&str] = &[
    "masterpiece",
    "best quality",
    "high quality",
    "absurdres",
    "8k",
    "4k",
    "uhd",
    "score_9",
    "1girl",
    "1boy",
    "solo",
    "highres",
];

/// Stateless extractor producing structured `VisualUnderstandingRecord` objects
/// from indexed shard documents or raw text descriptions.
pub struct VisualUnderstandingExtractor;

impl VisualUnderstandingExtractor {
    /// Extracts a structured visual understanding record from an indexed shard document.
    pub fn analyze_doc(doc: &CompactAssetMeta) -> VisualUnderstandingRecord {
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

        Self::analyze_text(
            &doc.image_id,
            &doc.original_url,
            &combined,
            &doc.source_provider,
            usize::from(doc.source_count),
            doc.completeness_score,
        )
    }

    /// Extracts structured visual attributes, confidence scores, and quality/review flags
    /// from an image's text representation and provenance metadata.
    pub fn analyze_text(
        image_id: &str,
        original_url: &str,
        text: &str,
        source_provider: &str,
        source_count: usize,
        completeness_score: f32,
    ) -> VisualUnderstandingRecord {
        let lower = text.to_ascii_lowercase();
        let positional = tokenize_positional(text);
        let concepts = canonicalize_concepts(&positional);

        // 1. Primary subject (first substantive clause or highest-signal concept)
        let primary_subject = extract_primary_subject(text, &concepts);

        // 2. Environment, Lighting, Palette, Composition
        let environment = match_first_lexicon(&lower, ENVIRONMENT_LEXICON, 0.82);
        let lighting_profile = match_first_lexicon(&lower, LIGHTING_LEXICON, 0.80);
        let composition_framing = match_first_lexicon(&lower, COMPOSITION_LEXICON, 0.78);
        let dominant_palette = match_all_lexicon(&lower, PALETTE_LEXICON, 0.76, 4);

        // 3. 4-layer Zenith Style & Mood classifications
        let style_classifications = detect_query_styles(&positional)
            .into_iter()
            .take(3)
            .map(|(id, score)| ConfidentAttribute {
                value: id.replace("style:", ""),
                confidence: score.clamp(0.0, 1.0),
                origin: AnnotationOrigin::ModelInferred,
            })
            .collect::<Vec<_>>();

        let mood_classifications = detect_query_moods(&positional)
            .into_iter()
            .take(3)
            .map(|(id, score)| ConfidentAttribute {
                value: id.replace("mood:", ""),
                confidence: score.clamp(0.0, 1.0),
                origin: AnnotationOrigin::ModelInferred,
            })
            .collect::<Vec<_>>();

        // 4. Semantic categories from Visual Ontology concepts
        let semantic_categories = concepts
            .into_iter()
            .take(6)
            .map(|c| ConfidentAttribute {
                value: c.replace("concept:", "").replace('_', " "),
                confidence: 0.75,
                origin: AnnotationOrigin::ModelInferred,
            })
            .collect::<Vec<_>>();

        // 5. Automated dataset quality & active-learning review flag
        let total_words = positional.len().max(1);
        let boilerplate_hits = BOILERPLATE_TERMS
            .iter()
            .filter(|b| lower.contains(**b))
            .count();
        let boilerplate_ratio = (boilerplate_hits as f32 / total_words as f32).clamp(0.0, 1.0);
        let has_provenance_source = !source_provider.trim().is_empty() && !original_url.is_empty();

        let (needs_human_review, review_reason) = if !has_provenance_source {
            (true, Some("Missing verified source provenance".to_string()))
        } else if primary_subject.confidence < 0.45 {
            (
                true,
                Some("Low-confidence subject extraction (active-learning candidate)".to_string()),
            )
        } else if boilerplate_ratio > 0.45 {
            (
                true,
                Some("High boilerplate-to-signal ratio in source caption".to_string()),
            )
        } else {
            (false, None)
        };

        VisualUnderstandingRecord {
            image_id: image_id.to_string(),
            original_url: original_url.to_string(),
            primary_subject,
            environment,
            lighting_profile,
            dominant_palette,
            composition_framing,
            style_classifications,
            mood_classifications,
            semantic_categories,
            quality: VisualQualitySignals {
                completeness_score: completeness_score.clamp(0.0, 1.0),
                boilerplate_ratio,
                has_provenance_source,
                source_provider: source_provider.to_string(),
                source_count,
                needs_human_review,
                review_reason,
            },
        }
    }
}

fn extract_primary_subject(text: &str, concepts: &[String]) -> ConfidentAttribute {
    let first_clause = text
        .split([',', '.', ';', '|', '\n'])
        .map(str::trim)
        .find(|seg| {
            let lower = seg.to_ascii_lowercase();
            seg.len() >= 4 && !BOILERPLATE_TERMS.iter().any(|b| lower == *b)
        });

    if let Some(clause) = first_clause {
        let truncated: String = clause.chars().take(64).collect();
        let confidence = if concepts.is_empty() { 0.62 } else { 0.84 };
        ConfidentAttribute {
            value: truncated,
            confidence,
            origin: AnnotationOrigin::ModelInferred,
        }
    } else if let Some(first_concept) = concepts.first() {
        ConfidentAttribute {
            value: first_concept.replace("concept:", "").replace('_', " "),
            confidence: 0.55,
            origin: AnnotationOrigin::ModelInferred,
        }
    } else {
        ConfidentAttribute {
            value: "unclassified visual subject".to_string(),
            confidence: 0.25,
            origin: AnnotationOrigin::ModelInferred,
        }
    }
}

fn match_first_lexicon(
    lower: &str,
    lexicon: &[(&str, &str)],
    base_confidence: f32,
) -> Option<ConfidentAttribute> {
    for &(needle, label) in lexicon {
        if lower.contains(needle) {
            return Some(ConfidentAttribute {
                value: label.to_string(),
                confidence: base_confidence,
                origin: AnnotationOrigin::ModelInferred,
            });
        }
    }
    None
}

fn match_all_lexicon(
    lower: &str,
    lexicon: &[(&str, &str)],
    base_confidence: f32,
    limit: usize,
) -> Vec<ConfidentAttribute> {
    let mut out = Vec::new();
    for &(needle, label) in lexicon {
        if lower.contains(needle) && !out.iter().any(|a: &ConfidentAttribute| a.value == label) {
            out.push(ConfidentAttribute {
                value: label.to_string(),
                confidence: base_confidence,
                origin: AnnotationOrigin::ModelInferred,
            });
            if out.len() >= limit {
                break;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_structured_visual_understanding_with_confidence_and_provenance() {
        let rec = VisualUnderstandingExtractor::analyze_text(
            "img_retriever",
            "https://cdn3.mage.space/creations/dog/image/retriever.jpg",
            "A golden retriever sitting in a lush garden under natural light, centered portrait, green foliage",
            "mage.space",
            2,
            0.92,
        );
        assert!(rec.primary_subject.value.contains("golden retriever"));
        assert!(rec.primary_subject.confidence >= 0.6);
        assert_eq!(rec.primary_subject.origin, AnnotationOrigin::ModelInferred);
        assert_eq!(
            rec.environment.as_ref().map(|e| e.value.as_str()),
            Some("garden")
        );
        assert_eq!(
            rec.lighting_profile.as_ref().map(|l| l.value.as_str()),
            Some("natural daylight")
        );
        assert!(rec
            .dominant_palette
            .iter()
            .any(|p| p.value == "natural green" || p.value == "warm gold"));
        assert!(!rec.quality.needs_human_review);
    }
}
