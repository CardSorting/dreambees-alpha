// [LAYER: DOMAIN]
//! Lightweight hybrid generative model domain kernel (`gpt-image-2.6-sunburst` +
//! Traditional ML retrieval & compositional planning).
//!
//! Pure 0% I/O module: defines pricing math, interactive composition layers,
//! prefix-cache segmentation for cached-input optimization, conversational reply
//! synthesis, and refinement suggestions.

use serde::{Deserialize, Serialize};

use crate::domain::ml::creative_assistant::{
    build_contextual_suggestions, classify_creative_intent, compute_composition_diff,
    mine_shard_creative_knowledge, parse_chat_directives, synthesize_creative_reply,
    CreativeIntent, LayerDelta,
};
use crate::domain::ml::mood_classifier::detect_query_moods;
use crate::domain::ml::style_classifier::detect_query_styles;
use crate::domain::ml::text_processing::tokenize_positional;
use crate::domain::ml::weight_index::{WeightedInferenceCandidate, WeightedInferenceOutput};

/// Canonical model identifier for the hybrid generative image model.
pub const SUNBURST_MODEL_ID: &str = "gpt-image-2.6-sunburst";

/// Exact per-1M-token pricing schedule for `gpt-image-2.6-sunburst`.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct SunburstPricing {
    pub model: &'static str,
    pub image_input_per_million_usd: f64,
    pub image_output_per_million_usd: f64,
    pub image_cached_input_per_million_usd: f64,
    pub text_input_per_million_usd: f64,
    pub text_output_per_million_usd: Option<f64>,
    pub text_cached_input_per_million_usd: f64,
}

impl Default for SunburstPricing {
    fn default() -> Self {
        Self::sunburst_v2_6()
    }
}

impl SunburstPricing {
    /// Returns the official `gpt-image-2.6-sunburst` rate card:
    /// - Image: Input `$4.00`, Output `$15.00`, Cached input `$1.00` (per 1M tokens)
    /// - Text: Input `$2.50`, Output `-` (`None`), Cached input `$0.625` (per 1M tokens)
    pub const fn sunburst_v2_6() -> Self {
        Self {
            model: SUNBURST_MODEL_ID,
            image_input_per_million_usd: 4.00,
            image_output_per_million_usd: 15.00,
            image_cached_input_per_million_usd: 1.00,
            text_input_per_million_usd: 2.50,
            text_output_per_million_usd: None,
            text_cached_input_per_million_usd: 0.625,
        }
    }
}

/// Execution mode for the hybrid generative model.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum HybridExecutionMode {
    /// Traditional ML grounds the prompt & visual layers; invokes `gpt-image-2.6-sunburst`
    /// when an API key is configured, otherwise falls back cleanly to local Traditional ML.
    #[default]
    Hybrid,
    /// Pure zero-cost local Traditional ML retrieval & interactive composition synthesis.
    LocalMl,
    /// Forces `gpt-image-2.6-sunburst` generation (errors clearly if no API key is configured).
    Sunburst,
}

impl HybridExecutionMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Hybrid => "hybrid",
            Self::LocalMl => "local_ml",
            Self::Sunburst => "sunburst",
        }
    }
}

/// Output quality tier controlling image output token budget for `gpt-image-2.6-sunburst`.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum SunburstQuality {
    Low,
    #[default]
    Medium,
    High,
}

impl SunburstQuality {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
        }
    }

    pub fn parse_lossy(raw: Option<&str>) -> Self {
        match raw.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
            Some("low") | Some("fast") | Some("draft") => Self::Low,
            Some("high") | Some("hd") | Some("ultra") => Self::High,
            _ => Self::Medium,
        }
    }
}

/// Editable interactive composition layers maintained across multi-turn chat.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct CompositionLayers {
    pub subject: String,
    pub environment: String,
    pub lighting_mood: String,
    pub style_medium: String,
    pub camera_framing: String,
    pub aspect_ratio: String,
    #[serde(default)]
    pub negative_constraints: Vec<String>,
    #[serde(default)]
    pub reference_image_url: Option<String>,
    #[serde(default)]
    pub reference_image_id: Option<String>,
    #[serde(default)]
    pub locked_layers: Vec<String>,
}

/// Partial update patch sent from interactive composition controls in the UI.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CompositionLayerPatch {
    pub subject: Option<String>,
    pub environment: Option<String>,
    pub lighting_mood: Option<String>,
    pub style_medium: Option<String>,
    pub camera_framing: Option<String>,
    pub aspect_ratio: Option<String>,
    pub negative_constraints: Option<Vec<String>>,
    pub reference_image_url: Option<String>,
    pub reference_image_id: Option<String>,
    pub locked_layers: Option<Vec<String>>,
}

/// Exact token & USD cost breakdown for a single turn under `gpt-image-2.6-sunburst` pricing.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TokenCostBreakdown {
    pub model: String,
    pub executed_remote: bool,
    pub text_input_tokens: u64,
    pub text_cached_input_tokens: u64,
    pub image_input_tokens: u64,
    pub image_cached_input_tokens: u64,
    pub image_output_tokens: u64,
    pub text_cost_usd: f64,
    pub image_cost_usd: f64,
    pub total_cost_usd: f64,
    pub cache_savings_usd: f64,
    pub cache_hit_ratio: f32,
    pub cache_prefix_hash: String,
}

/// Full deterministic hybrid composition plan produced by Traditional ML before
/// optional `gpt-image-2.6-sunburst` rendering.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HybridCompositionPlan {
    pub composed_prompt: String,
    pub stable_prefix: String,
    pub dynamic_suffix: String,
    pub prefix_hash: String,
    pub layers: CompositionLayers,
    pub detected_style: Option<String>,
    pub detected_mood: Option<String>,
    pub intent: CreativeIntent,
    pub composition_diff: Vec<LayerDelta>,
    pub learned_prompt_boosts: Vec<String>,
    pub corpus_density: String,
    pub assistant_reply: String,
    pub refinement_suggestions: Vec<String>,
}

/// Maps UI aspect ratio tokens (`1:1`, `16:9`, `9:16`, `4:3`, `3:4`, `auto`)
/// to OpenAI `gpt-image-*` API size strings.
pub fn aspect_ratio_to_sunburst_size(aspect_ratio: Option<&str>) -> &'static str {
    match aspect_ratio.map(|s| s.trim()).unwrap_or("auto") {
        "16:9" | "4:3" | "landscape" => "1536x1024",
        "9:16" | "3:4" | "portrait" => "1024x1536",
        _ => "1024x1024",
    }
}

/// Estimates image output tokens for `gpt-image-2.6-sunburst` based on size and quality tier.
pub fn estimate_sunburst_image_output_tokens(
    aspect_ratio: Option<&str>,
    quality: SunburstQuality,
) -> u64 {
    let size = aspect_ratio_to_sunburst_size(aspect_ratio);
    match (size, quality) {
        ("1024x1024", SunburstQuality::Low) => 272,
        ("1024x1024", SunburstQuality::Medium) => 1_056,
        ("1024x1024", SunburstQuality::High) => 4_160,
        (_, SunburstQuality::Low) => 408,
        (_, SunburstQuality::Medium) => 1_584,
        (_, SunburstQuality::High) => 6_240,
    }
}

/// Estimates image input tokens for a reference composition image passed as visual context.
pub fn estimate_sunburst_image_input_tokens(has_reference_image: bool) -> u64 {
    if has_reference_image {
        512
    } else {
        0
    }
}

/// Computes exact USD cost & cached-input savings using the `gpt-image-2.6-sunburst` pricing table.
///
/// When `executed_remote` is `false` (local Traditional ML fallback or `local_ml` mode),
/// actual `text_cost_usd`, `image_cost_usd`, and `total_cost_usd` are `$0.00`, while
/// `cache_savings_usd` reflects the avoided remote cost.
#[allow(clippy::too_many_arguments)]
pub fn calculate_sunburst_cost(
    pricing: SunburstPricing,
    executed_remote: bool,
    text_input_tokens: u64,
    text_cached_input_tokens: u64,
    image_input_tokens: u64,
    image_cached_input_tokens: u64,
    image_output_tokens: u64,
    cache_prefix_hash: String,
) -> TokenCostBreakdown {
    let cached_text = text_cached_input_tokens.min(text_input_tokens);
    let uncached_text = text_input_tokens.saturating_sub(cached_text);

    let cached_image = image_cached_input_tokens.min(image_input_tokens);
    let uncached_image = image_input_tokens.saturating_sub(cached_image);

    let full_text_cost = (uncached_text as f64 / 1_000_000.0) * pricing.text_input_per_million_usd
        + (cached_text as f64 / 1_000_000.0) * pricing.text_cached_input_per_million_usd;

    let full_image_cost = (uncached_image as f64 / 1_000_000.0)
        * pricing.image_input_per_million_usd
        + (cached_image as f64 / 1_000_000.0) * pricing.image_cached_input_per_million_usd
        + (image_output_tokens as f64 / 1_000_000.0) * pricing.image_output_per_million_usd;

    let uncached_baseline_cost = (text_input_tokens as f64 / 1_000_000.0)
        * pricing.text_input_per_million_usd
        + (image_input_tokens as f64 / 1_000_000.0) * pricing.image_input_per_million_usd
        + (image_output_tokens as f64 / 1_000_000.0) * pricing.image_output_per_million_usd;

    let total_input = text_input_tokens.saturating_add(image_input_tokens);
    let total_cached = cached_text.saturating_add(cached_image);
    let cache_hit_ratio = if total_input > 0 {
        (total_cached as f32 / total_input as f32).clamp(0.0, 1.0)
    } else {
        0.0
    };

    let (text_cost_usd, image_cost_usd, total_cost_usd, cache_savings_usd) = if executed_remote {
        let total = full_text_cost + full_image_cost;
        let savings = (uncached_baseline_cost - total).max(0.0);
        (full_text_cost, full_image_cost, total, savings)
    } else {
        // Local Traditional ML execution costs $0.00 and saves the entire uncached remote baseline.
        (0.0, 0.0, 0.0, uncached_baseline_cost)
    };

    TokenCostBreakdown {
        model: pricing.model.to_string(),
        executed_remote,
        text_input_tokens,
        text_cached_input_tokens: cached_text,
        image_input_tokens,
        image_cached_input_tokens: cached_image,
        image_output_tokens: if executed_remote {
            image_output_tokens
        } else {
            0
        },
        text_cost_usd,
        image_cost_usd,
        total_cost_usd,
        cache_savings_usd,
        cache_hit_ratio,
        cache_prefix_hash,
    }
}

/// Applies an interactive `CompositionLayerPatch` on top of existing `CompositionLayers`.
pub fn apply_layer_patch(
    base: &CompositionLayers,
    patch: Option<&CompositionLayerPatch>,
) -> CompositionLayers {
    let mut next = base.clone();
    let Some(p) = patch else {
        return next;
    };
    if let Some(ref v) = p.subject {
        next.subject = v.trim().to_string();
    }
    if let Some(ref v) = p.environment {
        next.environment = v.trim().to_string();
    }
    if let Some(ref v) = p.lighting_mood {
        next.lighting_mood = v.trim().to_string();
    }
    if let Some(ref v) = p.style_medium {
        next.style_medium = v.trim().to_string();
    }
    if let Some(ref v) = p.camera_framing {
        next.camera_framing = v.trim().to_string();
    }
    if let Some(ref v) = p.aspect_ratio {
        if !v.trim().is_empty() {
            next.aspect_ratio = v.trim().to_string();
        }
    }
    if let Some(ref v) = p.negative_constraints {
        next.negative_constraints = v
            .iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
    }
    if let Some(ref v) = p.reference_image_url {
        let trimmed = v.trim();
        next.reference_image_url = if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        };
    }
    if let Some(ref v) = p.reference_image_id {
        let trimmed = v.trim();
        next.reference_image_id = if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        };
    }
    if let Some(ref v) = p.locked_layers {
        next.locked_layers = v
            .iter()
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty())
            .collect();
    }
    next
}

fn detect_camera_framing(prompt_lower: &str) -> Option<&'static str> {
    if prompt_lower.contains("close-up")
        || prompt_lower.contains("closeup")
        || prompt_lower.contains("macro")
        || prompt_lower.contains("closer")
    {
        Some("tight close-up framing, shallow depth of field")
    } else if prompt_lower.contains("wide shot")
        || prompt_lower.contains("wide-angle")
        || prompt_lower.contains("panoramic")
        || prompt_lower.contains("zoom out")
        || prompt_lower.contains("wider")
    {
        Some("expansive wide-angle framing, deep environmental perspective")
    } else if prompt_lower.contains("aerial")
        || prompt_lower.contains("top-down")
        || prompt_lower.contains("bird")
    {
        Some("elevated aerial perspective")
    } else if prompt_lower.contains("portrait") || prompt_lower.contains("headshot") {
        Some("balanced 85mm editorial portrait framing")
    } else if prompt_lower.contains("isometric") {
        Some("clean isometric 3/4 diorama angle")
    } else {
        None
    }
}

fn detect_environment_cue(prompt_lower: &str, concepts: &[String]) -> Option<String> {
    let env_keywords = [
        ("rain", "rain-slicked atmospheric backdrop"),
        ("forest", "lush layered forest environment"),
        ("ocean", "open coastal horizon and reflective water"),
        ("sea", "open coastal horizon and reflective water"),
        ("desert", "sun-baked desert dunes and atmospheric haze"),
        ("city", "detailed urban architectural skyline"),
        ("street", "textured city streetscape with depth"),
        ("neon", "neon-lit nocturnal urban setting"),
        ("space", "deep cosmic nebula and starfield"),
        ("studio", "clean controlled studio backdrop"),
        ("mountain", "towering alpine ridges and mist"),
        ("temple", "ancient stone sanctuary architecture"),
        ("interior", "warmly detailed architectural interior"),
    ];
    for (kw, desc) in env_keywords {
        if prompt_lower.contains(kw) {
            return Some(desc.to_string());
        }
    }
    if let Some(first) = concepts.first() {
        return Some(format!(
            "grounded {} visual setting",
            first.replace('_', " ")
        ));
    }
    None
}

/// Deterministic FNV-1a 32-bit hex digest (pure domain helper mirroring `heav3ns_micro::session::fnv1a_32`).
fn domain_fnv1a_hex(input: &str) -> String {
    let mut hash: u32 = 0x811c_9dc5;
    for byte in input.as_bytes() {
        hash ^= u32::from(*byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    format!("{hash:08x}")
}

/// Builds a prefix-cache-optimized `HybridCompositionPlan` by combining:
/// 1. Traditional ML retrieval output (`WeightedInferenceOutput`)
/// 2. 4-layer Style & Mood classifiers
/// 3. Previous session `CompositionLayers` + optional interactive UI `CompositionLayerPatch`
///
/// The resulting `stable_prefix` is ordered so constant art-direction rules, style/mood
/// anchors, and reference grounding sit at the front of the prompt — maximizing
/// `gpt-image-2.6-sunburst` cached-input hits (`$0.625/1M` text, `$1.00/1M` image).
#[allow(clippy::too_many_arguments)]
pub fn build_composition_plan(
    prompt: &str,
    ml_output: &WeightedInferenceOutput,
    prior_layers: Option<&CompositionLayers>,
    layer_patch: Option<&CompositionLayerPatch>,
    explicit_style: Option<&str>,
    explicit_mood: Option<&str>,
    aspect_ratio: Option<&str>,
    use_reference_image: bool,
) -> HybridCompositionPlan {
    let directives = parse_chat_directives(prompt);
    let trimmed = directives.cleaned_prompt.trim();
    let lower = trimmed.to_ascii_lowercase();

    let effective_prior = if directives.reset_composition {
        None
    } else {
        prior_layers
    };

    let intent = classify_creative_intent(
        trimmed,
        &directives,
        effective_prior.is_some(),
        layer_patch.is_some(),
    );

    // Mine real visual knowledge from the matching shard neighbors
    let knowledge = mine_shard_creative_knowledge(ml_output, trimmed);

    let positional_tokens = tokenize_positional(trimmed);
    let style_scores = detect_query_styles(&positional_tokens);
    let mood_scores = detect_query_moods(&positional_tokens);

    let detected_style = directives
        .slash_style
        .clone()
        .or_else(|| {
            explicit_style
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty() && s != "none")
        })
        .or_else(|| style_scores.first().map(|(id, _)| id.clone()))
        .or_else(|| {
            effective_prior
                .map(|l| l.style_medium.clone())
                .filter(|s| !s.is_empty())
        });

    let detected_mood = directives
        .slash_mood
        .clone()
        .or_else(|| {
            explicit_mood
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty() && s != "none")
        })
        .or_else(|| mood_scores.first().map(|(id, _)| id.clone()))
        .or_else(|| {
            effective_prior
                .map(|l| l.lighting_mood.clone())
                .filter(|s| !s.is_empty())
        });

    let hero: Option<&WeightedInferenceCandidate> = ml_output.results.first();

    let preserves_subject = matches!(
        intent,
        CreativeIntent::RefineComposition
            | CreativeIntent::StylePivot
            | CreativeIntent::Variation
            | CreativeIntent::NegativeConstraint
            | CreativeIntent::Advisory
    );

    let mut layers = match effective_prior {
        Some(prev) if preserves_subject => prev.clone(),
        Some(prev) => {
            let subject_locked = prev.locked_layers.iter().any(|l| l == "subject");
            CompositionLayers {
                subject: if subject_locked && !prev.subject.is_empty() {
                    prev.subject.clone()
                } else {
                    trimmed.to_string()
                },
                environment: prev.environment.clone(),
                lighting_mood: prev.lighting_mood.clone(),
                style_medium: prev.style_medium.clone(),
                camera_framing: prev.camera_framing.clone(),
                aspect_ratio: prev.aspect_ratio.clone(),
                negative_constraints: prev.negative_constraints.clone(),
                reference_image_url: prev.reference_image_url.clone(),
                reference_image_id: prev.reference_image_id.clone(),
                locked_layers: prev.locked_layers.clone(),
            }
        }
        None => CompositionLayers {
            subject: trimmed.to_string(),
            environment: String::new(),
            lighting_mood: String::new(),
            style_medium: String::new(),
            camera_framing: "balanced cinematic composition, natural focal hierarchy".to_string(),
            aspect_ratio: "1:1".to_string(),
            negative_constraints: vec![
                "watermark".to_string(),
                "text overlay".to_string(),
                "lowres artifacts".to_string(),
            ],
            reference_image_url: None,
            reference_image_id: None,
            locked_layers: Vec::new(),
        },
    };

    if let Some(ref lock_target) = directives.toggle_lock_layer {
        if let Some(pos) = layers.locked_layers.iter().position(|l| l == lock_target) {
            layers.locked_layers.remove(pos);
        } else {
            layers.locked_layers.push(lock_target.clone());
        }
    }

    let is_locked = |name: &str, locked: &[String]| locked.iter().any(|l| l == name);

    if layers.subject.is_empty() {
        layers.subject = trimmed.to_string();
    }

    if !is_locked("style", &layers.locked_layers)
        && !is_locked("style_medium", &layers.locked_layers)
    {
        if let Some(ref style_id) = detected_style {
            layers.style_medium = style_id.replace("style:", "").replace('-', " ");
        } else if layers.style_medium.is_empty() {
            layers.style_medium = "editorial studio photography".to_string();
        }
    }

    if !is_locked("mood", &layers.locked_layers)
        && !is_locked("lighting", &layers.locked_layers)
        && !is_locked("lighting_mood", &layers.locked_layers)
    {
        if let Some(ref mood_id) = detected_mood {
            layers.lighting_mood = mood_id.replace("mood:", "").replace('-', " ");
        } else if layers.lighting_mood.is_empty() {
            layers.lighting_mood =
                knowledge.lighting_cues.first().cloned().unwrap_or_else(|| {
                    "sculpted natural key lighting, rich tonal depth".to_string()
                });
        }
    }

    if !is_locked("camera", &layers.locked_layers)
        && !is_locked("camera_framing", &layers.locked_layers)
    {
        if let Some(cam) = detect_camera_framing(&lower) {
            layers.camera_framing = cam.to_string();
        } else if effective_prior.is_none() {
            if let Some(shard_cam) = knowledge.camera_cues.first() {
                layers.camera_framing = shard_cam.clone();
            }
        }
    }

    if !is_locked("environment", &layers.locked_layers) {
        if let Some(env_cue) = detect_environment_cue(&lower, &ml_output.expanded_concepts) {
            if layers.environment.is_empty() || !preserves_subject {
                layers.environment = env_cue;
            }
        } else if layers.environment.is_empty() {
            if let Some(atmo) = knowledge.atmosphere_cues.first() {
                layers.environment = atmo.clone();
            }
        }
    }

    let resolved_ratio = directives.slash_ratio.as_deref().or(aspect_ratio);
    if !is_locked("ratio", &layers.locked_layers)
        && !is_locked("aspect_ratio", &layers.locked_layers)
    {
        if let Some(ar) = resolved_ratio.map(|s| s.trim()).filter(|s| !s.is_empty()) {
            layers.aspect_ratio = if ar == "auto" {
                "1:1".to_string()
            } else {
                ar.to_string()
            };
        } else if layers.aspect_ratio.is_empty() {
            layers.aspect_ratio = "1:1".to_string();
        }
    }

    // Merge inline negative constraints ("no fog", "without crowd") cleanly
    for neg in &directives.extracted_negatives {
        if !layers.negative_constraints.iter().any(|n| n == neg) {
            layers.negative_constraints.push(neg.clone());
        }
    }

    if use_reference_image && layers.reference_image_url.is_none() {
        if let Some(h) = hero {
            layers.reference_image_url = Some(h.original_url.clone());
            layers.reference_image_id = Some(h.image_id.clone());
        }
    }

    // Apply explicit interactive UI layer edits last so user tweaks always win.
    layers = apply_layer_patch(&layers, layer_patch);

    // Construct a deterministic cache-friendly stable prefix:
    // Fixed art-direction preamble + style + mood + framing + negative guardrails stay at the front
    // so iterative chat edits hit gpt-image-2.6-sunburst cached input tokens.
    let neg_clause = if layers.negative_constraints.is_empty() {
        "clean composition".to_string()
    } else {
        format!("avoid {}", layers.negative_constraints.join(", "))
    };

    let stable_prefix = format!(
        "Dreambees Nova Sunburst Composition Harness | Style: {} | Lighting & Mood: {} | Framing: {} | Aspect: {} | Constraints: {}",
        layers.style_medium,
        layers.lighting_mood,
        layers.camera_framing,
        layers.aspect_ratio,
        neg_clause,
    );

    let ml_grounding = hero
        .map(|h| {
            let snippet: String = h.canonical_description.chars().take(120).collect();
            if snippet.is_empty() {
                String::new()
            } else {
                format!(" | Visual grounding cue: {snippet}")
            }
        })
        .unwrap_or_default();

    let refinement_clause = if effective_prior.is_some() && preserves_subject {
        format!(" | Interactive refinement: {trimmed}")
    } else {
        String::new()
    };

    let env_clause = if layers.environment.is_empty() {
        String::new()
    } else {
        format!(" | Environment: {}", layers.environment)
    };

    let dynamic_suffix = format!(
        "Subject: {}{}{}{}",
        layers.subject, env_clause, refinement_clause, ml_grounding
    );

    let composed_prompt = format!("{stable_prefix}\n{dynamic_suffix}");
    let prefix_hash = domain_fnv1a_hex(&stable_prefix);

    let composition_diff = compute_composition_diff(effective_prior, &layers);
    let assistant_reply =
        synthesize_creative_reply(intent, trimmed, &layers, &composition_diff, &knowledge);
    let refinement_suggestions = build_contextual_suggestions(
        &layers,
        &knowledge,
        detected_style.as_deref(),
        detected_mood.as_deref(),
    );

    HybridCompositionPlan {
        composed_prompt,
        stable_prefix,
        dynamic_suffix,
        prefix_hash,
        layers,
        detected_style,
        detected_mood,
        intent,
        composition_diff,
        learned_prompt_boosts: knowledge.learned_prompt_boosts,
        corpus_density: knowledge.corpus_density,
        assistant_reply,
        refinement_suggestions,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sunburst_pricing_matches_exact_rate_card() {
        let p = SunburstPricing::sunburst_v2_6();
        assert_eq!(p.model, "gpt-image-2.6-sunburst");
        assert!((p.image_input_per_million_usd - 4.00).abs() < 1e-9);
        assert!((p.image_output_per_million_usd - 15.00).abs() < 1e-9);
        assert!((p.image_cached_input_per_million_usd - 1.00).abs() < 1e-9);
        assert!((p.text_input_per_million_usd - 2.50).abs() < 1e-9);
        assert_eq!(p.text_output_per_million_usd, None);
        assert!((p.text_cached_input_per_million_usd - 0.625).abs() < 1e-9);
    }

    #[test]
    fn cached_input_cost_computes_exact_75_percent_input_discount() {
        let breakdown = calculate_sunburst_cost(
            SunburstPricing::sunburst_v2_6(),
            true,
            1_000_000, // 1M text input
            1_000_000, // 100% cached -> $0.625 instead of $2.50
            1_000_000, // 1M image input
            1_000_000, // 100% cached -> $1.00 instead of $4.00
            1_000_000, // 1M image output -> $15.00
            "deadbeef".to_string(),
        );
        assert!((breakdown.text_cost_usd - 0.625).abs() < 1e-6);
        assert!((breakdown.image_cost_usd - 16.00).abs() < 1e-6);
        assert!((breakdown.total_cost_usd - 16.625).abs() < 1e-6);
        // Savings: ($2.50 - $0.625) + ($4.00 - $1.00) = $1.875 + $3.00 = $4.875
        assert!((breakdown.cache_savings_usd - 4.875).abs() < 1e-6);
        assert!((breakdown.cache_hit_ratio - 1.0).abs() < 1e-6);
    }

    #[test]
    fn local_ml_execution_costs_zero_and_records_avoided_remote_savings() {
        let breakdown = calculate_sunburst_cost(
            SunburstPricing::sunburst_v2_6(),
            false,
            100,
            60,
            512,
            512,
            1_056,
            "cafebabe".to_string(),
        );
        assert_eq!(breakdown.total_cost_usd, 0.0);
        assert_eq!(breakdown.image_output_tokens, 0);
        assert!(breakdown.cache_savings_usd > 0.0);
    }

    #[test]
    fn incremental_refinement_preserves_subject_and_stable_prefix_hash() {
        let empty_ml = WeightedInferenceOutput {
            normalized_tokens: vec!["cyberpunk".to_string(), "samurai".to_string()],
            expanded_concepts: vec!["cyberpunk".to_string(), "warrior".to_string()],
            bigrams: vec![],
            fuzzy_recoveries: vec![],
            candidates_scored: 0,
            duplicates_collapsed: 0,
            total_indexed_docs: 0,
            total_shards_loaded: 0,
            results: vec![],
        };

        let turn1 = build_composition_plan(
            "cyberpunk samurai standing on a neon rooftop",
            &empty_ml,
            None,
            None,
            Some("cyberpunk"),
            Some("neon-night"),
            Some("16:9"),
            false,
        );
        assert_eq!(turn1.layers.aspect_ratio, "16:9");

        let turn2 = build_composition_plan(
            "add falling rain and sharper reflections",
            &empty_ml,
            Some(&turn1.layers),
            None,
            Some("cyberpunk"),
            Some("neon-night"),
            Some("16:9"),
            false,
        );
        assert_eq!(turn2.layers.subject, turn1.layers.subject);
        assert_eq!(
            turn2.prefix_hash, turn1.prefix_hash,
            "stable prefix must stay identical across refinements for cached-input hits"
        );
    }
}
