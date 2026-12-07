// [LAYER: DOMAIN]
//! Zenith 4-Layer Traditional ML Mood & Vibe Classifier (0% I/O, zero-LLM).
//!
//! Combines:
//! 1. Tier-0 Bigram Mood Phrases (e.g. "golden hour", "blue hour", "rainy night", "dark moody")
//!    to eliminate ambiguous single-token false positives ("blue shirt", "dark hair").
//! 2. Tiered Single-Token Lexicon (Primary Emotional 2.5, Atmospheric/Lighting 1.4, Subtle Cue 0.75)
//!    with multilingual support (EN/ES/FR/DE).
//! 3. Polarity / Opposition Damping between contradictory moods (e.g. eerie <-> euphoric, serene <-> fierce).
//! 4. L1 Purity Normalization (`purity * (1 + ln(1 + raw))`) with low-purity pruning so every
//!    mood posting list stays razor-pure and immune to 200-word keyword-stuffed prompts.

use std::collections::HashMap;

/// Canonical mood descriptor for the 10-mood emotional/atmospheric space.
#[derive(Debug, Clone, Copy)]
pub struct MoodSpec {
    pub key: &'static str,
    pub id: &'static str,
    pub label: &'static str,
    pub tagline: &'static str,
    pub accent_hex: &'static str,
}

pub const MOOD_CATALOG: &[MoodSpec] = &[
    MoodSpec {
        key: "mood:serene",
        id: "serene",
        label: "Serene & Peaceful",
        tagline: "Calm & tranquil",
        accent_hex: "#9dc4b5",
    },
    MoodSpec {
        key: "mood:dramatic",
        id: "dramatic",
        label: "Epic & Dramatic",
        tagline: "Bold & cinematic",
        accent_hex: "#edab93",
    },
    MoodSpec {
        key: "mood:melancholic",
        id: "melancholic",
        label: "Melancholic & Rainy",
        tagline: "Reflective & moody",
        accent_hex: "#8fa8c8",
    },
    MoodSpec {
        key: "mood:dreamy",
        id: "dreamy",
        label: "Dreamy & Ethereal",
        tagline: "Soft & surreal",
        accent_hex: "#c7a7e0",
    },
    MoodSpec {
        key: "mood:electric",
        id: "electric",
        label: "Electric & Vibrant",
        tagline: "Neon & kinetic",
        accent_hex: "#f0a3c2",
    },
    MoodSpec {
        key: "mood:cozy",
        id: "cozy",
        label: "Cozy & Warm",
        tagline: "Intimate & inviting",
        accent_hex: "#e8bd84",
    },
    MoodSpec {
        key: "mood:eerie",
        id: "eerie",
        label: "Eerie & Mysterious",
        tagline: "Shadowy & haunting",
        accent_hex: "#a89bb5",
    },
    MoodSpec {
        key: "mood:nostalgic",
        id: "nostalgic",
        label: "Nostalgic & Timeless",
        tagline: "Vintage & golden",
        accent_hex: "#d9b589",
    },
    MoodSpec {
        key: "mood:euphoric",
        id: "euphoric",
        label: "Joyful & Bright",
        tagline: "Playful & radiant",
        accent_hex: "#f2d085",
    },
    MoodSpec {
        key: "mood:fierce",
        id: "fierce",
        label: "Fierce & Intense",
        tagline: "Raw & high-energy",
        accent_hex: "#e08b82",
    },
];

/// Contradictory mood pairs that damp each other to preserve emotional purity.
const OPPOSITION_PAIRS: &[(&str, &str)] = &[
    ("mood:eerie", "mood:euphoric"),
    ("mood:serene", "mood:fierce"),
    ("mood:melancholic", "mood:euphoric"),
    ("mood:cozy", "mood:eerie"),
    ("mood:serene", "mood:electric"),
];

const MAX_MOODS_PER_DOC: usize = 3;
const MIN_MOOD_PURITY: f32 = 0.16;

/// Scores a normalized token sequence for raw mood evidence across bigrams and tiered single tokens,
/// honoring local negation guards ("no", "not", "without").
pub fn score_mood_tokens(tokens: &[String], field_weight: f32, out: &mut HashMap<String, f32>) {
    if tokens.is_empty() || field_weight <= 0.0 {
        return;
    }

    // Tier-0: High-precision bigram mood phrases (weight 2.8)
    for (idx, pair) in tokens.windows(2).enumerate() {
        let negated = idx > 0 && is_negation_word(&tokens[idx - 1]);
        if let Some(mood) = match_mood_bigram(&pair[0], &pair[1]) {
            if !negated {
                *out.entry(mood.to_string()).or_insert(0.0) += 2.8 * field_weight;
            }
        }
    }

    // Tier-1 / Tier-2 / Tier-3: Graded single-token mood signals with negation suppression
    for (idx, tok) in tokens.iter().enumerate() {
        let negated = idx > 0 && is_negation_word(&tokens[idx - 1]);
        if let Some((mood, tier_weight)) = match_mood_token(tok) {
            if negated {
                if let Some(v) = out.get_mut(mood) {
                    *v = (*v - tier_weight * field_weight).max(0.0);
                }
            } else {
                *out.entry(mood.to_string()).or_insert(0.0) += tier_weight * field_weight;
            }
        }
    }
}

fn is_negation_word(tok: &str) -> bool {
    matches!(tok, "no" | "not" | "without" | "non" | "avoid" | "never")
}

/// Applies opposition damping, L1 purity normalization, and top-K pruning to raw document mood scores.
/// Returns `(mood_key, normalized_weight)` sorted descending by weight.
pub fn finalize_document_moods(raw: HashMap<String, f32>) -> Vec<(String, f32)> {
    if raw.is_empty() {
        return Vec::new();
    }

    // 1. Opposition / polarity damping
    let mut damped = raw.clone();
    for &(a, b) in OPPOSITION_PAIRS {
        let sa = raw.get(a).copied().unwrap_or(0.0);
        let sb = raw.get(b).copied().unwrap_or(0.0);
        if sa > 0.0 && sb > 0.0 {
            if let Some(va) = damped.get_mut(a) {
                *va = (*va - 0.38 * sb).max(0.0);
            }
            if let Some(vb) = damped.get_mut(b) {
                *vb = (*vb - 0.38 * sa).max(0.0);
            }
        }
    }

    damped.retain(|_, v| *v > 0.25);
    let total: f32 = damped.values().sum();
    if total <= 0.0 {
        return Vec::new();
    }

    // 2. L1 Purity × Log-Confidence normalization
    let mut scored: Vec<(String, f32)> = damped
        .into_iter()
        .filter_map(|(mood, score)| {
            let purity = score / total;
            if purity < MIN_MOOD_PURITY {
                return None;
            }
            let final_weight = purity * (1.0 + (1.0 + score).ln());
            Some((mood, final_weight))
        })
        .collect();

    scored.sort_by(|a, b| {
        b.1.partial_cmp(&a.1)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.0.cmp(&b.0))
    });
    scored.truncate(MAX_MOODS_PER_DOC);
    scored
}

/// Convenience helper for query-time organic mood detection from normalized prompt tokens.
pub fn detect_query_moods(tokens: &[String]) -> Vec<(String, f32)> {
    let mut raw = HashMap::new();
    score_mood_tokens(tokens, 1.0, &mut raw);
    finalize_document_moods(raw)
}

fn match_mood_bigram(a: &str, b: &str) -> Option<&'static str> {
    match (a, b) {
        // Cozy & Warm
        ("warm", "light")
        | ("warm", "lighting")
        | ("warm", "glow")
        | ("warm", "tone")
        | ("warm", "atmosphere")
        | ("cozy", "room")
        | ("cozy", "cabin")
        | ("cozy", "cafe")
        | ("soft", "warm")
        | ("autumn", "leaf")
        | ("autumn", "leave")
        | ("candle", "light") => Some("mood:cozy"),

        // Nostalgic & Timeless
        ("golden", "hour")
        | ("golden", "light")
        | ("golden", "sunset")
        | ("film", "grain")
        | ("analog", "film")
        | ("vintage", "photo")
        | ("retro", "aesthetic")
        | ("old", "photograph")
        | ("warm", "sunset") => Some("mood:nostalgic"),

        // Melancholic & Rainy
        ("blue", "hour")
        | ("rainy", "night")
        | ("rainy", "day")
        | ("rainy", "street")
        | ("wet", "street")
        | ("wet", "pavement")
        | ("heavy", "rain")
        | ("dark", "rain")
        | ("lonely", "street")
        | ("sad", "eye")
        | ("overcast", "sky")
        | ("grey", "sky")
        | ("gray", "sky") => Some("mood:melancholic"),

        // Eerie & Mysterious
        ("dark", "atmosphere")
        | ("dark", "moody")
        | ("dark", "fantasy")
        | ("dark", "forest")
        | ("dark", "shadow")
        | ("dark", "alley")
        | ("dark", "night")
        | ("eerie", "glow")
        | ("haunted", "house")
        | ("haunted", "forest")
        | ("creepy", "atmosphere")
        | ("deep", "shadow")
        | ("moonlit", "night") => Some("mood:eerie"),

        // Epic & Dramatic
        ("dramatic", "light")
        | ("dramatic", "lighting")
        | ("dramatic", "shadow")
        | ("dramatic", "sky")
        | ("cinematic", "light")
        | ("cinematic", "lighting")
        | ("high", "contrast")
        | ("rim", "light")
        | ("rim", "lighting")
        | ("volumetric", "light")
        | ("volumetric", "lighting")
        | ("epic", "scale")
        | ("epic", "battle") => Some("mood:dramatic"),

        // Electric & Vibrant
        ("neon", "light")
        | ("neon", "lighting")
        | ("neon", "glow")
        | ("neon", "city")
        | ("neon", "sign")
        | ("cyberpunk", "city")
        | ("cyberpunk", "street")
        | ("vibrant", "color")
        | ("electric", "blue")
        | ("glowing", "neon") => Some("mood:electric"),

        // Dreamy & Ethereal
        ("dreamy", "haze")
        | ("dreamy", "atmosphere")
        | ("ethereal", "glow")
        | ("ethereal", "light")
        | ("soft", "glow")
        | ("soft", "light")
        | ("soft", "lighting")
        | ("starry", "sky")
        | ("starry", "night")
        | ("float", "island")
        | ("floating", "island")
        | ("pastel", "sky")
        | ("cherry", "blossom")
        | ("magic", "glow") => Some("mood:dreamy"),

        // Serene & Peaceful
        ("morning", "mist")
        | ("morning", "light")
        | ("peaceful", "garden")
        | ("quiet", "street")
        | ("quiet", "forest")
        | ("gentle", "breeze")
        | ("calm", "water")
        | ("still", "water")
        | ("zen", "garden")
        | ("minimal", "background") => Some("mood:serene"),

        // Joyful & Bright
        ("sunny", "day")
        | ("bright", "sunlight")
        | ("bright", "smile")
        | ("warm", "smile")
        | ("happy", "smile")
        | ("sun", "ray")
        | ("blue", "sky")
        | ("clear", "sky")
        | ("spring", "bloom") => Some("mood:euphoric"),

        // Fierce & Intense
        ("fiery", "explosion")
        | ("action", "pose")
        | ("dynamic", "pose")
        | ("dynamic", "action")
        | ("battle", "scene")
        | ("glow", "blade")
        | ("glowing", "blade")
        | ("burn", "fire")
        | ("burning", "fire")
        | ("intense", "gaze") => Some("mood:fierce"),

        _ => None,
    }
}

fn match_mood_token(tok: &str) -> Option<(&'static str, f32)> {
    // Tier 1: Primary emotional & atmospheric signals (2.5)
    let tier1 = match tok {
        "serene" | "tranquil" | "peaceful" | "calm" | "zen" | "serenity" | "sereno" | "calma"
        | "paisible" | "ruhig" => Some("mood:serene"),

        "epic" | "dramatic" | "monumental" | "majestic" | "heroic" | "chiaroscuro"
        | "grandiose" | "epico" | "dramatico" | "epique" => Some("mood:dramatic"),

        "melancholic" | "melancholy" | "lonely" | "solitude" | "somber" | "wistful" | "sorrow"
        | "desolate" | "noir" | "triste" | "melancolico" | "tristesse" => Some("mood:melancholic"),

        "dreamy" | "ethereal" | "surreal" | "otherworldly" | "mystical" | "mystic"
        | "phantasmagoric" | "celestial" | "magico" | "onirico" | "feerique" => Some("mood:dreamy"),

        "electric" | "kinetic" | "hyper" | "energetic" | "electrifying" | "cyberpunk"
        | "synthwave" | "vibrant" | "vivid" => Some("mood:electric"),

        "cozy" | "hygge" | "intimate" | "hearth" | "snug" | "comforting" | "homey" | "acogedor"
        | "calido" | "chaleureux" => Some("mood:cozy"),

        "eerie" | "haunted" | "ominous" | "creepy" | "horror" | "macabre" | "sinister"
        | "mysterious" | "cryptic" | "uncanny" | "misterioso" | "sombrio" | "effrayant" => {
            Some("mood:eerie")
        }

        "nostalgic" | "nostalgia" | "timeless" | "vintage" | "retro" | "sepia" | "antique"
        | "polaroid" | "nostalgico" => Some("mood:nostalgic"),

        "euphoric" | "joyful" | "cheerful" | "delightful" | "playful" | "whimsical" | "radiant"
        | "happy" | "alegre" | "feliz" | "joyeux" => Some("mood:euphoric"),

        "fierce" | "ferocious" | "rage" | "furious" | "explosive" | "intense" | "brutal"
        | "untamed" | "wild" | "feroz" | "intenso" => Some("mood:fierce"),

        _ => None,
    };
    if let Some(m) = tier1 {
        return Some((m, 2.5));
    }

    // Tier 2: Lighting, weather, and environmental atmosphere (1.4)
    let tier2 =
        match tok {
            "quiet" | "stillness" | "meadow" | "breeze" | "minimalist" | "minimal" | "gentle"
            | "pastel" | "harmonious" | "meditative" | "lotus" | "pond" => Some("mood:serene"),

            "cinematic" | "volumetric" | "thunder" | "storm" | "stormy" | "towering"
            | "colossal" | "spotlight" | "godray" | "sunbeam" | "grand" | "cathedral" | "cliff" => {
                Some("mood:dramatic")
            }

            "rain" | "rainy" | "raining" | "drizzle" | "overcast" | "fog" | "foggy" | "mist"
            | "misty" | "moody" | "puddle" | "damp" | "tear" | "tears" | "cry" | "crying"
            | "lluvia" | "niebla" => Some("mood:melancholic"),

            "float" | "floating" | "fairy" | "hazy" | "luminous" | "iridescent" | "enchant"
            | "enchanted" | "magic" | "magical" | "aurora" | "nebula" | "astral" | "whisp"
            | "bokeh" | "cloud" => Some("mood:dreamy"),

            "neon" | "glowing" | "laser" | "hologram" | "holographic" | "vaporwave" | "pulse"
            | "fluorescent" | "techno" | "strobe" | "arcade" | "disco" | "graffiti" => {
                Some("mood:electric")
            }

            "cabin" | "fireplace" | "candle" | "candlelight" | "lantern" | "autumn" | "coffee"
            | "tea" | "warmth" | "amber" | "bookshelf" | "cottage" | "cafe" | "sweater"
            | "blanket" => Some("mood:cozy"),

            "gothic" | "phantom" | "ghost" | "skull" | "midnight" | "crypt" | "graveyard"
            | "cemetery" | "shadowy" | "occult" | "witch" | "demon" | "abyss" | "void"
            | "oscuro" | "sombra" => Some("mood:eerie"),

            "analog" | "film" | "sunset" | "dusk" | "classic" | "classicism" | "grain" | "fad"
            | "faded" | "typewriter" | "vinyl" | "memory" | "atardecer" | "dorado" => {
                Some("mood:nostalgic")
            }

            "sunlight" | "sunny" | "bright" | "bloom" | "blossom" | "colorful" | "rainbow"
            | "festival" | "confetti" | "cute" | "kawaii" | "chibi" | "brillante" => {
                Some("mood:euphoric")
            }

            "battle" | "combat" | "flame" | "fire" | "warrior" | "samurai" | "katana"
            | "dragon" | "sparks" | "ember" | "embers" | "lightning" | "sword" | "blade"
            | "fuego" => Some("mood:fierce"),

            _ => None,
        };
    if let Some(m) = tier2 {
        return Some((m, 1.4));
    }

    // Tier 3: Subtle expression & texture cues (0.75) — never ambiguous colors like bare "blue"/"dark"
    let tier3 = match tok {
        "garden" | "lake" | "horizon" | "dawn" | "snow" | "snowy" | "feather" => {
            Some("mood:serene")
        }
        "contrast" | "silhouette" | "throne" | "crown" | "armor" | "cape" => Some("mood:dramatic"),
        "umbrella" | "alley" | "window" | "twilight" | "monochrome" | "grayscale" => {
            Some("mood:melancholic")
        }
        "sparkle" | "shimmer" | "crystal" | "butterfly" | "starlight" | "moon" | "moonlight" => {
            Some("mood:dreamy")
        }
        "glow" | "chrome" | "metallic" | "futuristic" | "nightlife" | "prism" => {
            Some("mood:electric")
        }
        "warm" | "wooden" | "wood" | "kitchen" | "bakery" | "library" | "lamp" => Some("mood:cozy"),
        "shadow" | "fog" | "raven" | "crow" | "spider" | "cobweb" | "ruins" => Some("mood:eerie"),
        "golden" | "sepia" | "historic" | "heritage" | "old" | "rustic" | "brass" => {
            Some("mood:nostalgic")
        }
        "smile" | "smil" | "smiling" | "laugh" | "laughing" | "grin" | "blush" | "flower"
        | "floral" | "spring" | "summer" | "sonrisa" => Some("mood:euphoric"),
        "action" | "powerful" | "crimson" | "glare" | "smoke" | "shatter" | "clash" | "mech" => {
            Some("mood:fierce")
        }
        _ => None,
    };
    tier3.map(|m| (m, 0.75))
}
