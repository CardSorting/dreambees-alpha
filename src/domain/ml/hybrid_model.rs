// [LAYER: DOMAIN]
//! Lightweight hybrid generative model domain kernel (`gpt-image-2.6-sunburst` +
//! Traditional ML retrieval & compositional planning).
//!
//! Pure 0% I/O module: defines pricing math, interactive composition layers,
//! prefix-cache segmentation for cached-input optimization, conversational reply
//! synthesis, and refinement suggestions.

use serde::{Deserialize, Serialize};

use crate::domain::errors::FabricError;
use crate::domain::ml::creative_assistant::{
    build_contextual_suggestions, classify_creative_intent, compute_composition_diff,
    mine_shard_creative_knowledge, parse_chat_directives, synthesize_creative_reply,
    CreativeIntent, LayerDelta, LUNA_MODEL_ID,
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

/// Independent BYOK modality channel with its own URL schema, provider presets, and credentials.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum ByokChannel {
    /// Image generation models (`POST /images/generations`, e.g. `gpt-image-2.6-sunburst`).
    Image,
    /// AI text generation & multimodal reasoning models (`POST /responses`, e.g. `gpt-6-luna`).
    Text,
}

impl ByokChannel {
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::Image => "image",
            Self::Text => "text",
        }
    }

    pub const fn api_base_path(&self) -> &'static str {
        match self {
            Self::Image => "/api/micro/byok/image",
            Self::Text => "/api/micro/byok/text",
        }
    }

    pub const fn page_route(&self) -> &'static str {
        match self {
            Self::Image => "/settings/byok/image",
            Self::Text => "/settings/byok/text",
        }
    }
}

/// Origin of the active BYOK API key.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ByokKeySource {
    #[default]
    None,
    Environment,
    Memory,
    Vault,
}

/// Live connectivity verification state for the configured BYOK provider.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ByokVerificationStatus {
    #[default]
    Unverified,
    Verified,
    InvalidKey,
    Unreachable,
    Error,
}

/// Detailed diagnostic result of a BYOK provider verification probe.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct ByokVerificationState {
    pub status: ByokVerificationStatus,
    pub checked_at: Option<String>,
    pub latency_ms: Option<u64>,
    pub message: Option<String>,
    pub http_status: Option<u16>,
    pub models_count: Option<usize>,
    pub model_found: Option<bool>,
    pub image_model_found: Option<bool>,
    pub luna_model_found: Option<bool>,
}

/// Grouping category for BYOK providers in Settings UI and provider catalog.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ByokProviderCategory {
    Cloud,
    Gateway,
    Local,
}

/// Wire protocol spoken by a BYOK provider adapter.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ByokWireProtocol {
    OpenAiImages,
    OpenAiResponses,
    OpenAiChat,
    AnthropicMessages,
    GeminiOpenAi,
    BflFlux,
    FalRun,
    ReplicatePredictions,
    IdeogramV3,
    StabilityV2Beta,
}

/// Authentication header scheme required by a BYOK provider adapter.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ByokAuthScheme {
    Bearer,
    AnthropicApiKey,
    BflXKey,
    FalKey,
    IdeogramApiKey,
}

/// Circuit breaker state tracked per provider by `ByokProviderRouter`.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ByokCircuitState {
    #[default]
    Closed,
    Degraded,
    Open,
}

/// Live health, latency EMA, and circuit-breaker telemetry for a registered BYOK provider.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct ByokProviderHealth {
    pub provider_id: String,
    pub circuit_state: ByokCircuitState,
    pub success_count: u64,
    pub failure_count: u64,
    pub consecutive_failures: u32,
    pub avg_latency_ms: Option<u64>,
    pub last_error: Option<String>,
    pub last_success_at: Option<String>,
    pub last_failure_at: Option<String>,
    pub retry_after_secs: Option<u64>,
}

impl ByokProviderHealth {
    pub fn healthy_default(provider_id: impl Into<String>) -> Self {
        Self {
            provider_id: provider_id.into(),
            circuit_state: ByokCircuitState::Closed,
            ..Default::default()
        }
    }
}

/// User-authored hands-on experience overview & field note for a specific BYOK model.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ByokModelExperienceReview {
    pub review_id: String,
    pub channel: ByokChannel,
    pub provider_id: String,
    pub model_id: String,
    pub author: String,
    pub rating: u8,
    pub headline: String,
    pub experience_notes: String,
    #[serde(default)]
    pub prompt_tip: Option<String>,
    #[serde(default)]
    pub best_for_tags: Vec<String>,
    pub created_at: String,
}

/// Tag frequency item aggregated across a model's experience reviews.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ByokModelExperienceTagCount {
    pub tag: String,
    pub count: usize,
}

/// Aggregated experience overview and review feed for a specific `(channel, provider_id, model_id)`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ByokModelExperienceSummary {
    pub channel: ByokChannel,
    pub provider_id: String,
    pub model_id: String,
    pub review_count: usize,
    pub average_rating: f32,
    pub rating_distribution: [usize; 5],
    pub top_tags: Vec<ByokModelExperienceTagCount>,
    pub reviews: Vec<ByokModelExperienceReview>,
}

/// Validated normalized fields for a new BYOK model experience review.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedModelExperienceInput {
    pub provider_id: String,
    pub model_id: String,
    pub author: String,
    pub rating: u8,
    pub headline: String,
    pub experience_notes: String,
    pub prompt_tip: Option<String>,
    pub best_for_tags: Vec<String>,
}

/// Validates and sanitizes user input for a BYOK model experience review (0% I/O).
#[allow(clippy::too_many_arguments)]
pub fn validate_byok_experience_fields(
    provider_id: &str,
    model_id: &str,
    author: Option<&str>,
    rating: u8,
    headline: &str,
    experience_notes: &str,
    prompt_tip: Option<&str>,
    best_for_tags: &[String],
) -> Result<ValidatedModelExperienceInput, FabricError> {
    let norm_provider = normalize_byok_provider_id(provider_id);
    let valid_model = validate_byok_model_id(model_id, "model_id")?;
    if !(1..=5).contains(&rating) {
        return Err(FabricError::BadRequest(
            "rating must be between 1 and 5 stars".to_string(),
        ));
    }
    let clean_headline = headline.trim();
    if clean_headline.len() < 3 || clean_headline.len() > 140 {
        return Err(FabricError::BadRequest(
            "headline must be between 3 and 140 characters".to_string(),
        ));
    }
    let clean_notes = experience_notes.trim();
    if clean_notes.len() < 8 || clean_notes.len() > 2000 {
        return Err(FabricError::BadRequest(
            "experience notes must be between 8 and 2000 characters".to_string(),
        ));
    }
    let clean_author = author
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(48).collect::<String>())
        .unwrap_or_else(|| "Studio Creator".to_string());

    let clean_tip = prompt_tip
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(400).collect::<String>());

    let mut clean_tags: Vec<String> = Vec::new();
    for raw in best_for_tags {
        let t: String = raw.trim().chars().take(32).collect();
        if t.len() >= 2 && !clean_tags.iter().any(|x| x.eq_ignore_ascii_case(&t)) {
            clean_tags.push(t);
            if clean_tags.len() >= 6 {
                break;
            }
        }
    }

    Ok(ValidatedModelExperienceInput {
        provider_id: norm_provider,
        model_id: valid_model,
        author: clean_author,
        rating,
        headline: clean_headline.to_string(),
        experience_notes: clean_notes.to_string(),
        prompt_tip: clean_tip,
        best_for_tags: clean_tags,
    })
}

/// Aggregates experience reviews into per-model summaries ordered by review count & rating.
pub fn aggregate_byok_model_experiences(
    reviews: &[ByokModelExperienceReview],
    channel_filter: Option<ByokChannel>,
    provider_filter: Option<&str>,
    model_filter: Option<&str>,
) -> Vec<ByokModelExperienceSummary> {
    use std::collections::BTreeMap;

    let norm_provider = provider_filter
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(normalize_byok_provider_id);
    let norm_model = model_filter
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_lowercase);

    let mut buckets: BTreeMap<(String, String, String), Vec<ByokModelExperienceReview>> =
        BTreeMap::new();

    for rev in reviews {
        if let Some(ch) = channel_filter {
            if rev.channel != ch {
                continue;
            }
        }
        if let Some(ref pid) = norm_provider {
            if rev.provider_id != *pid {
                continue;
            }
        }
        if let Some(ref mid) = norm_model {
            if rev.model_id.to_ascii_lowercase() != *mid {
                continue;
            }
        }
        let key = (
            rev.channel.as_str().to_string(),
            rev.provider_id.clone(),
            rev.model_id.clone(),
        );
        buckets.entry(key).or_default().push(rev.clone());
    }

    let mut summaries = Vec::with_capacity(buckets.len());
    for (_, mut list) in buckets {
        list.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        let first = &list[0];
        let mut dist = [0usize; 5];
        let mut rating_sum = 0u64;
        let mut tag_map: BTreeMap<String, usize> = BTreeMap::new();

        for item in &list {
            let r = item.rating.clamp(1, 5);
            dist[(r - 1) as usize] += 1;
            rating_sum += u64::from(r);
            for tag in &item.best_for_tags {
                *tag_map.entry(tag.clone()).or_insert(0) += 1;
            }
        }

        let mut top_tags: Vec<ByokModelExperienceTagCount> = tag_map
            .into_iter()
            .map(|(tag, count)| ByokModelExperienceTagCount { tag, count })
            .collect();
        top_tags.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.tag.cmp(&b.tag)));
        top_tags.truncate(8);

        let review_count = list.len();
        let average_rating = if review_count > 0 {
            ((rating_sum as f64 / review_count as f64) * 10.0).round() as f32 / 10.0
        } else {
            0.0
        };

        summaries.push(ByokModelExperienceSummary {
            channel: first.channel,
            provider_id: first.provider_id.clone(),
            model_id: first.model_id.clone(),
            review_count,
            average_rating,
            rating_distribution: dist,
            top_tags,
            reviews: list,
        });
    }

    summaries.sort_by(|a, b| {
        b.review_count
            .cmp(&a.review_count)
            .then_with(|| b.average_rating.total_cmp(&a.average_rating))
            .then_with(|| a.model_id.cmp(&b.model_id))
    });
    summaries
}

/// Resolved routing descriptor returned by `ByokProviderRouter`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ByokRouteDescriptor {
    pub provider_id: String,
    pub display_name: String,
    pub channel: ByokChannel,
    pub wire_protocol: ByokWireProtocol,
    pub auth_scheme: ByokAuthScheme,
    pub base_url: String,
    pub model: String,
    pub supports_keyless: bool,
}

/// Curated provider preset for guided BYOK onboarding.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ByokProviderPreset {
    pub id: String,
    pub channel: ByokChannel,
    pub category: ByokProviderCategory,
    pub wire_protocol: ByokWireProtocol,
    pub auth_scheme: ByokAuthScheme,
    pub name: String,
    pub description: String,
    pub base_url: String,
    pub default_model: String,
    pub recommended_models: Vec<String>,
    pub default_image_model: String,
    pub default_luna_model: String,
    pub key_placeholder: String,
    pub key_prefix_hint: Option<String>,
    pub docs_url: String,
    pub models_url: String,
    pub requires_api_key: bool,
    pub supports_responses_api: bool,
    pub recommended: bool,
}

/// Active studio capabilities unlocked by local ML and the current BYOK setup.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ByokCapabilities {
    pub local_ml_ready: bool,
    pub image_generation_ready: bool,
    pub luna_director_ready: bool,
    pub semantic_vision_ready: bool,
}

/// Returns curated provider presets specifically for Image Generation BYOK (`/api/micro/byok/image`).
pub fn builtin_image_byok_presets() -> Vec<ByokProviderPreset> {
    vec![
        ByokProviderPreset {
            id: "openai".to_string(),
            channel: ByokChannel::Image,
            category: ByokProviderCategory::Cloud,
            wire_protocol: ByokWireProtocol::OpenAiImages,
            auth_scheme: ByokAuthScheme::Bearer,
            name: "OpenAI Images".to_string(),
            description: "Sunburst and GPT Image 2 native generation.".to_string(),
            base_url: "https://api.openai.com/v1".to_string(),
            default_model: SUNBURST_MODEL_ID.to_string(),
            recommended_models: vec![SUNBURST_MODEL_ID.to_string(), "gpt-image-2".to_string()],
            default_image_model: SUNBURST_MODEL_ID.to_string(),
            default_luna_model: LUNA_MODEL_ID.to_string(),
            key_placeholder: "sk-proj-...".to_string(),
            key_prefix_hint: Some("sk-".to_string()),
            docs_url: "https://platform.openai.com/api-keys".to_string(),
            models_url: "https://platform.openai.com/docs/guides/image-generation".to_string(),
            requires_api_key: true,
            supports_responses_api: true,
            recommended: true,
        },
        ByokProviderPreset {
            id: "gemini".to_string(),
            channel: ByokChannel::Image,
            category: ByokProviderCategory::Cloud,
            wire_protocol: ByokWireProtocol::GeminiOpenAi,
            auth_scheme: ByokAuthScheme::Bearer,
            name: "Google · Nano Banana 3".to_string(),
            description: "Nano Banana 3 native image generation & layered editing.".to_string(),
            base_url: "https://generativelanguage.googleapis.com/v1beta/openai".to_string(),
            default_model: "gemini-nano-banana-3".to_string(),
            recommended_models: vec!["gemini-nano-banana-3".to_string()],
            default_image_model: "gemini-nano-banana-3".to_string(),
            default_luna_model: "gemini-4-neon".to_string(),
            key_placeholder: "AIzaSy...".to_string(),
            key_prefix_hint: Some("AIza".to_string()),
            docs_url: "https://aistudio.google.com/apikey".to_string(),
            models_url: "https://ai.google.dev/gemini-api/docs/image-generation".to_string(),
            requires_api_key: true,
            supports_responses_api: false,
            recommended: false,
        },
        ByokProviderPreset {
            id: "bfl".to_string(),
            channel: ByokChannel::Image,
            category: ByokProviderCategory::Cloud,
            wire_protocol: ByokWireProtocol::BflFlux,
            auth_scheme: ByokAuthScheme::BflXKey,
            name: "Black Forest Labs · FLUX 3".to_string(),
            description: "FLUX 3.1, FLUX 3, and FLUX.2 Pro via native x-key.".to_string(),
            base_url: "https://api.bfl.ai/v1".to_string(),
            default_model: "flux-3.1-image".to_string(),
            recommended_models: vec![
                "flux-3.1-image".to_string(),
                "flux-3-image".to_string(),
                "flux-2-pro".to_string(),
            ],
            default_image_model: "flux-3.1-image".to_string(),
            default_luna_model: LUNA_MODEL_ID.to_string(),
            key_placeholder: "bfl_... (x-key)".to_string(),
            key_prefix_hint: None,
            docs_url: "https://dashboard.bfl.ai/keys".to_string(),
            models_url: "https://docs.bfl.ai".to_string(),
            requires_api_key: true,
            supports_responses_api: false,
            recommended: false,
        },
        ByokProviderPreset {
            id: "fal".to_string(),
            channel: ByokChannel::Image,
            category: ByokProviderCategory::Cloud,
            wire_protocol: ByokWireProtocol::FalRun,
            auth_scheme: ByokAuthScheme::FalKey,
            name: "fal.ai".to_string(),
            description: "Low-latency FLUX.2 Pro and Nano Banana Pro endpoints.".to_string(),
            base_url: "https://fal.run".to_string(),
            default_model: "fal-ai/flux-2-pro".to_string(),
            recommended_models: vec![
                "fal-ai/flux-2-pro".to_string(),
                "fal-ai/nano-banana-pro".to_string(),
                "fal-ai/flux-2-flex".to_string(),
            ],
            default_image_model: "fal-ai/flux-2-pro".to_string(),
            default_luna_model: LUNA_MODEL_ID.to_string(),
            key_placeholder: "key_id:key_secret".to_string(),
            key_prefix_hint: None,
            docs_url: "https://fal.ai/dashboard/keys".to_string(),
            models_url: "https://fal.ai/models?categories=text-to-image".to_string(),
            requires_api_key: true,
            supports_responses_api: false,
            recommended: false,
        },
        ByokProviderPreset {
            id: "replicate".to_string(),
            channel: ByokChannel::Image,
            category: ByokProviderCategory::Cloud,
            wire_protocol: ByokWireProtocol::ReplicatePredictions,
            auth_scheme: ByokAuthScheme::Bearer,
            name: "Replicate".to_string(),
            description: "FLUX.2 Pro, Ideogram v3, and SD 3.5 via Predictions API.".to_string(),
            base_url: "https://api.replicate.com/v1".to_string(),
            default_model: "black-forest-labs/flux-2-pro".to_string(),
            recommended_models: vec![
                "black-forest-labs/flux-2-pro".to_string(),
                "ideogram-ai/ideogram-v3-quality".to_string(),
                "stability-ai/stable-diffusion-3.5-large".to_string(),
            ],
            default_image_model: "black-forest-labs/flux-2-pro".to_string(),
            default_luna_model: LUNA_MODEL_ID.to_string(),
            key_placeholder: "r8_...".to_string(),
            key_prefix_hint: Some("r8_".to_string()),
            docs_url: "https://replicate.com/account/api-tokens".to_string(),
            models_url: "https://replicate.com/collections/text-to-image".to_string(),
            requires_api_key: true,
            supports_responses_api: false,
            recommended: false,
        },
        ByokProviderPreset {
            id: "ideogram".to_string(),
            channel: ByokChannel::Image,
            category: ByokProviderCategory::Cloud,
            wire_protocol: ByokWireProtocol::IdeogramV3,
            auth_scheme: ByokAuthScheme::IdeogramApiKey,
            name: "Ideogram v3".to_string(),
            description: "Precision typography and graphic design via native Api-Key.".to_string(),
            base_url: "https://api.ideogram.ai".to_string(),
            default_model: "ideogram-v3-quality".to_string(),
            recommended_models: vec![
                "ideogram-v3-quality".to_string(),
                "ideogram-v3-balanced".to_string(),
                "ideogram-v3-turbo".to_string(),
            ],
            default_image_model: "ideogram-v3-quality".to_string(),
            default_luna_model: LUNA_MODEL_ID.to_string(),
            key_placeholder: "Paste Ideogram Api-Key".to_string(),
            key_prefix_hint: None,
            docs_url: "https://ideogram.ai/manage-api".to_string(),
            models_url: "https://developer.ideogram.ai/api-reference/api-reference/generate-v3"
                .to_string(),
            requires_api_key: true,
            supports_responses_api: false,
            recommended: false,
        },
        ByokProviderPreset {
            id: "stability".to_string(),
            channel: ByokChannel::Image,
            category: ByokProviderCategory::Cloud,
            wire_protocol: ByokWireProtocol::StabilityV2Beta,
            auth_scheme: ByokAuthScheme::Bearer,
            name: "Stability AI".to_string(),
            description: "Stable Image Ultra, Core, and SD 3.5 Large via v2beta.".to_string(),
            base_url: "https://api.stability.ai".to_string(),
            default_model: "stable-image-ultra".to_string(),
            recommended_models: vec![
                "stable-image-ultra".to_string(),
                "stable-image-core".to_string(),
                "sd3.5-large".to_string(),
            ],
            default_image_model: "stable-image-ultra".to_string(),
            default_luna_model: LUNA_MODEL_ID.to_string(),
            key_placeholder: "sk-...".to_string(),
            key_prefix_hint: Some("sk-".to_string()),
            docs_url: "https://platform.stability.ai/account/keys".to_string(),
            models_url: "https://platform.stability.ai/docs/api-reference".to_string(),
            requires_api_key: true,
            supports_responses_api: false,
            recommended: false,
        },
        ByokProviderPreset {
            id: "xai".to_string(),
            channel: ByokChannel::Image,
            category: ByokProviderCategory::Cloud,
            wire_protocol: ByokWireProtocol::OpenAiImages,
            auth_scheme: ByokAuthScheme::Bearer,
            name: "xAI Grok Imagine".to_string(),
            description: "Grok Imagine 2.0 native image generation via xAI.".to_string(),
            base_url: "https://api.x.ai/v1".to_string(),
            default_model: "grok-imagine-image-2.0".to_string(),
            recommended_models: vec![
                "grok-imagine-image-2.0".to_string(),
                "grok-imagine-image".to_string(),
            ],
            default_image_model: "grok-imagine-image-2.0".to_string(),
            default_luna_model: "grok-4.7".to_string(),
            key_placeholder: "xai-...".to_string(),
            key_prefix_hint: Some("xai-".to_string()),
            docs_url: "https://console.x.ai".to_string(),
            models_url: "https://docs.x.ai/docs/models".to_string(),
            requires_api_key: true,
            supports_responses_api: false,
            recommended: false,
        },
        ByokProviderPreset {
            id: "together".to_string(),
            channel: ByokChannel::Image,
            category: ByokProviderCategory::Cloud,
            wire_protocol: ByokWireProtocol::OpenAiImages,
            auth_scheme: ByokAuthScheme::Bearer,
            name: "Together AI Images".to_string(),
            description: "Fast FLUX.2 Pro, Max, and Dev image inference.".to_string(),
            base_url: "https://api.together.xyz/v1".to_string(),
            default_model: "black-forest-labs/FLUX.2-pro".to_string(),
            recommended_models: vec![
                "black-forest-labs/FLUX.2-pro".to_string(),
                "black-forest-labs/FLUX.2-max".to_string(),
                "black-forest-labs/FLUX.2-dev".to_string(),
            ],
            default_image_model: "black-forest-labs/FLUX.2-pro".to_string(),
            default_luna_model: "meta-llama/Llama-4-Maverick-17B-128E-Instruct".to_string(),
            key_placeholder: "Paste Together API key".to_string(),
            key_prefix_hint: None,
            docs_url: "https://api.together.xyz/settings/api-keys".to_string(),
            models_url: "https://api.together.xyz/models".to_string(),
            requires_api_key: true,
            supports_responses_api: false,
            recommended: false,
        },
        ByokProviderPreset {
            id: "openrouter".to_string(),
            channel: ByokChannel::Image,
            category: ByokProviderCategory::Gateway,
            wire_protocol: ByokWireProtocol::OpenAiImages,
            auth_scheme: ByokAuthScheme::Bearer,
            name: "OpenRouter Images".to_string(),
            description: "Route GPT Image 2 and FLUX.2 Pro with one key.".to_string(),
            base_url: "https://openrouter.ai/api/v1".to_string(),
            default_model: "openai/gpt-image-2".to_string(),
            recommended_models: vec![
                "openai/gpt-image-2".to_string(),
                "black-forest-labs/flux.2-pro".to_string(),
            ],
            default_image_model: "openai/gpt-image-2".to_string(),
            default_luna_model: "openai/gpt-6-luna".to_string(),
            key_placeholder: "sk-or-v1-...".to_string(),
            key_prefix_hint: Some("sk-or-".to_string()),
            docs_url: "https://openrouter.ai/keys".to_string(),
            models_url: "https://openrouter.ai/models?output_modalities=image".to_string(),
            requires_api_key: true,
            supports_responses_api: false,
            recommended: false,
        },
        ByokProviderPreset {
            id: "litellm".to_string(),
            channel: ByokChannel::Image,
            category: ByokProviderCategory::Local,
            wire_protocol: ByokWireProtocol::OpenAiImages,
            auth_scheme: ByokAuthScheme::Bearer,
            name: "Local / LiteLLM Proxy".to_string(),
            description: "Self-hosted LiteLLM or FLUX.2 local image proxy.".to_string(),
            base_url: "http://localhost:4000/v1".to_string(),
            default_model: SUNBURST_MODEL_ID.to_string(),
            recommended_models: vec![SUNBURST_MODEL_ID.to_string(), "flux-2-dev".to_string()],
            default_image_model: SUNBURST_MODEL_ID.to_string(),
            default_luna_model: LUNA_MODEL_ID.to_string(),
            key_placeholder: "sk-local-... (optional)".to_string(),
            key_prefix_hint: None,
            docs_url: "https://docs.litellm.ai/docs/image_generation".to_string(),
            models_url: "https://docs.litellm.ai/docs/image_generation".to_string(),
            requires_api_key: false,
            supports_responses_api: true,
            recommended: false,
        },
        ByokProviderPreset {
            id: "custom".to_string(),
            channel: ByokChannel::Image,
            category: ByokProviderCategory::Gateway,
            wire_protocol: ByokWireProtocol::OpenAiImages,
            auth_scheme: ByokAuthScheme::Bearer,
            name: "Custom Image Endpoint".to_string(),
            description: "Any OpenAI-compatible /images/generations URL.".to_string(),
            base_url: "https://api.openai.com/v1".to_string(),
            default_model: SUNBURST_MODEL_ID.to_string(),
            recommended_models: vec![SUNBURST_MODEL_ID.to_string(), "gpt-image-2".to_string()],
            default_image_model: SUNBURST_MODEL_ID.to_string(),
            default_luna_model: LUNA_MODEL_ID.to_string(),
            key_placeholder: "Paste image provider API key".to_string(),
            key_prefix_hint: None,
            docs_url: "https://platform.openai.com/docs/api-reference/images".to_string(),
            models_url: "https://platform.openai.com/docs/api-reference/images".to_string(),
            requires_api_key: true,
            supports_responses_api: true,
            recommended: false,
        },
    ]
}

/// Returns curated provider presets specifically for AI Text Generation BYOK (`/api/micro/byok/text`).
pub fn builtin_text_byok_presets() -> Vec<ByokProviderPreset> {
    vec![
        ByokProviderPreset {
            id: "openai".to_string(),
            channel: ByokChannel::Text,
            category: ByokProviderCategory::Cloud,
            wire_protocol: ByokWireProtocol::OpenAiResponses,
            auth_scheme: ByokAuthScheme::Bearer,
            name: "OpenAI GPT-6 & Luna".to_string(),
            description: "GPT-6 Luna, 6.2 Astra & Sol reasoning and art direction.".to_string(),
            base_url: "https://api.openai.com/v1".to_string(),
            default_model: LUNA_MODEL_ID.to_string(),
            recommended_models: vec![
                LUNA_MODEL_ID.to_string(),
                "gpt-6.2-astra".to_string(),
                "gpt-6.2-sol".to_string(),
            ],
            default_image_model: SUNBURST_MODEL_ID.to_string(),
            default_luna_model: LUNA_MODEL_ID.to_string(),
            key_placeholder: "sk-proj-...".to_string(),
            key_prefix_hint: Some("sk-".to_string()),
            docs_url: "https://platform.openai.com/api-keys".to_string(),
            models_url: "https://platform.openai.com/docs/models".to_string(),
            requires_api_key: true,
            supports_responses_api: true,
            recommended: true,
        },
        ByokProviderPreset {
            id: "anthropic".to_string(),
            channel: ByokChannel::Text,
            category: ByokProviderCategory::Cloud,
            wire_protocol: ByokWireProtocol::AnthropicMessages,
            auth_scheme: ByokAuthScheme::AnthropicApiKey,
            name: "Anthropic Claude 5.5".to_string(),
            description: "Claude 5.5 Sonnet, Opus, Haiku & Fable 5.2 via x-api-key.".to_string(),
            base_url: "https://api.anthropic.com/v1".to_string(),
            default_model: "claude-sonnet-5-5".to_string(),
            recommended_models: vec![
                "claude-sonnet-5-5".to_string(),
                "claude-opus-5-5".to_string(),
                "claude-haiku-5-5".to_string(),
                "claude-fable-5-2".to_string(),
            ],
            default_image_model: SUNBURST_MODEL_ID.to_string(),
            default_luna_model: "claude-sonnet-5-5".to_string(),
            key_placeholder: "sk-ant-api03-...".to_string(),
            key_prefix_hint: Some("sk-ant-".to_string()),
            docs_url: "https://console.anthropic.com/settings/keys".to_string(),
            models_url: "https://docs.anthropic.com/en/docs/about-claude/models".to_string(),
            requires_api_key: true,
            supports_responses_api: false,
            recommended: false,
        },
        ByokProviderPreset {
            id: "gemini".to_string(),
            channel: ByokChannel::Text,
            category: ByokProviderCategory::Cloud,
            wire_protocol: ByokWireProtocol::GeminiOpenAi,
            auth_scheme: ByokAuthScheme::Bearer,
            name: "Google Gemini 4".to_string(),
            description: "Gemini 4 Neon, Carbon, Hydrogen & Argon via AI Studio.".to_string(),
            base_url: "https://generativelanguage.googleapis.com/v1beta/openai".to_string(),
            default_model: "gemini-4-neon".to_string(),
            recommended_models: vec![
                "gemini-4-neon".to_string(),
                "gemini-4-carbon".to_string(),
                "gemini-4-hydrogen".to_string(),
                "gemini-4-argon".to_string(),
            ],
            default_image_model: "gemini-nano-banana-3".to_string(),
            default_luna_model: "gemini-4-neon".to_string(),
            key_placeholder: "AIzaSy...".to_string(),
            key_prefix_hint: Some("AIza".to_string()),
            docs_url: "https://aistudio.google.com/apikey".to_string(),
            models_url: "https://ai.google.dev/gemini-api/docs/models".to_string(),
            requires_api_key: true,
            supports_responses_api: false,
            recommended: false,
        },
        ByokProviderPreset {
            id: "openrouter".to_string(),
            channel: ByokChannel::Text,
            category: ByokProviderCategory::Gateway,
            wire_protocol: ByokWireProtocol::OpenAiChat,
            auth_scheme: ByokAuthScheme::Bearer,
            name: "OpenRouter Text AI".to_string(),
            description: "GPT-6, Claude 5.5, and Gemini 4 via one OpenRouter key.".to_string(),
            base_url: "https://openrouter.ai/api/v1".to_string(),
            default_model: "openai/gpt-6-luna".to_string(),
            recommended_models: vec![
                "openai/gpt-6-luna".to_string(),
                "anthropic/claude-opus-5.5".to_string(),
                "google/gemini-4-neon".to_string(),
                "openai/gpt-6.2-astra".to_string(),
            ],
            default_image_model: "openai/gpt-image-2".to_string(),
            default_luna_model: "openai/gpt-6-luna".to_string(),
            key_placeholder: "sk-or-v1-...".to_string(),
            key_prefix_hint: Some("sk-or-".to_string()),
            docs_url: "https://openrouter.ai/keys".to_string(),
            models_url: "https://openrouter.ai/models?output_modalities=text".to_string(),
            requires_api_key: true,
            supports_responses_api: false,
            recommended: false,
        },
        ByokProviderPreset {
            id: "groq".to_string(),
            channel: ByokChannel::Text,
            category: ByokProviderCategory::Cloud,
            wire_protocol: ByokWireProtocol::OpenAiChat,
            auth_scheme: ByokAuthScheme::Bearer,
            name: "Groq LPU".to_string(),
            description: "Ultra-fast GPT-OSS 120B, Qwen 3.8, and Llama on LPU.".to_string(),
            base_url: "https://api.groq.com/openai/v1".to_string(),
            default_model: "openai/gpt-oss-120b".to_string(),
            recommended_models: vec![
                "openai/gpt-oss-120b".to_string(),
                "qwen/qwen3.8-27b".to_string(),
                "openai/gpt-oss-20b".to_string(),
            ],
            default_image_model: SUNBURST_MODEL_ID.to_string(),
            default_luna_model: "openai/gpt-oss-120b".to_string(),
            key_placeholder: "gsk_...".to_string(),
            key_prefix_hint: Some("gsk_".to_string()),
            docs_url: "https://console.groq.com/keys".to_string(),
            models_url: "https://console.groq.com/docs/models".to_string(),
            requires_api_key: true,
            supports_responses_api: false,
            recommended: false,
        },
        ByokProviderPreset {
            id: "xai".to_string(),
            channel: ByokChannel::Text,
            category: ByokProviderCategory::Cloud,
            wire_protocol: ByokWireProtocol::OpenAiChat,
            auth_scheme: ByokAuthScheme::Bearer,
            name: "xAI Grok 4".to_string(),
            description: "Grok 4.7 frontier and 4.20 reasoning via xAI API.".to_string(),
            base_url: "https://api.x.ai/v1".to_string(),
            default_model: "grok-4.7".to_string(),
            recommended_models: vec!["grok-4.7".to_string(), "grok-4.20-reasoning".to_string()],
            default_image_model: "grok-imagine-image-2.0".to_string(),
            default_luna_model: "grok-4.7".to_string(),
            key_placeholder: "xai-...".to_string(),
            key_prefix_hint: Some("xai-".to_string()),
            docs_url: "https://console.x.ai".to_string(),
            models_url: "https://docs.x.ai/docs/models".to_string(),
            requires_api_key: true,
            supports_responses_api: false,
            recommended: false,
        },
        ByokProviderPreset {
            id: "together".to_string(),
            channel: ByokChannel::Text,
            category: ByokProviderCategory::Cloud,
            wire_protocol: ByokWireProtocol::OpenAiChat,
            auth_scheme: ByokAuthScheme::Bearer,
            name: "Together AI Text".to_string(),
            description: "Open-weights Llama 4 Maverick/Scout and Qwen 3 inference.".to_string(),
            base_url: "https://api.together.xyz/v1".to_string(),
            default_model: "meta-llama/Llama-4-Maverick-17B-128E-Instruct".to_string(),
            recommended_models: vec![
                "meta-llama/Llama-4-Maverick-17B-128E-Instruct".to_string(),
                "meta-llama/Llama-4-Scout-17B-16E-Instruct".to_string(),
                "Qwen/Qwen3-235B-A22B-Instruct-2507-tput".to_string(),
            ],
            default_image_model: "black-forest-labs/FLUX.2-pro".to_string(),
            default_luna_model: "meta-llama/Llama-4-Maverick-17B-128E-Instruct".to_string(),
            key_placeholder: "Paste Together API key".to_string(),
            key_prefix_hint: None,
            docs_url: "https://api.together.xyz/settings/api-keys".to_string(),
            models_url: "https://api.together.xyz/models".to_string(),
            requires_api_key: true,
            supports_responses_api: false,
            recommended: false,
        },
        ByokProviderPreset {
            id: "deepseek".to_string(),
            channel: ByokChannel::Text,
            category: ByokProviderCategory::Cloud,
            wire_protocol: ByokWireProtocol::OpenAiChat,
            auth_scheme: ByokAuthScheme::Bearer,
            name: "DeepSeek V4".to_string(),
            description: "DeepSeek Flash and V4 Pro frontier reasoning & prompting.".to_string(),
            base_url: "https://api.deepseek.com/v1".to_string(),
            default_model: "deepseek-flash".to_string(),
            recommended_models: vec!["deepseek-flash".to_string(), "deepseek-v4-pro".to_string()],
            default_image_model: SUNBURST_MODEL_ID.to_string(),
            default_luna_model: "deepseek-flash".to_string(),
            key_placeholder: "sk-...".to_string(),
            key_prefix_hint: Some("sk-".to_string()),
            docs_url: "https://platform.deepseek.com/api_keys".to_string(),
            models_url: "https://api-docs.deepseek.com".to_string(),
            requires_api_key: true,
            supports_responses_api: false,
            recommended: false,
        },
        ByokProviderPreset {
            id: "mistral".to_string(),
            channel: ByokChannel::Text,
            category: ByokProviderCategory::Cloud,
            wire_protocol: ByokWireProtocol::OpenAiChat,
            auth_scheme: ByokAuthScheme::Bearer,
            name: "Mistral AI 4".to_string(),
            description: "Mistral Large 4, Small 4, and Magistral Medium reasoning.".to_string(),
            base_url: "https://api.mistral.ai/v1".to_string(),
            default_model: "mistral-large-4".to_string(),
            recommended_models: vec![
                "mistral-large-4".to_string(),
                "mistral-small-4".to_string(),
                "magistral-medium".to_string(),
            ],
            default_image_model: SUNBURST_MODEL_ID.to_string(),
            default_luna_model: "mistral-large-4".to_string(),
            key_placeholder: "Paste Mistral API key".to_string(),
            key_prefix_hint: None,
            docs_url: "https://console.mistral.ai/api-keys".to_string(),
            models_url: "https://docs.mistral.ai/getting-started/models".to_string(),
            requires_api_key: true,
            supports_responses_api: false,
            recommended: false,
        },
        ByokProviderPreset {
            id: "cohere".to_string(),
            channel: ByokChannel::Text,
            category: ByokProviderCategory::Cloud,
            wire_protocol: ByokWireProtocol::OpenAiChat,
            auth_scheme: ByokAuthScheme::Bearer,
            name: "Cohere Command A".to_string(),
            description: "Command A Plus, Reasoning, and Vision via Compatibility API.".to_string(),
            base_url: "https://api.cohere.ai/compatibility/v1".to_string(),
            default_model: "command-a-plus-05-2026".to_string(),
            recommended_models: vec![
                "command-a-plus-05-2026".to_string(),
                "command-a-reasoning-08-2025".to_string(),
                "command-a-vision-07-2025".to_string(),
            ],
            default_image_model: SUNBURST_MODEL_ID.to_string(),
            default_luna_model: "command-a-plus-05-2026".to_string(),
            key_placeholder: "Paste Cohere API key".to_string(),
            key_prefix_hint: None,
            docs_url: "https://dashboard.cohere.com/api-keys".to_string(),
            models_url: "https://docs.cohere.com/docs/models".to_string(),
            requires_api_key: true,
            supports_responses_api: false,
            recommended: false,
        },
        ByokProviderPreset {
            id: "cerebras".to_string(),
            channel: ByokChannel::Text,
            category: ByokProviderCategory::Cloud,
            wire_protocol: ByokWireProtocol::OpenAiChat,
            auth_scheme: ByokAuthScheme::Bearer,
            name: "Cerebras Wafer-Scale".to_string(),
            description: "Sub-second GPT-OSS 120B, Qwen 3.8, and Gemma 4 inference.".to_string(),
            base_url: "https://api.cerebras.ai/v1".to_string(),
            default_model: "gpt-oss-120b".to_string(),
            recommended_models: vec![
                "gpt-oss-120b".to_string(),
                "qwen-3.8-27b".to_string(),
                "gemma-4-31b".to_string(),
            ],
            default_image_model: SUNBURST_MODEL_ID.to_string(),
            default_luna_model: "gpt-oss-120b".to_string(),
            key_placeholder: "csk-...".to_string(),
            key_prefix_hint: Some("csk-".to_string()),
            docs_url: "https://cloud.cerebras.ai".to_string(),
            models_url: "https://inference-docs.cerebras.ai/models/overview".to_string(),
            requires_api_key: true,
            supports_responses_api: false,
            recommended: false,
        },
        ByokProviderPreset {
            id: "fireworks".to_string(),
            channel: ByokChannel::Text,
            category: ByokProviderCategory::Cloud,
            wire_protocol: ByokWireProtocol::OpenAiChat,
            auth_scheme: ByokAuthScheme::Bearer,
            name: "Fireworks AI".to_string(),
            description: "Serverless DeepSeek V4.1 Flash, Kimi K3.1 Pro, and Qwen 4 Max."
                .to_string(),
            base_url: "https://api.fireworks.ai/inference/v1".to_string(),
            default_model: "deepseek-ai/DeepSeek-V4.1-Flash".to_string(),
            recommended_models: vec![
                "deepseek-ai/DeepSeek-V4.1-Flash".to_string(),
                "moonshotai/Kimi-K3.1-Pro".to_string(),
                "Qwen4-Max".to_string(),
            ],
            default_image_model: SUNBURST_MODEL_ID.to_string(),
            default_luna_model: "deepseek-ai/DeepSeek-V4.1-Flash".to_string(),
            key_placeholder: "fw_...".to_string(),
            key_prefix_hint: Some("fw_".to_string()),
            docs_url: "https://fireworks.ai/account/api-keys".to_string(),
            models_url: "https://fireworks.ai/models".to_string(),
            requires_api_key: true,
            supports_responses_api: false,
            recommended: false,
        },
        ByokProviderPreset {
            id: "ollama".to_string(),
            channel: ByokChannel::Text,
            category: ByokProviderCategory::Local,
            wire_protocol: ByokWireProtocol::OpenAiChat,
            auth_scheme: ByokAuthScheme::Bearer,
            name: "Local Ollama / LiteLLM".to_string(),
            description: "Self-hosted Gemma 4, Qwen 3.8, or local LiteLLM server.".to_string(),
            base_url: "http://localhost:11434/v1".to_string(),
            default_model: "gemma4".to_string(),
            recommended_models: vec![
                "gemma4".to_string(),
                "qwen3.8:27b-q4_K_M".to_string(),
                "qwen3".to_string(),
            ],
            default_image_model: SUNBURST_MODEL_ID.to_string(),
            default_luna_model: "gemma4".to_string(),
            key_placeholder: "ollama (optional)".to_string(),
            key_prefix_hint: None,
            docs_url: "https://ollama.com/library".to_string(),
            models_url: "https://ollama.com/library".to_string(),
            requires_api_key: false,
            supports_responses_api: false,
            recommended: false,
        },
        ByokProviderPreset {
            id: "custom".to_string(),
            channel: ByokChannel::Text,
            category: ByokProviderCategory::Gateway,
            wire_protocol: ByokWireProtocol::OpenAiChat,
            auth_scheme: ByokAuthScheme::Bearer,
            name: "Custom Text Endpoint".to_string(),
            description: "Any OpenAI-compatible text or reasoning API URL.".to_string(),
            base_url: "https://api.openai.com/v1".to_string(),
            default_model: LUNA_MODEL_ID.to_string(),
            recommended_models: vec![LUNA_MODEL_ID.to_string(), "gpt-6.2-astra".to_string()],
            default_image_model: SUNBURST_MODEL_ID.to_string(),
            default_luna_model: LUNA_MODEL_ID.to_string(),
            key_placeholder: "Paste text AI provider API key".to_string(),
            key_prefix_hint: None,
            docs_url: "https://platform.openai.com/docs/api-reference/chat".to_string(),
            models_url: "https://platform.openai.com/docs/api-reference/chat".to_string(),
            requires_api_key: true,
            supports_responses_api: true,
            recommended: false,
        },
    ]
}

/// Returns curated provider presets for a specific BYOK modality channel.
pub fn builtin_byok_presets_for_channel(channel: ByokChannel) -> Vec<ByokProviderPreset> {
    match channel {
        ByokChannel::Image => builtin_image_byok_presets(),
        ByokChannel::Text => builtin_text_byok_presets(),
    }
}

/// Backwards-compatible alias returning the built-in image BYOK presets.
pub fn builtin_byok_presets() -> Vec<ByokProviderPreset> {
    builtin_image_byok_presets()
}

/// Infers the most likely BYOK provider preset ID from a base URL and modality channel.
pub fn infer_provider_id_from_url_for_channel(base_url: &str, channel: ByokChannel) -> String {
    let lower = base_url.trim().to_ascii_lowercase();
    if lower.contains("api.openai.com") {
        "openai".to_string()
    } else if lower.contains("api.anthropic.com") {
        "anthropic".to_string()
    } else if lower.contains("generativelanguage.googleapis.com") {
        "gemini".to_string()
    } else if lower.contains("openrouter.ai") {
        "openrouter".to_string()
    } else if lower.contains("api.bfl.ai") || lower.contains("bfl.ml") {
        "bfl".to_string()
    } else if lower.contains("fal.run") || lower.contains("fal.ai") {
        "fal".to_string()
    } else if lower.contains("api.groq.com") {
        "groq".to_string()
    } else if lower.contains("api.x.ai") {
        "xai".to_string()
    } else if lower.contains("api.together.xyz") {
        "together".to_string()
    } else if lower.contains("api.replicate.com") {
        "replicate".to_string()
    } else if lower.contains("api.ideogram.ai") {
        "ideogram".to_string()
    } else if lower.contains("api.stability.ai") {
        "stability".to_string()
    } else if lower.contains("api.deepseek.com") {
        "deepseek".to_string()
    } else if lower.contains("api.mistral.ai") {
        "mistral".to_string()
    } else if lower.contains("api.cohere.ai") || lower.contains("api.cohere.com") {
        "cohere".to_string()
    } else if lower.contains("api.cerebras.ai") {
        "cerebras".to_string()
    } else if lower.contains("api.fireworks.ai") {
        "fireworks".to_string()
    } else if lower.contains("localhost") || lower.contains("127.0.0.1") || lower.contains("::1") {
        match channel {
            ByokChannel::Image => "litellm".to_string(),
            ByokChannel::Text => "ollama".to_string(),
        }
    } else {
        "custom".to_string()
    }
}

/// Infers the most likely BYOK provider preset ID from a base URL (defaults to image channel).
pub fn infer_provider_id_from_url(base_url: &str) -> String {
    infer_provider_id_from_url_for_channel(base_url, ByokChannel::Image)
}

/// Validates and normalizes an OpenAI-compatible base URL.
pub fn validate_byok_base_url(raw: &str) -> Result<String, FabricError> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return Err(FabricError::BadRequest(
            "API base URL must not be empty".to_string(),
        ));
    }
    if trimmed.len() > 512 {
        return Err(FabricError::BadRequest(
            "API base URL is too long (max 512 characters)".to_string(),
        ));
    }
    if trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(FabricError::BadRequest(
            "API base URL must not contain whitespace or control characters".to_string(),
        ));
    }
    let after_scheme = if let Some(rest) = trimmed.strip_prefix("https://") {
        rest
    } else if let Some(rest) = trimmed.strip_prefix("http://") {
        rest
    } else {
        return Err(FabricError::BadRequest(
            "API base URL must start with https:// or http://".to_string(),
        ));
    };
    let host_part = after_scheme.split('/').next().unwrap_or("");
    if host_part.is_empty() || host_part.starts_with(':') || host_part.starts_with('.') {
        return Err(FabricError::BadRequest(
            "API base URL must include a valid host (for example https://api.openai.com/v1)"
                .to_string(),
        ));
    }
    Ok(trimmed.to_string())
}

/// Validates and trims a BYOK API key before storing or probing it.
pub fn validate_byok_api_key(raw: &str) -> Result<String, FabricError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(FabricError::BadRequest(
            "API key must not be empty".to_string(),
        ));
    }
    if trimmed.len() < 4 || trimmed.len() > 512 {
        return Err(FabricError::BadRequest(
            "API key length looks invalid (expected between 4 and 512 characters)".to_string(),
        ));
    }
    if trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(FabricError::BadRequest(
            "API key must not contain spaces or line breaks".to_string(),
        ));
    }
    Ok(trimmed.to_string())
}

/// Validates a BYOK model identifier (image model or Luna reasoning model).
pub fn validate_byok_model_id(raw: &str, field: &str) -> Result<String, FabricError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 128 {
        return Err(FabricError::BadRequest(format!(
            "{field} must be between 1 and 128 characters"
        )));
    }
    if trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(FabricError::BadRequest(format!(
            "{field} must not contain whitespace or control characters"
        )));
    }
    Ok(trimmed.to_string())
}

/// Normalizes a provider preset ID to a known provider slug or `"custom"`.
pub fn normalize_byok_provider_id(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "openai" => "openai".to_string(),
        "anthropic" | "claude" => "anthropic".to_string(),
        "gemini" | "google" | "imagen" => "gemini".to_string(),
        "openrouter" => "openrouter".to_string(),
        "bfl" | "flux" | "black-forest-labs" => "bfl".to_string(),
        "fal" | "fal-ai" | "fal.ai" => "fal".to_string(),
        "groq" => "groq".to_string(),
        "xai" | "grok" => "xai".to_string(),
        "together" | "together-ai" => "together".to_string(),
        "replicate" => "replicate".to_string(),
        "ideogram" | "ideogram-v3" => "ideogram".to_string(),
        "stability" | "stability-ai" | "sd3" | "stable-diffusion" => "stability".to_string(),
        "deepseek" | "deepseek-v4" => "deepseek".to_string(),
        "mistral" | "mistral-ai" => "mistral".to_string(),
        "cohere" | "command-a" => "cohere".to_string(),
        "cerebras" => "cerebras".to_string(),
        "fireworks" | "fireworks-ai" => "fireworks".to_string(),
        "litellm" | "local" => "litellm".to_string(),
        "ollama" => "ollama".to_string(),
        _ => "custom".to_string(),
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

    #[test]
    fn byok_validation_normalizes_valid_inputs_and_rejects_malformed() {
        assert_eq!(
            validate_byok_base_url("  https://api.openai.com/v1/  ").unwrap(),
            "https://api.openai.com/v1"
        );
        assert_eq!(
            validate_byok_base_url("http://localhost:4000/v1/").unwrap(),
            "http://localhost:4000/v1"
        );
        assert!(validate_byok_base_url("ftp://example.com").is_err());
        assert!(validate_byok_base_url("https://").is_err());
        assert!(validate_byok_base_url("https://api.openai.com/v1 bad").is_err());

        assert_eq!(
            validate_byok_api_key("  sk-proj-12345678  ").unwrap(),
            "sk-proj-12345678"
        );
        assert!(validate_byok_api_key("abc").is_err());
        assert!(validate_byok_api_key("sk-key with spaces").is_err());

        assert_eq!(
            validate_byok_model_id(" gpt-image-2.6-sunburst ", "model").unwrap(),
            "gpt-image-2.6-sunburst"
        );
        assert!(validate_byok_model_id("", "model").is_err());
        assert!(validate_byok_model_id("bad model id", "model").is_err());

        assert_eq!(
            infer_provider_id_from_url("https://api.openai.com/v1"),
            "openai"
        );
        assert_eq!(
            infer_provider_id_from_url("https://openrouter.ai/api/v1"),
            "openrouter"
        );
        assert_eq!(
            infer_provider_id_from_url("http://127.0.0.1:4000/v1"),
            "litellm"
        );
        assert_eq!(
            infer_provider_id_from_url("https://gateway.internal.example/v1"),
            "custom"
        );
        assert_eq!(
            infer_provider_id_from_url("https://api.replicate.com/v1"),
            "replicate"
        );
        assert_eq!(
            infer_provider_id_from_url("https://api.ideogram.ai"),
            "ideogram"
        );
        assert_eq!(
            infer_provider_id_from_url("https://api.stability.ai"),
            "stability"
        );
        assert_eq!(
            infer_provider_id_from_url_for_channel(
                "https://api.deepseek.com/v1",
                ByokChannel::Text
            ),
            "deepseek"
        );
        assert_eq!(
            infer_provider_id_from_url_for_channel("https://api.mistral.ai/v1", ByokChannel::Text),
            "mistral"
        );
        assert_eq!(
            infer_provider_id_from_url_for_channel(
                "https://api.cohere.ai/compatibility/v1",
                ByokChannel::Text
            ),
            "cohere"
        );
        assert_eq!(
            infer_provider_id_from_url_for_channel("https://api.cerebras.ai/v1", ByokChannel::Text),
            "cerebras"
        );
        assert_eq!(
            infer_provider_id_from_url_for_channel(
                "https://api.fireworks.ai/inference/v1",
                ByokChannel::Text
            ),
            "fireworks"
        );
        assert_eq!(normalize_byok_provider_id("stability-ai"), "stability");
        assert_eq!(normalize_byok_provider_id("fireworks-ai"), "fireworks");
        assert!(builtin_byok_presets()
            .iter()
            .any(|p| p.id == "openai" && p.recommended));
        assert_eq!(builtin_image_byok_presets().len(), 12);
        assert_eq!(builtin_text_byok_presets().len(), 14);
    }
}
