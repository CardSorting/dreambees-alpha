// [LAYER: DOMAIN]
//! Zenith 4-Layer Traditional ML Artistic Style & Medium Classifier (0% I/O, zero-LLM).
//!
//! Orthogonal to the emotional Mood/Vibe classifier: classifies artistic medium,
//! rendering pipeline, and visual genre using:
//! 1. Tier-0 Bigram Style Phrases (e.g. "oil painting", "35mm film", "cel shaded", "pixel art")
//!    to eliminate noisy generic tokens ("art", "digital", "8k", "masterpiece").
//! 2. Graded 3-Tier Single-Token Lexicon (2.6 Primary Medium, 1.45 Technique/Tool, 0.75 Subtle Cue)
//!    with multilingual support (EN/ES/FR/JP-romaji).
//! 3. Style Opposition Damping (e.g. photoreal <-> anime/pixel/vector/comic, 3d <-> sketch/painterly).
//! 4. L1 Purity × Log-Confidence Normalization (`purity * (1 + ln(1 + score))`) with top-2 pruning.

use std::collections::HashMap;

/// Canonical artistic style / medium descriptor.
#[derive(Debug, Clone, Copy)]
pub struct StyleSpec {
    pub key: &'static str,
    pub id: &'static str,
    pub label: &'static str,
    pub prompt_boost: &'static str,
}

pub const STYLE_CATALOG: &[StyleSpec] = &[
    StyleSpec {
        key: "style:anime",
        id: "anime",
        label: "Anime & Manga",
        prompt_boost: "anime manga cel shaded illustration",
    },
    StyleSpec {
        key: "style:photoreal",
        id: "photoreal",
        label: "Photorealistic",
        prompt_boost: "photorealistic photography 35mm camera lens",
    },
    StyleSpec {
        key: "style:painterly",
        id: "painterly",
        label: "Oil & Watercolor",
        prompt_boost: "oil painting watercolor brushstroke canvas",
    },
    StyleSpec {
        key: "style:3d_render",
        id: "3d_render",
        label: "3D & CGI",
        prompt_boost: "3d render octane blender unreal cgi",
    },
    StyleSpec {
        key: "style:cyberpunk",
        id: "cyberpunk",
        label: "Cyberpunk & Sci-Fi",
        prompt_boost: "cyberpunk sci-fi futuristic mecha",
    },
    StyleSpec {
        key: "style:fantasy",
        id: "fantasy",
        label: "Fantasy Concept",
        prompt_boost: "fantasy concept art mythic arcane",
    },
    StyleSpec {
        key: "style:sketch_ink",
        id: "sketch_ink",
        label: "Ink & Sketch",
        prompt_boost: "ink line art charcoal pencil sketch",
    },
    StyleSpec {
        key: "style:comic",
        id: "comic",
        label: "Comic & Pop Art",
        prompt_boost: "comic book graphic novel halftone pop art",
    },
    StyleSpec {
        key: "style:vector_graphic",
        id: "vector_graphic",
        label: "Graphic & Poster",
        prompt_boost: "vector poster typography minimalist graphic",
    },
    StyleSpec {
        key: "style:pixel_retro",
        id: "pixel_retro",
        label: "Pixel & Retro",
        prompt_boost: "pixel art 16bit retro synthwave",
    },
    StyleSpec {
        key: "style:surreal_abstract",
        id: "surreal_abstract",
        label: "Surreal & Abstract",
        prompt_boost: "surreal abstract psychedelic fractal",
    },
    StyleSpec {
        key: "style:sculpture_craft",
        id: "sculpture_craft",
        label: "Craft & Isometric",
        prompt_boost: "isometric clay diorama origami stained glass",
    },
];

/// Contradictory artistic mediums that damp each other to preserve style purity.
const STYLE_OPPOSITION_PAIRS: &[(&str, &str, f32)] = &[
    ("style:photoreal", "style:anime", 0.42),
    ("style:photoreal", "style:pixel_retro", 0.50),
    ("style:photoreal", "style:vector_graphic", 0.45),
    ("style:photoreal", "style:comic", 0.42),
    ("style:photoreal", "style:sketch_ink", 0.40),
    ("style:3d_render", "style:sketch_ink", 0.42),
    ("style:3d_render", "style:painterly", 0.32),
    ("style:anime", "style:painterly", 0.22),
];

const MAX_STYLES_PER_DOC: usize = 2;
const MIN_STYLE_PURITY: f32 = 0.20;

/// Scores a normalized token sequence for raw artistic style/medium evidence,
/// honoring local negation guards ("no", "not", "without").
pub fn score_style_tokens(tokens: &[String], field_weight: f32, out: &mut HashMap<String, f32>) {
    if tokens.is_empty() || field_weight <= 0.0 {
        return;
    }

    // Tier-0: High-precision bigram style phrases (weight 3.0)
    for (idx, pair) in tokens.windows(2).enumerate() {
        let negated = idx > 0 && is_negation_word(&tokens[idx - 1]);
        if let Some(style) = match_style_bigram(&pair[0], &pair[1]) {
            if !negated {
                *out.entry(style.to_string()).or_insert(0.0) += 3.0 * field_weight;
            }
        }
    }

    // Tier-1 / Tier-2 / Tier-3: Graded single-token style signals with negation suppression
    for (idx, tok) in tokens.iter().enumerate() {
        let negated = idx > 0 && is_negation_word(&tokens[idx - 1]);
        if let Some((style, tier_weight)) = match_style_token(tok) {
            if negated {
                if let Some(v) = out.get_mut(style) {
                    *v = (*v - tier_weight * field_weight).max(0.0);
                }
            } else {
                *out.entry(style.to_string()).or_insert(0.0) += tier_weight * field_weight;
            }
        }
    }
}

/// Extracts high-confidence artistic style signals directly from structured retrieval tags
/// (`model_name::...`, `concept_name::...`, `style::...`, and Booru/PixAI structural tags)
/// even when the user's prompt does not explicitly name the rendering medium.
pub fn score_structured_style_tags(tags: &[String], out: &mut HashMap<String, f32>) {
    let mut booru_anime_hits = 0u8;

    for raw in tags {
        let lower = raw.trim().to_ascii_lowercase();
        if lower.is_empty() {
            continue;
        }

        if let Some(val) = lower
            .strip_prefix("model_name::")
            .or_else(|| lower.strip_prefix("concept_name::"))
            .or_else(|| lower.strip_prefix("style::"))
        {
            if val.contains("anima")
                || val.contains("anime")
                || val.contains("niji")
                || val.contains("illustrious")
                || val.contains("pony")
                || val.contains("noobai")
                || val.contains("waifu")
                || val.contains("anything")
                || val.contains("counterfeit")
                || val.contains("manga")
            {
                *out.entry("style:anime".to_string()).or_insert(0.0) += 3.4;
            }
            if val.contains("painterly")
                || val.contains("watercolor")
                || val.contains("oil")
                || val.contains("artful")
                || val.contains("impression")
            {
                *out.entry("style:painterly".to_string()).or_insert(0.0) += 3.2;
            }
            if val.contains("realvis")
                || val.contains("juggernaut")
                || val.contains("epicrealism")
                || val.contains("photon")
                || val.contains("krea")
                || val.contains("photo")
                || val.contains("realism")
            {
                *out.entry("style:photoreal".to_string()).or_insert(0.0) += 2.8;
            }
            if val.contains("3d")
                || val.contains("pixar")
                || val.contains("blender")
                || val.contains("octane")
                || val.contains("cgi")
            {
                *out.entry("style:3d_render".to_string()).or_insert(0.0) += 3.2;
            }
            if val.contains("cyberpunk") || val.contains("sci-fi") || val.contains("mecha") {
                *out.entry("style:cyberpunk".to_string()).or_insert(0.0) += 3.2;
            }
            if val.contains("fantasy") || val.contains("mythic") {
                *out.entry("style:fantasy".to_string()).or_insert(0.0) += 3.0;
            }
            if val.contains("pixel") || val.contains("retro") || val.contains("synthwave") {
                *out.entry("style:pixel_retro".to_string()).or_insert(0.0) += 3.2;
            }
            if val.contains("comic") || val.contains("cartoon") {
                *out.entry("style:comic".to_string()).or_insert(0.0) += 3.2;
            }
            if val.contains("sketch") || val.contains("ink") || val.contains("lineart") {
                *out.entry("style:sketch_ink".to_string()).or_insert(0.0) += 3.2;
            }
            if val.contains("vector") || val.contains("poster") || val.contains("logo") {
                *out.entry("style:vector_graphic".to_string()).or_insert(0.0) += 3.2;
            }
            if val.contains("isometric") || val.contains("clay") || val.contains("diorama") {
                *out.entry("style:sculpture_craft".to_string())
                    .or_insert(0.0) += 3.2;
            }
            continue;
        }

        // Booru / PixAI structural tags (e.g. "1girl", "looking_at_viewer", "ahoge", "thighhighs")
        match lower.as_str() {
            "1girl" | "1boy" | "2girls" | "solo" | "looking_at_viewer" | "ahoge" | "thighhighs"
            | "school_uniform" | "anime_coloring" | "cel_shading" | "bishounen" | "touhou"
            | "genshin_impact" | "vocaloid" => {
                booru_anime_hits = booru_anime_hits.saturating_add(1);
            }
            _ => {}
        }
    }

    // Require >= 2 corroborating Booru tags to avoid false positives on generic "solo" portraits
    if booru_anime_hits >= 2 {
        *out.entry("style:anime".to_string()).or_insert(0.0) +=
            (booru_anime_hits.min(4) as f32) * 1.1;
    }
}

fn is_negation_word(tok: &str) -> bool {
    matches!(tok, "no" | "not" | "without" | "non" | "avoid" | "never")
}

/// Applies opposition damping, L1 purity normalization, and top-2 pruning to raw document style scores.
pub fn finalize_document_styles(raw: HashMap<String, f32>) -> Vec<(String, f32)> {
    if raw.is_empty() {
        return Vec::new();
    }

    let mut damped = raw.clone();
    for &(a, b, factor) in STYLE_OPPOSITION_PAIRS {
        let sa = raw.get(a).copied().unwrap_or(0.0);
        let sb = raw.get(b).copied().unwrap_or(0.0);
        if sa > 0.0 && sb > 0.0 {
            if let Some(va) = damped.get_mut(a) {
                *va = (*va - factor * sb).max(0.0);
            }
            if let Some(vb) = damped.get_mut(b) {
                *vb = (*vb - factor * sa).max(0.0);
            }
        }
    }

    damped.retain(|_, v| *v > 0.30);
    let total: f32 = damped.values().sum();
    if total <= 0.0 {
        return Vec::new();
    }

    let mut scored: Vec<(String, f32)> = damped
        .into_iter()
        .filter_map(|(style, score)| {
            let purity = score / total;
            if purity < MIN_STYLE_PURITY {
                return None;
            }
            let final_weight = purity * (1.0 + (1.0 + score).ln());
            Some((style, final_weight))
        })
        .collect();

    scored.sort_by(|a, b| {
        b.1.partial_cmp(&a.1)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.0.cmp(&b.0))
    });
    scored.truncate(MAX_STYLES_PER_DOC);
    scored
}

/// Convenience helper for query-time organic style detection.
pub fn detect_query_styles(tokens: &[String]) -> Vec<(String, f32)> {
    let mut raw = HashMap::new();
    score_style_tokens(tokens, 1.0, &mut raw);
    finalize_document_styles(raw)
}

fn match_style_bigram(a: &str, b: &str) -> Option<&'static str> {
    match (a, b) {
        // Anime & Manga
        ("anime", "illustration")
        | ("anime", "portrait")
        | ("anime", "girl")
        | ("anime", "boy")
        | ("anime", "character")
        | ("anime", "screencap")
        | ("anime", "aesthetic")
        | ("90", "anime")
        | ("retro", "anime")
        | ("manga", "panel")
        | ("cel", "shade")
        | ("cel", "shaded")
        | ("cel", "shad")
        | ("cell", "shad")
        | ("flat", "color")
        | ("studio", "ghibli")
        | ("makoto", "shinkai")
        | ("kyoto", "animation")
        | ("key", "visual")
        | ("light", "novel")
        | ("visual", "novel") => Some("style:anime"),

        // Photorealistic
        ("studio", "photography")
        | ("portrait", "photography")
        | ("street", "photography")
        | ("street", "photo")
        | ("editorial", "photography")
        | ("fashion", "photography")
        | ("fashion", "editorial")
        | ("photo", "journalism")
        | ("national", "geographic")
        | ("35mm", "film")
        | ("50mm", "lens")
        | ("85mm", "lens")
        | ("kodak", "portra")
        | ("raw", "photo")
        | ("candid", "photo")
        | ("dslr", "photo")
        | ("real", "photo")
        | ("photo", "realistic") => Some("style:photoreal"),

        // Oil & Watercolor
        ("oil", "paint")
        | ("oil", "painting")
        | ("watercolor", "paint")
        | ("watercolor", "painting")
        | ("watercolor", "paper")
        | ("acrylic", "paint")
        | ("acrylic", "painting")
        | ("acrylic", "canvas")
        | ("pastel", "paper")
        | ("digital", "paint")
        | ("digital", "painting")
        | ("fine", "art")
        | ("palette", "knife")
        | ("plein", "air")
        | ("alla", "prima")
        | ("van", "gogh")
        | ("oil", "canvas")
        | ("ukiyo", "e") => Some("style:painterly"),

        // 3D & CGI
        ("3d", "render")
        | ("3d", "model")
        | ("3d", "character")
        | ("3d", "illustration")
        | ("unreal", "engine")
        | ("octane", "render")
        | ("blender", "render")
        | ("ray", "tracing")
        | ("ray", "trac")
        | ("path", "trac")
        | ("ambient", "occlusion")
        | ("global", "illumination")
        | ("subsurface", "scatter")
        | ("blind", "box")
        | ("vinyl", "toy")
        | ("low", "poly")
        | ("pixar", "render") => Some("style:3d_render"),

        // Cyberpunk & Sci-Fi
        ("sci", "fi")
        | ("cyberpunk", "city")
        | ("cyberpunk", "street")
        | ("cyberpunk", "portrait")
        | ("cybernetic", "woman")
        | ("futuristic", "city")
        | ("space", "station")
        | ("neon", "cyberpunk") => Some("style:cyberpunk"),

        // Fantasy Concept
        ("concept", "art")
        | ("dark", "fantasy")
        | ("high", "fantasy")
        | ("fantasy", "art")
        | ("fantasy", "landscape")
        | ("epic", "fantasy")
        | ("matte", "paint")
        | ("matte", "painting") => Some("style:fantasy"),

        // Ink & Sketch
        ("line", "art")
        | ("pencil", "sketch")
        | ("pencil", "draw")
        | ("pencil", "drawing")
        | ("pencil", "paper")
        | ("ink", "draw")
        | ("ink", "drawing")
        | ("ink", "wash")
        | ("ink", "paper")
        | ("charcoal", "draw")
        | ("charcoal", "drawing")
        | ("charcoal", "sketch")
        | ("charcoal", "paper")
        | ("pen", "ink")
        | ("cross", "hatch") => Some("style:sketch_ink"),

        // Comic & Pop Art
        ("comic", "book")
        | ("comic", "strip")
        | ("graphic", "novel")
        | ("pop", "art")
        | ("comic", "panel")
        | ("vintage", "comic")
        | ("superhero", "comic") => Some("style:comic"),

        // Graphic & Poster
        ("vector", "art")
        | ("vector", "illustration")
        | ("flat", "design")
        | ("flat", "vector")
        | ("poster", "design")
        | ("movie", "poster")
        | ("vintage", "poster")
        | ("album", "cover")
        | ("book", "cover")
        | ("tarot", "card")
        | ("coat", "arm")
        | ("logo", "design")
        | ("die", "cut")
        | ("t", "shirt")
        | ("blackboard", "illustration")
        | ("chalkboard", "illustration")
        | ("art", "deco")
        | ("art", "nouveau") => Some("style:vector_graphic"),

        // Pixel & Retro
        ("pixel", "art")
        | ("pixel", "sprite")
        | ("isometric", "pixel")
        | ("8", "bit")
        | ("16", "bit")
        | ("crt", "scanline")
        | ("vhs", "glitch")
        | ("retro", "wave")
        | ("synth", "wave")
        | ("vapor", "wave")
        | ("retro", "futurism") => Some("style:pixel_retro"),

        // Surreal & Abstract
        ("abstract", "art")
        | ("surreal", "art")
        | ("fluid", "art")
        | ("double", "exposure")
        | ("glitch", "art") => Some("style:surreal_abstract"),

        // Craft & Isometric
        ("stain", "glass")
        | ("stained", "glass")
        | ("paper", "cut")
        | ("clay", "render")
        | ("stop", "motion")
        | ("isometric", "room")
        | ("isometric", "view")
        | ("miniature", "diorama")
        | ("wood", "carv")
        | ("wood", "carving") => Some("style:sculpture_craft"),

        _ => None,
    }
}

fn match_style_token(tok: &str) -> Option<(&'static str, f32)> {
    // Tier 1: Primary unmistakable artistic medium / pipeline (2.6)
    let tier1 = match tok {
        "anime" | "manga" | "chibi" | "ghibli" | "shoujo" | "seinen" | "manhwa" | "celshaded"
        | "celshad" | "miyazaki" | "shinkai" | "pixiv" => Some("style:anime"),

        "photorealistic" | "photoreal" | "photorealism" | "hyperrealistic" | "hyperreal"
        | "photograph" | "photography" | "photographic" | "dslr" | "kodak" | "portra"
        | "kodachrome" | "fujifilm" | "velvia" | "hasselblad" | "cinestill" | "leica" | "nikon"
        | "fotografia" => Some("style:photoreal"),

        "watercolor" | "oilpainting" | "impasto" | "gouache" | "impressionist"
        | "impressionism" | "pointillism" | "fauvism" | "baroque" | "renaissance" | "fresco"
        | "ukiyoe" | "monet" | "rembrandt" | "vermeer" | "klimt" | "mucha" | "acuarela"
        | "pintura" => Some("style:painterly"),

        "3d" | "cgi" | "octane" | "blender" | "zbrush" | "cinema4d" | "c4d" | "vray" | "pixar"
        | "redshift" | "keyshot" | "photogrammetry" | "subsurface" | "pbr" => {
            Some("style:3d_render")
        }

        "cyberpunk" | "scifi" | "cybernetic" | "mecha" | "android" | "cyborg" | "bionic"
        | "steampunk" | "solarpunk" | "dieselpunk" => Some("style:cyberpunk"),

        "fantasy" | "arcane" | "mythic" | "mythological" | "medieval" | "dnd" | "eldritch"
        | "fairytale" => Some("style:fantasy"),

        "sketch" | "charcoal" | "lineart" | "sumie" | "etch" | "etching" | "woodcut" | "engrav"
        | "engraving" | "graphite" | "penwork" | "boceto" | "dibujo" => Some("style:sketch_ink"),

        "comic" | "halftone" | "popart" | "cartoon" | "caricature" | "webtoon" | "superhero" => {
            Some("style:comic")
        }

        "vector" | "typography" | "logo" | "emblem" | "badge" | "sticker" | "infographic"
        | "minimalist" | "bauhaus" | "risograph" | "lithograph" | "linocut" | "woodblock"
        | "poster" | "blackboard" | "chalkboard" => Some("style:vector_graphic"),

        "pixel" | "pixelart" | "8bit" | "16bit" | "synthwave" | "vaporwave" | "retrowave"
        | "chiptune" | "sprite" | "gameboy" | "snes" | "atari" | "dither" | "ps1" => {
            Some("style:pixel_retro")
        }

        "surreal" | "surrealism" | "abstract" | "psychedelic" | "fractal" | "kaleidoscope"
        | "cubism" | "dada" | "avantgarde" => Some("style:surreal_abstract"),

        "isometric" | "diorama" | "origami" | "papercraft" | "claymation" | "ceramic"
        | "porcelain" | "embroidery" | "mosaic" | "sculpture" | "marble" | "amigurumi"
        | "kintsugi" | "quilling" | "knolling" | "terrarium" | "shadowbox" => {
            Some("style:sculpture_craft")
        }

        _ => None,
    };
    if let Some(s) = tier1 {
        return Some((s, 2.6));
    }

    // Tier 2: Technique, tool, and strong genre signals (1.45)
    let tier2 = match tok {
        "kawaii" | "waifu" | "vtuber" | "bishoujo" | "otaku" => Some("style:anime"),

        "realistic" | "candid" | "35mm" | "50mm" | "85mm" | "bokeh" | "aperture" | "shutter"
        | "iso" | "telephoto" | "macro" | "editorial" | "polaroid" => Some("style:photoreal"),

        "paint" | "painting" | "painterly" | "brushstroke" | "canvas" | "pastel" | "acrylic"
        | "tempera" | "aquarelle" | "pigment" | "easel" => Some("style:painterly"),

        "render" | "unreal" | "volumetric" | "mesh" | "voxel" | "polygon" | "procedural"
        | "shader" | "houdini" => Some("style:3d_render"),

        "futuristic" | "dystopian" | "hologram" | "holographic" | "spaceship" | "starship"
        | "exosuit" | "robot" | "mech" | "neon" => Some("style:cyberpunk"),

        "dragon" | "wizard" | "sorcerer" | "elf" | "knight" | "paladin" | "castle"
        | "enchanted" | "magical" | "grimoire" | "alchemy" => Some("style:fantasy"),

        "ink" | "pencil" | "pen" | "monochrome" | "stippl" | "stippling" | "crosshatch"
        | "calligraphy" | "doodle" | "blueprint" => Some("style:sketch_ink"),

        "cel" | "speechbubble" | "pulpy" | "storybook" => Some("style:comic"),

        "graphic" | "icon" | "monogram" | "flyer" | "banner" | "brand" | "branding"
        | "geometric" | "silhouette" | "stencil" | "screenprint" => Some("style:vector_graphic"),

        "retro" | "arcade" | "crt" | "vhs" | "cassette" | "lofi" | "nostalgic" => {
            Some("style:pixel_retro")
        }

        "dreamscape" | "hallucination" | "distortion" | "melt" | "melting" | "ethereal"
        | "prism" | "trippy" => Some("style:surreal_abstract"),

        "miniature" | "clay" | "woodcarv" | "woodcarving" | "crochet" | "knitt" | "knitted"
        | "felt" | "glassware" | "terracotta" | "bronze" | "statue" => {
            Some("style:sculpture_craft")
        }

        _ => None,
    };
    if let Some(s) = tier2 {
        return Some((s, 1.45));
    }

    // Tier 3: Subtle medium cues (0.75) — never generic words like "art", "digital", "8k"
    let tier3 = match tok {
        "celshad" | "celshading" | "katana" | "kimono" => Some("style:anime"),
        "camera" | "lens" | "film" | "portrait" | "headshot" => Some("style:photoreal"),
        "oil" | "brush" | "stroke" | "gallery" => Some("style:painterly"),
        "glossy" | "metallic" | "chrome" | "plastic" => Some("style:3d_render"),
        "implant" | "visor" | "laser" | "circuit" => Some("style:cyberpunk"),
        "magic" | "sword" | "armor" | "throne" | "crown" => Some("style:fantasy"),
        "line" | "outline" | "draft" | "paper" => Some("style:sketch_ink"),
        "bold" | "vibrant" | "panel" => Some("style:comic"),
        "text" | "font" | "letter" | "lettering" | "clean" | "flat" => Some("style:vector_graphic"),
        "vintage" | "neon" | "grid" => Some("style:pixel_retro"),
        "float" | "floating" | "cosmic" | "nebula" | "void" => Some("style:surreal_abstract"),
        "craft" | "handmade" | "carv" | "carved" | "woven" => Some("style:sculpture_craft"),
        _ => None,
    };
    tier3.map(|s| (s, 0.75))
}
