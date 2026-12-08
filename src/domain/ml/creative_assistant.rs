// [LAYER: DOMAIN]
//! Shard-trained turn-by-turn Creative Assistant intelligence (0% I/O).
//!
//! Mines visual vocabulary, lighting, framing, atmosphere, and co-occurring
//! descriptors directly from matching `GLXB` shard neighbors (`WeightedInferenceOutput`),
//! classifies multi-turn creative intent, extracts natural-language negations &
//! slash commands, computes turn-by-turn `CompositionDiff` deltas, and synthesizes
//! grounded Creative Director replies and contextual next-step suggestions.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::domain::ml::hybrid_model::CompositionLayers;
use crate::domain::ml::weight_index::{WeightedInferenceCandidate, WeightedInferenceOutput};

/// Canonical Responses API LLM identifier used only when the deterministic
/// escalation gate determines Traditional ML alone is insufficient.
pub const LUNA_MODEL_ID: &str = "gpt-6-luna";

/// Escalation policy governing when repeatable tasks are offloaded to Traditional ML
/// vs escalated to `gpt-6-luna` via `/v1/responses`.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum LunaEscalationPolicy {
    /// Offload repeatable tasks to zero-cost Traditional ML; escalate to `gpt-6-luna`
    /// only for open-ended advisory, complex multi-clause prompts, exploratory corpus gaps,
    /// or explicit `/luna` / `/ask` requests.
    #[default]
    Auto,
    /// Always consult `gpt-6-luna` when an API key is configured.
    Always,
    /// Never invoke `gpt-6-luna`; run 100% local Traditional ML.
    Off,
}

/// Inspectable routing decision produced by `evaluate_luna_escalation`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct EscalationDecision {
    pub should_escalate: bool,
    pub offloaded_to_ml: bool,
    pub reason: String,
}

/// Structured creative direction returned by `gpt-6-luna` (all fields optional except reply).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LunaCreativeAdvice {
    pub assistant_reply: String,
    #[serde(default)]
    pub subject: Option<String>,
    #[serde(default)]
    pub environment: Option<String>,
    #[serde(default)]
    pub lighting_mood: Option<String>,
    #[serde(default)]
    pub style_medium: Option<String>,
    #[serde(default)]
    pub camera_framing: Option<String>,
    #[serde(default)]
    pub refinement_suggestions: Vec<String>,
}

/// Classified user intent for a turn-by-turn creative chat message.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CreativeIntent {
    NewScene,
    RefineComposition,
    StylePivot,
    Variation,
    NegativeConstraint,
    Advisory,
}

impl CreativeIntent {
    pub fn label(&self) -> &'static str {
        match self {
            Self::NewScene => "New Scene",
            Self::RefineComposition => "Refinement",
            Self::StylePivot => "Style Pivot",
            Self::Variation => "Variation",
            Self::NegativeConstraint => "Constraint",
            Self::Advisory => "Creative Advice",
        }
    }
}

/// Single layer change between the previous turn and the current turn.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LayerDelta {
    pub layer: String,
    pub summary: String,
}

/// Parsed inline directives extracted from the user's natural language or slash command.
#[derive(Debug, Clone, Default)]
pub struct ParsedChatDirectives {
    pub cleaned_prompt: String,
    pub extracted_negatives: Vec<String>,
    pub slash_style: Option<String>,
    pub slash_mood: Option<String>,
    pub slash_ratio: Option<String>,
    pub force_variation: bool,
    pub reset_composition: bool,
    pub toggle_lock_layer: Option<String>,
    pub force_luna_escalation: bool,
}

/// Visual knowledge mined dynamically from the top-K matching shard neighbors.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ShardCreativeKnowledge {
    pub lighting_cues: Vec<String>,
    pub camera_cues: Vec<String>,
    pub atmosphere_cues: Vec<String>,
    pub material_palette_cues: Vec<String>,
    pub learned_prompt_boosts: Vec<String>,
    pub corpus_density: String,
    pub matching_neighbor_count: usize,
    pub top_likeness_pct: f32,
}

/// Known noisy boilerplate tokens from raw image-gen prompts that should never be
/// surfaced as creative suggestions to the user.
const BOILERPLATE_STOP_TAGS: &[&str] = &[
    "masterpiece",
    "best quality",
    "high quality",
    "highest quality",
    "absurdres",
    "highres",
    "ultra detailed",
    "extremely detailed",
    "8k",
    "4k",
    "uhd",
    "hdr",
    "1girl",
    "1boy",
    "solo",
    "score_9",
    "score_8_up",
    "score_7_up",
    "source_anime",
    "rating_safe",
    "lora",
    "nsfw",
    "sfw",
    "watermark",
    "signature",
    "bad anatomy",
    "worst quality",
    "low quality",
    "lowres",
];

const LIGHTING_PATTERNS: &[(&str, &str)] = &[
    ("volumetric", "volumetric god rays"),
    ("golden hour", "warm golden hour sunlight"),
    ("rim light", "crisp edge rim lighting"),
    ("backlit", "dramatic backlit silhouette"),
    ("chiaroscuro", "high-contrast chiaroscuro lighting"),
    ("bioluminescent", "bioluminescent ambient glow"),
    ("neon", "electric neon reflections"),
    ("candlelight", "warm flickering candlelight"),
    ("moonlight", "cool silver moonlight"),
    ("soft light", "soft diffused studio key light"),
    ("overcast", "even overcast atmospheric light"),
    ("sunset", "warm sunset horizon glow"),
    ("sunrise", "crisp dawn light"),
    ("lantern", "warm lantern glow"),
    ("subsurface", "luminous subsurface scattering"),
];

const CAMERA_PATTERNS: &[(&str, &str)] = &[
    ("35mm", "35mm cinematic film lens"),
    ("85mm", "85mm editorial portrait lens"),
    ("anamorphic", "anamorphic widescreen bokeh"),
    ("shallow depth", "shallow depth of field"),
    ("bokeh", "creamy optical bokeh"),
    ("wide angle", "expansive wide-angle lens"),
    ("wide shot", "cinematic wide establishing shot"),
    ("low angle", "heroic low-angle perspective"),
    ("aerial", "sweeping aerial vantage"),
    ("macro", "intimate macro detail"),
    ("isometric", "clean isometric 3/4 view"),
    ("close-up", "tight expressive close-up"),
    ("symmetrical", "balanced symmetrical framing"),
    ("dutch angle", "dynamic tilted framing"),
];

const ATMOSPHERE_PATTERNS: &[(&str, &str)] = &[
    ("mist", "drifting atmospheric mist"),
    ("fog", "layered volumetric fog"),
    ("rain", "rain-slicked reflective surfaces"),
    ("snow", "falling snow flurries"),
    ("embers", "floating warm embers"),
    ("petals", "drifting blossom petals"),
    ("dust", "sunlit floating dust motes"),
    ("storm", "brooding storm clouds"),
    ("haze", "soft horizon haze"),
    ("smoke", "curling wisps of smoke"),
    ("reflections", "mirror-like wet reflections"),
];

const MATERIAL_PALETTE_PATTERNS: &[(&str, &str)] = &[
    ("iridescent", "iridescent pearlescent sheen"),
    ("bronze", "patinated antique bronze"),
    ("velvet", "rich tactile velvet"),
    ("obsidian", "polished dark obsidian"),
    ("porcelain", "delicate glazed porcelain"),
    ("watercolor", "translucent watercolor washes"),
    ("oil paint", "expressive impasto brushwork"),
    ("pastel", "soft harmonious pastel palette"),
    ("monochrome", "high-contrast monochrome tones"),
    ("teal and orange", "cinematic teal-and-amber palette"),
    ("crimson", "deep crimson accent tones"),
    ("emerald", "lush emerald color accents"),
    ("gold", "burnished gold filigree"),
    ("chrome", "liquid mirror chrome"),
];

/// Parses power-user slash commands (`/style`, `/mood`, `/ratio`, `/vary`, `/reset`, `/lock`)
/// and inline natural-language negations (`"no fog"`, `"without text"`, `"remove crowd"`).
pub fn parse_chat_directives(raw_prompt: &str) -> ParsedChatDirectives {
    let trimmed = raw_prompt.trim();
    let mut out = ParsedChatDirectives {
        cleaned_prompt: trimmed.to_string(),
        ..Default::default()
    };

    // 1. Leading slash command handling
    if let Some(rest) = trimmed.strip_prefix('/') {
        let mut parts = rest.splitn(2, char::is_whitespace);
        let cmd = parts.next().unwrap_or("").to_ascii_lowercase();
        let arg = parts.next().unwrap_or("").trim().to_string();
        match cmd.as_str() {
            "style" if !arg.is_empty() => {
                out.slash_style = Some(arg.clone());
                out.cleaned_prompt = format!("restyle in {arg}");
            }
            "mood" if !arg.is_empty() => {
                out.slash_mood = Some(arg.clone());
                out.cleaned_prompt = format!("shift lighting and mood to {arg}");
            }
            "ratio" | "ar" if !arg.is_empty() => {
                out.slash_ratio = Some(arg.clone());
                out.cleaned_prompt = format!("reframe aspect ratio to {arg}");
            }
            "vary" | "remix" => {
                out.force_variation = true;
                out.cleaned_prompt = if arg.is_empty() {
                    "create a fresh creative variation".to_string()
                } else {
                    format!("create a variation: {arg}")
                };
            }
            "reset" | "clear" => {
                out.reset_composition = true;
                out.cleaned_prompt = if arg.is_empty() {
                    "start a fresh scene".to_string()
                } else {
                    arg
                };
            }
            "lock" | "pin" if !arg.is_empty() => {
                out.toggle_lock_layer = Some(arg.to_ascii_lowercase());
                out.cleaned_prompt = format!("lock {arg} layer");
            }
            "luna" | "ask" => {
                out.force_luna_escalation = true;
                out.cleaned_prompt = if arg.is_empty() {
                    "suggest creative directions for this scene".to_string()
                } else {
                    arg
                };
            }
            _ => {}
        }
    }

    // 2. Extract inline negative constraints ("no fog", "without people", "remove text", "avoid blur")
    let lower = out.cleaned_prompt.to_ascii_lowercase();
    for marker in ["without ", "remove ", "avoid ", "no "] {
        let mut search_start = 0;
        while let Some(pos) = lower[search_start..].find(marker) {
            let abs_pos = search_start + pos;
            let boundary_ok =
                abs_pos == 0 || !lower.as_bytes()[abs_pos - 1].is_ascii_alphanumeric();
            if boundary_ok {
                let after = &out.cleaned_prompt[abs_pos + marker.len()..];
                let phrase: String = after
                    .split([',', '.', ';', '!', '?'])
                    .next()
                    .unwrap_or("")
                    .split_whitespace()
                    .take_while(|w| {
                        !matches!(
                            w.to_ascii_lowercase().as_str(),
                            "and" | "or" | "but" | "with" | "without" | "no" | "remove" | "avoid"
                        )
                    })
                    .take(3)
                    .collect::<Vec<_>>()
                    .join(" ");
                let cleaned_neg = phrase
                    .trim_matches(|c: char| !c.is_alphanumeric() && c != ' ' && c != '-')
                    .to_ascii_lowercase();
                if cleaned_neg.len() >= 2
                    && !matches!(
                        cleaned_neg.as_str(),
                        "more" | "longer" | "problem" | "worries" | "thanks"
                    )
                    && !out.extracted_negatives.contains(&cleaned_neg)
                {
                    out.extracted_negatives.push(cleaned_neg);
                }
            }
            search_start = abs_pos + marker.len();
        }
    }

    out
}

/// Classifies the user's turn-by-turn creative intent based on message phrasing,
/// directives, and whether a prior composition exists in this session.
pub fn classify_creative_intent(
    prompt: &str,
    directives: &ParsedChatDirectives,
    has_prior_composition: bool,
    has_layer_patch: bool,
) -> CreativeIntent {
    let lower = prompt.trim().to_ascii_lowercase();

    if directives.reset_composition {
        return CreativeIntent::NewScene;
    }
    if directives.force_variation
        || lower.contains("variation")
        || lower.contains("another take")
        || lower.contains("remix")
        || lower.starts_with("vary")
    {
        return CreativeIntent::Variation;
    }
    if lower.ends_with('?')
        || lower.starts_with("what ")
        || lower.starts_with("how ")
        || lower.starts_with("suggest ")
        || lower.starts_with("recommend ")
        || lower.contains("ideas for")
        || lower.contains("what styles")
        || lower.contains("critique")
    {
        return CreativeIntent::Advisory;
    }
    if has_layer_patch {
        return CreativeIntent::RefineComposition;
    }
    if !has_prior_composition {
        return CreativeIntent::NewScene;
    }
    if directives.slash_style.is_some()
        || lower.contains("restyle")
        || lower.contains("in the style of")
        || lower.contains("as watercolor")
        || lower.contains("as anime")
        || lower.contains("as oil painting")
        || lower.contains("switch to ")
        || lower.contains("convert to ")
    {
        return CreativeIntent::StylePivot;
    }
    if !directives.extracted_negatives.is_empty()
        && (lower.starts_with("no ")
            || lower.starts_with("remove ")
            || lower.starts_with("without ")
            || lower.starts_with("avoid "))
    {
        return CreativeIntent::NegativeConstraint;
    }

    let refinement_cues = [
        "make ",
        "shift ",
        "change ",
        "turn ",
        "add ",
        "more ",
        "less ",
        "warmer",
        "cooler",
        "darker",
        "brighter",
        "zoom ",
        "wider",
        "closer",
        "keep ",
        "same ",
        "now ",
        "try ",
        "reframe",
        "adjust ",
        "tweak ",
        "soften ",
        "sharpen ",
        "instead of",
        "move ",
        "put ",
        "place ",
        "give ",
    ];
    if directives.slash_mood.is_some()
        || directives.slash_ratio.is_some()
        || refinement_cues.iter().any(|cue| lower.contains(cue))
    {
        return CreativeIntent::RefineComposition;
    }

    CreativeIntent::NewScene
}

/// Mines structured creative knowledge directly from the matching `GLXB` shard neighbors.
///
/// Scans descriptions, original prompts, and tags of the top-scoring shard candidates
/// to extract corpus-grounded lighting, camera, atmosphere, material/palette cues,
/// and clean additive prompt boosts (strictly filtering boilerplate noise).
pub fn mine_shard_creative_knowledge(
    ml_output: &WeightedInferenceOutput,
    current_prompt: &str,
) -> ShardCreativeKnowledge {
    let prompt_lower = current_prompt.to_ascii_lowercase();
    let neighbors: &[WeightedInferenceCandidate] = &ml_output.results;

    let mut lighting_scores: HashMap<&'static str, f32> = HashMap::new();
    let mut camera_scores: HashMap<&'static str, f32> = HashMap::new();
    let mut atmosphere_scores: HashMap<&'static str, f32> = HashMap::new();
    let mut material_scores: HashMap<&'static str, f32> = HashMap::new();
    let mut tag_scores: HashMap<String, f32> = HashMap::new();

    for (idx, cand) in neighbors.iter().take(10).enumerate() {
        // Rank-weighted contribution so top semantic matches dominate mined vocabulary
        let rank_weight = 1.0 / (1.0 + idx as f32 * 0.35);
        let likeness_weight = (cand.likeness_pct / 100.0).clamp(0.15, 1.0);
        let weight = rank_weight * likeness_weight;

        let mut corpus_text = String::with_capacity(
            cand.canonical_description.len()
                + cand.original_prompt.as_deref().map_or(0, str::len)
                + 64,
        );
        corpus_text.push_str(&cand.canonical_description);
        if let Some(ref orig) = cand.original_prompt {
            corpus_text.push(' ');
            corpus_text.push_str(orig);
        }
        for tag in &cand.tags_preview {
            corpus_text.push(' ');
            corpus_text.push_str(tag);
        }
        let lower_text = corpus_text.to_ascii_lowercase();

        for &(needle, label) in LIGHTING_PATTERNS {
            if lower_text.contains(needle) {
                *lighting_scores.entry(label).or_insert(0.0) += weight;
            }
        }
        for &(needle, label) in CAMERA_PATTERNS {
            if lower_text.contains(needle) {
                *camera_scores.entry(label).or_insert(0.0) += weight;
            }
        }
        for &(needle, label) in ATMOSPHERE_PATTERNS {
            if lower_text.contains(needle) {
                *atmosphere_scores.entry(label).or_insert(0.0) += weight;
            }
        }
        for &(needle, label) in MATERIAL_PALETTE_PATTERNS {
            if lower_text.contains(needle) {
                *material_scores.entry(label).or_insert(0.0) += weight;
            }
        }

        // Mine clean co-occurring tags & bigrams from matching shards
        for raw_tag in &cand.tags_preview {
            let clean = raw_tag.replace('_', " ").trim().to_ascii_lowercase();
            if is_clean_creative_boost(&clean, &prompt_lower) {
                *tag_scores.entry(clean).or_insert(0.0) += weight * 1.1;
            }
        }
        for bigram in &cand.breakdown.matched_bigrams {
            let clean = bigram.replace('_', " ").trim().to_ascii_lowercase();
            if is_clean_creative_boost(&clean, &prompt_lower) {
                *tag_scores.entry(clean).or_insert(0.0) += weight * 0.85;
            }
        }
    }

    let lighting_cues = top_scored_static(lighting_scores, 3);
    let camera_cues = top_scored_static(camera_scores, 3);
    let atmosphere_cues = top_scored_static(atmosphere_scores, 3);
    let material_palette_cues = top_scored_static(material_scores, 3);

    // Combine highest-signal mined cues & shard tags into up to 6 unique additive prompt boosts
    let mut learned_prompt_boosts: Vec<String> = Vec::with_capacity(6);
    let mut seen: HashSet<String> = HashSet::new();

    for candidate_boost in lighting_cues
        .iter()
        .take(2)
        .chain(camera_cues.iter().take(1))
        .chain(atmosphere_cues.iter().take(1))
        .chain(material_palette_cues.iter().take(1))
    {
        let key = candidate_boost.to_ascii_lowercase();
        if !prompt_lower.contains(&key) && seen.insert(key) {
            learned_prompt_boosts.push(candidate_boost.clone());
        }
    }

    let mut ranked_tags: Vec<(String, f32)> = tag_scores.into_iter().collect();
    ranked_tags.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    for (tag, _) in ranked_tags {
        if learned_prompt_boosts.len() >= 6 {
            break;
        }
        if seen.insert(tag.clone()) {
            learned_prompt_boosts.push(tag);
        }
    }

    let top_likeness_pct = neighbors.first().map(|c| c.likeness_pct).unwrap_or(0.0);
    let corpus_density = if ml_output.candidates_scored >= 24 && top_likeness_pct >= 55.0 {
        "strong"
    } else if ml_output.candidates_scored >= 5 {
        "moderate"
    } else {
        "exploratory"
    }
    .to_string();

    ShardCreativeKnowledge {
        lighting_cues,
        camera_cues,
        atmosphere_cues,
        material_palette_cues,
        learned_prompt_boosts,
        corpus_density,
        matching_neighbor_count: ml_output.candidates_scored,
        top_likeness_pct,
    }
}

fn is_clean_creative_boost(tag: &str, prompt_lower: &str) -> bool {
    if tag.len() < 3 || tag.len() > 36 {
        return false;
    }
    if tag.contains(':') || tag.contains('/') || tag.contains("http") || tag.contains('<') {
        return false;
    }
    if tag.chars().all(|c| c.is_ascii_digit() || c == ' ') {
        return false;
    }
    if BOILERPLATE_STOP_TAGS.contains(&tag) {
        return false;
    }
    if prompt_lower.contains(tag) {
        return false;
    }
    true
}

fn top_scored_static(scores: HashMap<&'static str, f32>, limit: usize) -> Vec<String> {
    let mut items: Vec<(&'static str, f32)> = scores.into_iter().collect();
    items.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    items
        .into_iter()
        .take(limit)
        .map(|(s, _)| s.to_string())
        .collect()
}

/// Computes human-readable layer deltas between the previous turn and the new turn.
pub fn compute_composition_diff(
    previous: Option<&CompositionLayers>,
    current: &CompositionLayers,
) -> Vec<LayerDelta> {
    let Some(prev) = previous else {
        return Vec::new();
    };
    let mut deltas = Vec::new();
    if prev.subject != current.subject {
        deltas.push(LayerDelta {
            layer: "Subject".to_string(),
            summary: truncate_label(&current.subject, 36),
        });
    }
    if prev.environment != current.environment && !current.environment.is_empty() {
        deltas.push(LayerDelta {
            layer: "Environment".to_string(),
            summary: truncate_label(&current.environment, 32),
        });
    }
    if prev.lighting_mood != current.lighting_mood {
        deltas.push(LayerDelta {
            layer: "Lighting".to_string(),
            summary: truncate_label(&current.lighting_mood, 32),
        });
    }
    if prev.style_medium != current.style_medium {
        deltas.push(LayerDelta {
            layer: "Style".to_string(),
            summary: truncate_label(&current.style_medium, 32),
        });
    }
    if prev.camera_framing != current.camera_framing {
        deltas.push(LayerDelta {
            layer: "Camera".to_string(),
            summary: truncate_label(&current.camera_framing, 32),
        });
    }
    if prev.aspect_ratio != current.aspect_ratio {
        deltas.push(LayerDelta {
            layer: "Ratio".to_string(),
            summary: format!("{} -> {}", prev.aspect_ratio, current.aspect_ratio),
        });
    }
    let added_negs: Vec<&String> = current
        .negative_constraints
        .iter()
        .filter(|n| !prev.negative_constraints.contains(n))
        .collect();
    if !added_negs.is_empty() {
        deltas.push(LayerDelta {
            layer: "Avoid".to_string(),
            summary: added_negs
                .iter()
                .map(|n| format!("no {n}"))
                .collect::<Vec<_>>()
                .join(", "),
        });
    }
    deltas
}

fn truncate_label(input: &str, max_chars: usize) -> String {
    let count = input.chars().count();
    if count <= max_chars {
        input.to_string()
    } else {
        let cut: String = input.chars().take(max_chars.saturating_sub(1)).collect();
        format!("{cut}…")
    }
}

/// Synthesizes a concise, high-signal Creative Director reply grounded in
/// the user's `CreativeIntent`, `CompositionDiff`, locked layers, and mined `ShardCreativeKnowledge`.
pub fn synthesize_creative_reply(
    intent: CreativeIntent,
    prompt: &str,
    layers: &CompositionLayers,
    diff: &[LayerDelta],
    knowledge: &ShardCreativeKnowledge,
) -> String {
    let focus = truncate_label(prompt.trim(), 64);

    let shard_insight = if !knowledge.learned_prompt_boosts.is_empty() {
        let top_cues = knowledge
            .learned_prompt_boosts
            .iter()
            .take(2)
            .cloned()
            .collect::<Vec<_>>()
            .join(" + ");
        format!(
            " Drawn from {} shard visuals, strong visual pairings here are {top_cues}.",
            knowledge.matching_neighbor_count.max(1)
        )
    } else {
        String::new()
    };

    let locked_note = if !layers.locked_layers.is_empty() {
        format!(" Locked: {}.", layers.locked_layers.join(", "))
    } else {
        String::new()
    };

    match intent {
        CreativeIntent::Advisory => {
            let lighting_tip = knowledge
                .lighting_cues
                .first()
                .cloned()
                .unwrap_or_else(|| "sculpted key lighting".to_string());
            let camera_tip = knowledge
                .camera_cues
                .first()
                .cloned()
                .unwrap_or_else(|| "35mm editorial framing".to_string());
            format!(
                "Creative direction for \"{focus}\": pair {} styling with {lighting_tip} and {camera_tip}.{shard_insight} Pick any shard-learned boost or next-step chip below to render immediately.",
                layers.style_medium
            )
        }
        CreativeIntent::StylePivot => {
            format!(
                "Pivoted the visual medium to {} while preserving your core subject ({}).{shard_insight}{locked_note}",
                layers.style_medium,
                truncate_label(&layers.subject, 48)
            )
        }
        CreativeIntent::NegativeConstraint => {
            let avoid_list = layers
                .negative_constraints
                .iter()
                .rev()
                .take(3)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ");
            format!(
                "Updated your composition guardrails (avoiding {avoid_list}) while keeping the scene structure intact.{locked_note}"
            )
        }
        CreativeIntent::Variation => {
            format!(
                "Generated a fresh variation of \"{}\" in {} framing with {} lighting.{shard_insight}{locked_note}",
                truncate_label(&layers.subject, 48),
                layers.aspect_ratio,
                layers.lighting_mood
            )
        }
        CreativeIntent::RefineComposition => {
            let change_summary = if diff.is_empty() {
                format!("refined \"{focus}\"")
            } else {
                diff.iter()
                    .take(3)
                    .map(|d| format!("{}: {}", d.layer, d.summary))
                    .collect::<Vec<_>>()
                    .join(" · ")
            };
            format!("Refined composition ({change_summary}).{shard_insight}{locked_note}")
        }
        CreativeIntent::NewScene => {
            format!(
                "Composed \"{focus}\" in {} with {} atmosphere and {} framing.{shard_insight}",
                layers.style_medium, layers.lighting_mood, layers.aspect_ratio
            )
        }
    }
}

/// Builds 4 contextual, corpus-grounded next-step suggestions instead of static strings.
pub fn build_contextual_suggestions(
    layers: &CompositionLayers,
    knowledge: &ShardCreativeKnowledge,
    detected_style: Option<&str>,
    detected_mood: Option<&str>,
) -> Vec<String> {
    let mut suggestions: Vec<String> = Vec::with_capacity(4);

    // 1. Shard-mined lighting or atmosphere move
    if let Some(light) = knowledge.lighting_cues.first() {
        suggestions.push(format!("Shift lighting to {light}"));
    } else if let Some(atmo) = knowledge.atmosphere_cues.first() {
        suggestions.push(format!("Add {atmo}"));
    } else if detected_mood != Some("warm-golden") {
        suggestions.push("Shift lighting to warm golden hour".to_string());
    } else {
        suggestions.push("Shift lighting to moody neon dusk".to_string());
    }

    // 2. Shard-mined camera / framing move
    if let Some(cam) = knowledge.camera_cues.first() {
        suggestions.push(format!("Reframe with {cam}"));
    } else if layers.aspect_ratio != "16:9" {
        suggestions.push("Widen to 16:9 cinematic framing".to_string());
    } else {
        suggestions.push("Reframe as tight 85mm editorial portrait".to_string());
    }

    // 3. Shard-mined material/atmosphere or contrasting style exploration
    if let Some(mat) = knowledge.material_palette_cues.first() {
        suggestions.push(format!("Infuse {mat}"));
    } else if detected_style != Some("watercolor") {
        suggestions.push("Restyle in expressive watercolor".to_string());
    } else {
        suggestions.push("Restyle in crisp analog 35mm film".to_string());
    }

    // 4. Always offer a clean creative variation / remix option
    if let Some(atmo) = knowledge
        .atmosphere_cues
        .first()
        .filter(|a| !suggestions.iter().any(|s| s.contains(a.as_str())))
    {
        suggestions.push(format!("Add {atmo} and deepen contrast"));
    } else {
        suggestions.push("/vary with bolder cinematic contrast".to_string());
    }

    suggestions.truncate(4);
    suggestions
}

/// Deterministic escalation gate: offloads the vast majority of repeatable tasks
/// (slash commands, layer patches, guardrails, routine refinements, strong-corpus scenes)
/// to zero-cost Traditional ML, and escalates to `gpt-6-luna` ONLY when genuinely needed.
#[allow(clippy::too_many_arguments)]
pub fn evaluate_luna_escalation(
    prompt: &str,
    intent: CreativeIntent,
    directives: &ParsedChatDirectives,
    has_layer_patch: bool,
    corpus_density: &str,
    top_likeness_pct: f32,
    policy: LunaEscalationPolicy,
) -> EscalationDecision {
    match policy {
        LunaEscalationPolicy::Off => {
            return EscalationDecision {
                should_escalate: false,
                offloaded_to_ml: true,
                reason: "Offloaded to Traditional ML (Luna escalation disabled)".to_string(),
            };
        }
        LunaEscalationPolicy::Always => {
            return EscalationDecision {
                should_escalate: true,
                offloaded_to_ml: false,
                reason: "Escalated to gpt-6-luna (policy: always)".to_string(),
            };
        }
        LunaEscalationPolicy::Auto => {}
    }

    // 1. Explicit user request (/luna or /ask)
    if directives.force_luna_escalation {
        return EscalationDecision {
            should_escalate: true,
            offloaded_to_ml: false,
            reason: "Escalated to gpt-6-luna (explicit /luna request)".to_string(),
        };
    }

    // 2. Fast-path offload for repeatable, structured tasks (zero LLM needed)
    if has_layer_patch
        || directives.slash_style.is_some()
        || directives.slash_mood.is_some()
        || directives.slash_ratio.is_some()
        || directives.toggle_lock_layer.is_some()
        || directives.reset_composition
        || directives.force_variation
    {
        return EscalationDecision {
            should_escalate: false,
            offloaded_to_ml: true,
            reason: "Offloaded to Traditional ML (repeatable structured control)".to_string(),
        };
    }

    if matches!(
        intent,
        CreativeIntent::NegativeConstraint | CreativeIntent::StylePivot | CreativeIntent::Variation
    ) {
        return EscalationDecision {
            should_escalate: false,
            offloaded_to_ml: true,
            reason: format!(
                "Offloaded to Traditional ML (repeatable {})",
                intent.label().to_ascii_lowercase()
            ),
        };
    }

    // 3. Escalate open-ended creative advisory / brainstorming questions
    if intent == CreativeIntent::Advisory {
        return EscalationDecision {
            should_escalate: true,
            offloaded_to_ml: false,
            reason: "Escalated to gpt-6-luna (open-ended creative advisory)".to_string(),
        };
    }

    // 4. Escalate complex multi-clause / narrative prompts (>= 22 words or >= 3 clauses)
    let word_count = prompt.split_whitespace().count();
    let clause_count = prompt
        .split([',', ';', '.'])
        .filter(|s| !s.trim().is_empty())
        .count();
    if word_count >= 22 || clause_count >= 4 {
        return EscalationDecision {
            should_escalate: true,
            offloaded_to_ml: false,
            reason: format!("Escalated to gpt-6-luna (complex {word_count}-word narrative prompt)"),
        };
    }

    // 5. Escalate exploratory / sparse corpus gaps on substantive prompts
    if corpus_density == "exploratory" && top_likeness_pct < 30.0 && word_count >= 6 {
        return EscalationDecision {
            should_escalate: true,
            offloaded_to_ml: false,
            reason: "Escalated to gpt-6-luna (sparse shard coverage — bridging creative gap)"
                .to_string(),
        };
    }

    // Default: offload to instant zero-cost Traditional ML
    EscalationDecision {
        should_escalate: false,
        offloaded_to_ml: true,
        reason: "Offloaded to Traditional ML (strong shard grounding)".to_string(),
    }
}

/// Applies structured `LunaCreativeAdvice` onto `CompositionLayers` while strictly
/// respecting every user-locked layer.
pub fn merge_luna_advice_into_layers(
    base: &CompositionLayers,
    advice: &LunaCreativeAdvice,
) -> CompositionLayers {
    let mut next = base.clone();
    let locked = |k: &str| base.locked_layers.iter().any(|l| l == k);

    if !locked("subject") {
        if let Some(ref s) = advice.subject {
            let clean = s.trim();
            if !clean.is_empty() {
                next.subject = clean.to_string();
            }
        }
    }
    if !locked("environment") {
        if let Some(ref s) = advice.environment {
            let clean = s.trim();
            if !clean.is_empty() {
                next.environment = clean.to_string();
            }
        }
    }
    if !locked("mood") && !locked("lighting") && !locked("lighting_mood") {
        if let Some(ref s) = advice.lighting_mood {
            let clean = s.trim();
            if !clean.is_empty() {
                next.lighting_mood = clean.to_string();
            }
        }
    }
    if !locked("style") && !locked("style_medium") {
        if let Some(ref s) = advice.style_medium {
            let clean = s.trim();
            if !clean.is_empty() {
                next.style_medium = clean.to_string();
            }
        }
    }
    if !locked("camera") && !locked("camera_framing") {
        if let Some(ref s) = advice.camera_framing {
            let clean = s.trim();
            if !clean.is_empty() {
                next.camera_framing = clean.to_string();
            }
        }
    }
    next
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::ml::weight_index::ScoreBreakdown;

    fn sample_candidate(desc: &str, tags: &[&str], likeness: f32) -> WeightedInferenceCandidate {
        WeightedInferenceCandidate {
            rank: 1,
            shard_id: 1,
            image_id: "img_1".to_string(),
            creation_id: "cr_1".to_string(),
            original_url: "https://cdn3.mage.space/creations/1/image/1.jpg".to_string(),
            object_path: "creations/1/image/1.jpg".to_string(),
            source_provider: "mage.space".to_string(),
            canonical_description: desc.to_string(),
            original_prompt: Some(desc.to_string()),
            tags_preview: tags.iter().map(|s| (*s).to_string()).collect(),
            source_count: 1,
            score: 1.0,
            likeness_pct: likeness,
            breakdown: ScoreBreakdown::default(),
        }
    }

    #[test]
    fn parses_slash_commands_and_inline_negations_cleanly() {
        let d1 = parse_chat_directives("/style watercolor");
        assert_eq!(d1.slash_style.as_deref(), Some("watercolor"));

        let d2 = parse_chat_directives("make it warmer, no fog and without crowd");
        assert!(d2.extracted_negatives.contains(&"fog".to_string()));
        assert!(d2.extracted_negatives.contains(&"crowd".to_string()));
    }

    #[test]
    fn mines_clean_shard_cues_and_filters_boilerplate_tags() {
        let ml = WeightedInferenceOutput {
            normalized_tokens: vec!["samurai".to_string()],
            expanded_concepts: vec!["warrior".to_string()],
            bigrams: vec![],
            fuzzy_recoveries: vec![],
            candidates_scored: 32,
            duplicates_collapsed: 2,
            total_indexed_docs: 1000,
            total_shards_loaded: 4,
            results: vec![sample_candidate(
                "cyberpunk samurai under volumetric god rays, 35mm anamorphic bokeh, drifting mist, iridescent silk",
                &[
                    "masterpiece",
                    "score_9",
                    "1girl",
                    "crimson_maple",
                    "neon_alley",
                ],
                82.5,
            )],
        };

        let knowledge = mine_shard_creative_knowledge(&ml, "samurai");
        assert_eq!(knowledge.corpus_density, "strong");
        assert!(knowledge
            .lighting_cues
            .iter()
            .any(|c| c.contains("volumetric")));
        assert!(knowledge.camera_cues.iter().any(|c| c.contains("35mm")));
        assert!(knowledge
            .learned_prompt_boosts
            .iter()
            .any(|b| b == "crimson maple" || b.contains("volumetric")));
        assert!(
            !knowledge
                .learned_prompt_boosts
                .iter()
                .any(|b| b == "masterpiece" || b == "score 9" || b == "1girl"),
            "boilerplate tags must be filtered out: {:?}",
            knowledge.learned_prompt_boosts
        );
    }

    #[test]
    fn classifies_advisory_style_pivot_and_constraint_intents() {
        let d_adv = parse_chat_directives("what styles work best with a coastal lighthouse?");
        assert_eq!(
            classify_creative_intent(&d_adv.cleaned_prompt, &d_adv, true, false),
            CreativeIntent::Advisory
        );

        let d_neg = parse_chat_directives("no fog, remove people");
        assert_eq!(
            classify_creative_intent(&d_neg.cleaned_prompt, &d_neg, true, false),
            CreativeIntent::NegativeConstraint
        );

        let d_style = parse_chat_directives("restyle in expressive watercolor");
        assert_eq!(
            classify_creative_intent(&d_style.cleaned_prompt, &d_style, true, false),
            CreativeIntent::StylePivot
        );
    }

    #[test]
    fn escalation_gate_offloads_repeatable_tasks_and_escalates_only_when_needed() {
        // Repeatable slash command -> offloaded to Traditional ML
        let d_slash = parse_chat_directives("/style watercolor");
        let dec_slash = evaluate_luna_escalation(
            &d_slash.cleaned_prompt,
            CreativeIntent::StylePivot,
            &d_slash,
            false,
            "strong",
            80.0,
            LunaEscalationPolicy::Auto,
        );
        assert!(!dec_slash.should_escalate);
        assert!(dec_slash.offloaded_to_ml);

        // Routine grounded prompt -> offloaded to Traditional ML
        let d_routine = parse_chat_directives("neon cyberpunk samurai at night");
        let dec_routine = evaluate_luna_escalation(
            &d_routine.cleaned_prompt,
            CreativeIntent::NewScene,
            &d_routine,
            false,
            "strong",
            72.0,
            LunaEscalationPolicy::Auto,
        );
        assert!(!dec_routine.should_escalate);
        assert!(dec_routine.offloaded_to_ml);

        // Open-ended creative advisory -> escalated to gpt-6-luna
        let d_adv = parse_chat_directives("what lighting and framing would elevate this portrait?");
        let dec_adv = evaluate_luna_escalation(
            &d_adv.cleaned_prompt,
            CreativeIntent::Advisory,
            &d_adv,
            false,
            "strong",
            75.0,
            LunaEscalationPolicy::Auto,
        );
        assert!(dec_adv.should_escalate);
        assert!(!dec_adv.offloaded_to_ml);

        // Explicit /luna -> escalated to gpt-6-luna
        let d_luna = parse_chat_directives("/luna brainstorm a surreal clockwork cathedral");
        let dec_luna = evaluate_luna_escalation(
            &d_luna.cleaned_prompt,
            CreativeIntent::NewScene,
            &d_luna,
            false,
            "strong",
            85.0,
            LunaEscalationPolicy::Auto,
        );
        assert!(dec_luna.should_escalate);

        // Locked layers are strictly protected when merging Luna advice
        let base = CompositionLayers {
            subject: "silver-haired samurai".to_string(),
            style_medium: "cyberpunk".to_string(),
            lighting_mood: "neon night".to_string(),
            locked_layers: vec!["subject".to_string(), "style".to_string()],
            ..Default::default()
        };
        let advice = LunaCreativeAdvice {
            assistant_reply: "Try golden rim lighting".to_string(),
            subject: Some("completely different subject".to_string()),
            style_medium: Some("oil painting".to_string()),
            lighting_mood: Some("golden rim lighting".to_string()),
            ..Default::default()
        };
        let merged = merge_luna_advice_into_layers(&base, &advice);
        assert_eq!(merged.subject, "silver-haired samurai");
        assert_eq!(merged.style_medium, "cyberpunk");
        assert_eq!(merged.lighting_mood, "golden rim lighting");
    }
}
