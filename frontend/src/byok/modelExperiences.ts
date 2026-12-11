// [LAYER: UI]
import type { ByokChannel } from "../types/micro.ts";
import type { ByokModelGuide, ByokProviderGuide } from "./providers/types.ts";

export type ByokCollectionId =
  | "all"
  | "featured"
  | "photorealism"
  | "typography"
  | "stylized"
  | "creative"
  | "reasoning"
  | "speed"
  | "budget"
  | "local";

export interface ByokCollectionMeta {
  id: ByokCollectionId;
  label: string;
  subtitle: string;
}

export interface ByokSamplePrompt {
  title: string;
  prompt: string;
  target: "create" | "chat";
}

export interface ByokModelDossier {
  speed: "Instant" | "Fast" | "Balanced" | "Deliberate";
  costTier: "Free" | "$" | "$$" | "$$$";
  outputProfile: string;
  collections: ByokCollectionId[];
  shinesAt: [string, string, string];
  watchOutFor: string;
  promptTips: [string, string, string];
  samplePrompts: [ByokSamplePrompt, ByokSamplePrompt];
  suggestedTags: string[];
}

export const IMAGE_COLLECTIONS: ByokCollectionMeta[] = [
  { id: "all", label: "All Models", subtitle: "Complete catalog across 12 image providers" },
  { id: "featured", label: "Editor's Picks", subtitle: "Standout flagships tested for studio craft" },
  { id: "photorealism", label: "Photorealism", subtitle: "Editorial lighting, lenses & tactile materials" },
  { id: "typography", label: "Typography & Design", subtitle: "Posters, packaging & legible letterforms" },
  { id: "stylized", label: "Illustration & Cinema", subtitle: "Concept art, bold color & painterly worlds" },
  { id: "speed", label: "Fast Iteration", subtitle: "Low-latency drafts and multi-variation loops" },
  { id: "local", label: "Self-Hosted", subtitle: "Run locally on your own GPU or custom gateway" },
];

export const TEXT_COLLECTIONS: ByokCollectionMeta[] = [
  { id: "all", label: "All Models", subtitle: "Complete catalog across 14 text AI providers" },
  { id: "featured", label: "Editor's Picks", subtitle: "Best all-around creative directors for Luna" },
  { id: "creative", label: "Art Direction", subtitle: "Taste, framing, color palettes & scene nuance" },
  { id: "reasoning", label: "Deep Reasoning", subtitle: "Multi-constraint briefs & iterative critique" },
  { id: "speed", label: "Sub-Second Speed", subtitle: "LPU & wafer-scale open weights for rapid loops" },
  { id: "budget", label: "High Value", subtitle: "Frontier capability at low per-token pricing" },
  { id: "local", label: "Private & Local", subtitle: "Zero cloud spend on Ollama or custom servers" },
];

const CURATED_DOSSIERS: Record<string, ByokModelDossier> = {
  // ==================== IMAGE MODELS ====================
  "image:openai:gpt-image-2.6-sunburst": {
    speed: "Balanced",
    costTier: "$$",
    outputProfile: "Up to 1536×1024 · 75% prefix-cache discount",
    collections: ["featured", "photorealism", "stylized"],
    shinesAt: [
      "Multi-turn iterative edits where Dreambees locks your stable art-direction prefix for 75% cached-input savings",
      "Balanced editorial lighting, clean human anatomy, and reliable visual hierarchy from a single prompt",
      "Reference-guided composition refinements without losing your core subject or mood",
    ],
    watchOutFor:
      "Changing every composition layer at once resets the prefix cache — tweak one layer at a time for maximum savings.",
    promptTips: [
      "Keep your style and camera framing stable across follow-up turns so Dreambees maximizes cached text & image tokens.",
      "Use concise negative guardrails (e.g. 'no clutter, no harsh flash') rather than long negative lists.",
      "Pair with Dreambees' local style presets to anchor texture and lighting before rendering remotely.",
    ],
    samplePrompts: [
      {
        title: "Sunlit Ceramic Still Life",
        prompt:
          "Hand-thrown stoneware espresso cup on warm travertine ledge, late afternoon window light casting long crisp shadows, 85mm editorial studio photography",
        target: "create",
      },
      {
        title: "Layered Cyberpunk Study",
        prompt:
          "Rain-slicked Tokyo alleyway lantern shop at twilight, warm amber glow against cool teal mist, cinematic 35mm film grain, rich depth of field",
        target: "chat",
      },
    ],
    suggestedTags: ["Prefix-Cached", "Photorealism", "Multi-Turn Edits", "Consistent", "Editorial"],
  },
  "image:openai:gpt-image-2": {
    speed: "Balanced",
    costTier: "$$$",
    outputProfile: "Up to 1536×1024 · Native PNG",
    collections: ["featured", "photorealism", "typography"],
    shinesAt: [
      "High-detail standalone hero frames with complex multi-object spatial relationships",
      "Readable embedded signage, packaging labels, and clean product renders",
      "Faithful adherence to detailed lighting, lens, and color-grading instructions",
    ],
    watchOutFor:
      "Higher per-image token budget than Sunburst on rapid iterative drafts — save for hero shots or final renders.",
    promptTips: [
      "Specify foreground, midground, and background elements in order for crisp depth separation.",
      "Describe exact surface finishes (matte anodized aluminum, brushed linen, smoked glass) for tactile realism.",
      "Put any visible text inside double quotes and note where it sits in the frame.",
    ],
    samplePrompts: [
      {
        title: "Architectural Pavilion",
        prompt:
          "Minimalist cedar and board-formed concrete tea pavilion overlooking a misty cedar valley at dawn, soft diffused overcast light, architectural digest photography",
        target: "create",
      },
      {
        title: "Botanical Perfume Campaign",
        prompt:
          "Amber apothecary glass bottle labeled 'SOLSTICE' resting on damp basalt stone surrounded by wild yuzu peel, dramatic sculpted rim light, macro product photography",
        target: "create",
      },
    ],
    suggestedTags: ["Hero Quality", "Product Design", "Prompt Adherence", "Photorealism"],
  },
  "image:gemini:gemini-nano-banana-3": {
    speed: "Fast",
    costTier: "$",
    outputProfile: "Native multimodal generation · Google AI Studio",
    collections: ["featured", "stylized", "speed"],
    shinesAt: [
      "Vivid, expressive color grading and cohesive visual storytelling across scenes",
      "Fast turnaround for iterative visual exploration directly on an AI Studio key",
      "Playful editorial illustration, product concepts, and vibrant lifestyle imagery",
    ],
    watchOutFor:
      "Can lean saturated unless you explicitly call for muted palettes, film stock, or neutral studio lighting.",
    promptTips: [
      "Anchor your color palette explicitly (e.g., 'muted sage, warm ivory, and charcoal shadows') for restrained results.",
      "Describe the emotional atmosphere alongside the subject to get stronger storytelling compositions.",
      "Great companion for rapid moodboarding before locking final production art.",
    ],
    samplePrompts: [
      {
        title: "Mediterranean Editorial",
        prompt:
          "Sun-washed terracotta courtyard with olive branches casting lacy shadows on lime plaster, linen tablecloth with fresh figs, Kodak Portra 400 warmth",
        target: "create",
      },
      {
        title: "Botanical Risograph",
        prompt:
          "Mid-century botanical print of night-blooming jasmine and brass moth in coral, sage, and ink black risograph halftone on cream cotton paper",
        target: "create",
      },
    ],
    suggestedTags: ["Vibrant Color", "Fast", "Editorial", "Illustration", "Great Value"],
  },
  "image:bfl:flux-3.1-image": {
    speed: "Balanced",
    costTier: "$$",
    outputProfile: "Up to 1344×768 · Native BFL Async API",
    collections: ["featured", "photorealism"],
    shinesAt: [
      "Magazine-grade photographic realism, skin texture, fabric weave, and natural optics",
      "Subtle atmospheric lighting — overcast skylights, golden hour haze, and tungsten bounce",
      "Clean architectural lines and realistic camera depth of field without over-processed HDR look",
    ],
    watchOutFor:
      "Async job polling adds a couple seconds of handoff latency compared to synchronous endpoints.",
    promptTips: [
      "Write prompts like a director of photography: name the lens (50mm f/1.8), light direction, and time of day.",
      "Avoid buzzwords like '8k masterpiece' — concrete material & lighting cues produce far cleaner frames.",
      "Use 16:9 or 3:4 aspect ratios to unlock FLUX 3.1's strongest cinematic framing.",
    ],
    samplePrompts: [
      {
        title: "Editorial Portrait in Natural Light",
        prompt:
          "Candid portrait of a ceramicist in a sunlit industrial studio wearing a dusty indigo apron, soft north-facing window light, 85mm medium format film photograph",
        target: "create",
      },
      {
        title: "Nordic Timber Cabin",
        prompt:
          "Charred shou sugi ban timber cabin nestled in a snowy birch forest at blue hour, warm interior hearth light glowing through tall windows, 35mm architectural photograph",
        target: "create",
      },
    ],
    suggestedTags: ["Photorealism", "Natural Lighting", "Portraits", "Architecture", "Editorial"],
  },
  "image:bfl:flux-3-image": {
    speed: "Fast",
    costTier: "$",
    outputProfile: "Up to 1344×768 · Native BFL Async API",
    collections: ["photorealism", "speed"],
    shinesAt: [
      "Dependable photorealistic framing and crisp textures at lower per-image spend than 3.1",
      "Consistent lighting continuity when generating series of related scenes",
      "Clean studio product shots and architectural interiors",
    ],
    watchOutFor: "Slightly less micro-texture nuance than FLUX 3.1 on extreme macro close-ups.",
    promptTips: [
      "Lead with subject + setting + light source in the first 15 words.",
      "Specify exact camera distance (wide establishing shot vs waist-up portrait) to prevent cropping surprises.",
      "Pair with Dreambees' locked lighting layer when iterating across variations.",
    ],
    samplePrompts: [
      {
        title: "Minimalist Audio Hardware",
        prompt:
          "Brushed aluminum portable field recorder with tactile knurled dials on a dark walnut desk, soft overhead softbox lighting, industrial design studio photo",
        target: "create",
      },
      {
        title: "Coastal Fog Pier",
        prompt:
          "Weathered cedar fishing pier disappearing into silver coastal morning fog, calm glassy water reflections, minimalist fine-art landscape photography",
        target: "create",
      },
    ],
    suggestedTags: ["Balanced Cost", "Photorealism", "Clean Framing", "Product"],
  },
  "image:ideogram:ideogram-v3-quality": {
    speed: "Balanced",
    costTier: "$$",
    outputProfile: "Native Ideogram v3 · Magic Prompt AUTO",
    collections: ["featured", "typography", "stylized"],
    shinesAt: [
      "Industry-leading legible typography for posters, album covers, book jackets, and signage",
      "Graphic design hierarchy, clean Swiss-inspired layouts, and tactile print finishes",
      "Seamless blending of letterforms into physical materials (neon, foil stamp, screenprint, ceramics)",
    ],
    watchOutFor:
      "Keep quoted text concise (2–8 words per block) for near-100% spelling accuracy on first pass.",
    promptTips: [
      "Wrap every exact word you want rendered inside double quotes and describe its typographic style (bold condensed serif, stencil, hand-lettered).",
      "Name the print medium (letterpress on cotton stock, matte risograph, embossed linen hardcover) to elevate texture.",
      "Specify composition margins and negative space so titles breathe cleanly.",
    ],
    samplePrompts: [
      {
        title: "Swiss Exhibition Poster",
        prompt:
          "Minimalist Swiss exhibition poster reading 'NOVA ARCHITECTURE 2026' in crisp bold grotesk typography above an abstract warm terracotta and charcoal geometric arch, heavy matte paper grain",
        target: "create",
      },
      {
        title: "Coffee Roaster Packaging",
        prompt:
          "Editorial studio photo of a kraft coffee bag printed with 'HIGHLAND ROAST' in clean serif lettering and a delicate gold sun emblem, resting on dark slate, soft side light",
        target: "create",
      },
    ],
    suggestedTags: ["Typography", "Posters", "Packaging", "Graphic Design", "Logo Craft"],
  },
  "image:ideogram:ideogram-v3-turbo": {
    speed: "Instant",
    costTier: "$",
    outputProfile: "Native Ideogram v3 · TURBO speed",
    collections: ["typography", "speed"],
    shinesAt: [
      "Rapid graphic-design and poster layout exploration before rendering final Quality art",
      "Fast logo, badge, and title-card thumbnails with surprisingly crisp text",
      "Budget-friendly high-volume visual ideation",
    ],
    watchOutFor: "Switch to Ideogram v3 Quality for final print-resolution surface textures and fine serif detail.",
    promptTips: [
      "Use Turbo to test 4–5 poster layouts quickly, then switch to Quality once your layout locks.",
      "Keep color palettes to 2–3 named colors for sharpest graphic impact.",
      "Always quote exact display text cleanly.",
    ],
    samplePrompts: [
      {
        title: "Vinyl Sleeve Concept",
        prompt:
          "Square vinyl record cover reading 'MIDNIGHT ECHO' in sleek white sans-serif over a moody deep navy and coral gradient horizon, subtle analog sleeve texture",
        target: "create",
      },
      {
        title: "Cafe Signage Mockup",
        prompt:
          "Enamel sidewalk sign outside a sunlit brick bakery reading 'FRESH SOURDOUGH' in warm cream lettering on forest green metal",
        target: "create",
      },
    ],
    suggestedTags: ["Fast Drafts", "Typography", "Thumbnails", "Low Cost"],
  },
  "image:stability:stable-image-ultra": {
    speed: "Balanced",
    costTier: "$$",
    outputProfile: "Stability v2beta · Direct PNG multipart",
    collections: ["featured", "photorealism", "stylized"],
    shinesAt: [
      "Rich atmospheric worlds, dramatic chiaroscuro lighting, and painterly cinematic detail",
      "Lush natural environments — misty mountains, botanical greenhouses, and coastal storms",
      "High-contrast fine-art texture with strong depth and scale",
    ],
    watchOutFor:
      "Consumes more Stability credits per frame than Stable Image Core — pair Core for drafts and Ultra for finals.",
    promptTips: [
      "Describe light quality and atmosphere vividly (volumetric shafts, wet cobblestone reflections, golden dust motes).",
      "Name classical art mediums or film stocks when seeking stylized painterly finishes.",
      "Keep aspect ratios aligned with your subject (16:9 for landscapes, 3:4 for tall interiors).",
    ],
    samplePrompts: [
      {
        title: "Glasshouse Conservatory",
        prompt:
          "Victorian ironwork botanical conservatory filled with giant monstera and orchids during a soft rainstorm, humid glass condensation, shafts of emerald daylight, cinematic photograph",
        target: "create",
      },
      {
        title: "Alpine Observatory",
        prompt:
          "Solitary stone astronomical observatory perched on a jagged alpine ridge above a sea of clouds at sunrise, crisp cold amber light, epic wide-angle landscape",
        target: "create",
      },
    ],
    suggestedTags: ["Atmosphere", "Landscapes", "Fine Art", "Cinematic", "High Detail"],
  },
  "image:fal:fal-ai/flux-2-pro": {
    speed: "Fast",
    costTier: "$$",
    outputProfile: "fal.run Direct API · Low-latency GPU fleet",
    collections: ["featured", "photorealism", "speed"],
    shinesAt: [
      "Consistently fast FLUX.2 Pro turnaround on fal's dedicated serverless GPU infrastructure",
      "Clean, reliable photographic framing and product staging without polling overhead",
      "Pay-per-megapixel transparency with predictable latency",
    ],
    watchOutFor: "Uses `key_id:key_secret` Key auth — make sure you paste the entire colon-separated token.",
    promptTips: [
      "Great daily driver when you want FLUX photographic realism with snappy interactive response times.",
      "Use 1:1 or 4:3 for crisp studio compositions; 16:9 for widescreen concept stills.",
      "Keep subject + environment + light source concise and concrete.",
    ],
    samplePrompts: [
      {
        title: "Mid-Century Living Room",
        prompt:
          "Sun-drenched mid-century living room with warm teak credenza, bouclé armchair, and tall fiddle-leaf fig, afternoon sunbeams across oak parquet, architectural photography",
        target: "create",
      },
      {
        title: "Artisan Watch Macro",
        prompt:
          "Macro studio shot of a brushed titanium mechanical watch with deep forest green dial resting on dark slate, crisp specular highlights, 100mm macro lens",
        target: "create",
      },
    ],
    suggestedTags: ["Low Latency", "Photorealism", "FLUX", "Reliable"],
  },
  "image:replicate:black-forest-labs/flux-2-pro": {
    speed: "Fast",
    costTier: "$$",
    outputProfile: "Replicate Predictions · Synchronous wait=60",
    collections: ["photorealism", "speed"],
    shinesAt: [
      "One unified r8_ token across FLUX.2 Pro, Ideogram v3, and SD 3.5 without managing 3 vendor accounts",
      "Clean synchronous predictions via `Prefer: wait=60` with instant PNG URLs",
      "Easy swapping to any community or fine-tuned Replicate `owner/model` slug in Advanced",
    ],
    watchOutFor: "Cold starts can occasionally add 2–4 seconds on less popular community slugs.",
    promptTips: [
      "Use Replicate when you want to test FLUX, Ideogram, and SD 3.5 side by side under a single bill.",
      "Paste any Replicate `owner/model` slug into Advanced override to run custom LoRAs or community checkpoints.",
      "Stick to `1:1`, `16:9`, or `3:4` aspect ratios for universal compatibility across Replicate models.",
    ],
    samplePrompts: [
      {
        title: "Kyoto Rainy Teahouse",
        prompt:
          "Quiet wooden Kyoto teahouse entrance glowing warmly in evening rain, wet stone stepping path reflecting paper lanterns, 50mm candid film photograph",
        target: "create",
      },
      {
        title: "Desert Brutalist Villa",
        prompt:
          "Sculptural sand-colored concrete desert villa casting razor-sharp geometric shadows under clear late-afternoon Mojave sun, architectural photography",
        target: "create",
      },
    ],
    suggestedTags: ["Single Bill", "Multi-Lab", "FLUX", "Custom Slugs"],
  },
  "image:xai:grok-imagine-image-2.0": {
    speed: "Fast",
    costTier: "$$",
    outputProfile: "xAI Images API · OpenAI-compatible",
    collections: ["stylized", "photorealism", "speed"],
    shinesAt: [
      "Bold cinematic contrast, dramatic rim lighting, and vivid sci-fi or editorial storytelling",
      "Fast generation speed directly from your xAI Console key",
      "Dynamic camera angles and expressive mood interpretation",
    ],
    watchOutFor: "Naturally favors punchy contrast — specify 'soft diffused light' if you want a quieter pastel look.",
    promptTips: [
      "Lean into dramatic lighting terms (chiaroscuro, sodium-vapor night glow, backlit mist) to get signature frames.",
      "Pair with Grok 4.7 on AI Text Models BYOK for cohesive xAI-native creative direction.",
      "Concise, vivid visual verbs outperform long comma-separated tag lists.",
    ],
    samplePrompts: [
      {
        title: "Orbital Greenhouse",
        prompt:
          "Curved glass hydroponic garden aboard a serene orbital station overlooking Earth's twilight horizon, warm grow-lamp bokeh against deep cobalt space, cinematic wide frame",
        target: "create",
      },
      {
        title: "Nocturnal Diner",
        prompt:
          "Chrome retro desert diner glowing amber and coral at midnight under a star-filled sky, classic sedan parked outside, 35mm anamorphic cinema still",
        target: "create",
      },
    ],
    suggestedTags: ["Cinematic", "Bold Lighting", "Fast", "Sci-Fi"],
  },
  "image:litellm:flux-2-dev": {
    speed: "Balanced",
    costTier: "Free",
    outputProfile: "Self-hosted localhost:4000 · Zero API fees",
    collections: ["local", "budget"],
    shinesAt: [
      "Zero per-image cloud cost when running FLUX.2 Dev locally on your own workstation GPU",
      "Complete local privacy — prompts and outputs never leave your LAN",
      "Flexible routing through LiteLLM to local ComfyUI, Diffusers, or team GPU servers",
    ],
    watchOutFor: "Requires a local proxy running on localhost:4000 (or your custom LAN URL in Advanced).",
    promptTips: [
      "Verify your local server responds to `GET /v1/models` with the Test button before starting a session.",
      "Use concise 1–2 sentence visual briefs for cleanest local open-weights adherence.",
      "Pair with Ollama Gemma 4 on AI Text Models BYOK for a 100% offline studio stack.",
    ],
    samplePrompts: [
      {
        title: "Offline Studio Sketch",
        prompt:
          "Ink and watercolor architectural sketch of a hillside bookstore with arched windows and terracotta roof tiles on textured cold-press paper",
        target: "create",
      },
      {
        title: "Local Product Lighting Test",
        prompt:
          "Matte ceramic pour-over kettle on pale ash wood counter, soft morning window light, clean Scandinavian minimalism",
        target: "create",
      },
    ],
    suggestedTags: ["Free Local", "Private", "Zero Cloud Cost", "Self-Hosted"],
  },

  // ==================== AI TEXT MODELS ====================
  "text:openai:gpt-6-luna": {
    speed: "Fast",
    costTier: "$$",
    outputProfile: "OpenAI /v1/responses · Structured Luna JSON",
    collections: ["featured", "creative"],
    shinesAt: [
      "Built specifically for Dreambees' composition layer architecture — respects locked layers automatically",
      "Crisp, actionable 2–3 sentence art direction without verbose filler",
      "Seamless escalation alongside free local Traditional ML for repeatable style/mood commands",
    ],
    watchOutFor: "Pair with GPT-6.2 Astra if you want long-form worldbuilding or deeply analytical critiques.",
    promptTips: [
      "Ask open-ended creative questions in Chat ('what lighting and lens would elevate this scene?') to trigger Luna.",
      "Lock any composition layer you want to preserve before asking for bold style pivots.",
      "Routine commands like `/style watercolor` stay free on local ML so you only spend tokens when creative judgment matters.",
    ],
    samplePrompts: [
      {
        title: "Elevate Scene Lighting",
        prompt:
          "What lighting direction, lens choice, and color contrast would turn a quiet rainy bookstore exterior into an unforgettable editorial shot?",
        target: "chat",
      },
      {
        title: "Cohesive Series Direction",
        prompt:
          "Help me design a 3-part visual series around brutalist desert architecture at dawn, noon, and blue hour while keeping the material palette unified.",
        target: "chat",
      },
    ],
    suggestedTags: ["Native Luna", "Art Direction", "Concise", "Layer-Aware"],
  },
  "text:anthropic:claude-sonnet-5-5": {
    speed: "Fast",
    costTier: "$$",
    outputProfile: "Native Anthropic /v1/messages · x-api-key",
    collections: ["featured", "creative", "reasoning"],
    shinesAt: [
      "Exceptional aesthetic taste — articulates lighting, materiality, and framing like a seasoned art director",
      "Clean, disciplined JSON layer updates without drifting away from your locked constraints",
      "Ideal everyday balance of depth, warmth, and fast conversational turnaround",
    ],
    watchOutFor: "Uses Anthropic's native `x-api-key` header — Dreambees configures it automatically.",
    promptTips: [
      "Share your mood or reference aesthetic in plain language; Sonnet 5.5 translates abstract vibes into concrete camera & lighting directions.",
      "Ask for 3 contrasting art-direction paths when you feel stuck on a concept.",
      "Upgrade to Claude 5.5 Opus for multi-layered storytelling briefs or Fable 5.2 for character worlds.",
    ],
    samplePrompts: [
      {
        title: "Editorial Art Critique",
        prompt:
          "My ceramic still-life feels a bit flat and sterile. Suggest specific changes to lighting angle, surface texture, and framing to give it tactile warmth.",
        target: "chat",
      },
      {
        title: "Style Pivot Exploration",
        prompt:
          "Translate a nocturnal harbor scene into three distinct visual traditions: Japanese woodblock print, 1970s cinema still, and contemporary architectural photography.",
        target: "chat",
      },
    ],
    suggestedTags: ["Editorial Taste", "Art Direction", "Balanced", "Warm Copy"],
  },
  "text:anthropic:claude-opus-5-5": {
    speed: "Deliberate",
    costTier: "$$$",
    outputProfile: "Native Anthropic /v1/messages · Flagship depth",
    collections: ["featured", "creative", "reasoning"],
    shinesAt: [
      "Deepest creative reasoning for complex multi-subject staging, historical accuracy, and visual storytelling",
      "Nuanced critique that spots subtle tonal clashes and compositional weak points",
      "Exceptional consistency across long multi-turn concept-development sessions",
    ],
    watchOutFor: "Higher token cost and slightly slower than Sonnet 5.5 — ideal for flagship direction, not quick micro-tweaks.",
    promptTips: [
      "Bring your toughest creative briefs where mood, architecture, wardrobe, and light all need to harmonize.",
      "Lock your subject layer and ask Opus to re-stage the environment and lighting with cinema-grade precision.",
      "Let Dreambees' automatic ML offload handle simple style swaps so Opus tokens stay focused on high-value turns.",
    ],
    samplePrompts: [
      {
        title: "Cinematic Staging Plan",
        prompt:
          "Design an atmospheric dusk courtyard scene inspired by Wong Kar-wai and Mediterranean modernism, balancing color temperature between neon interior and indigo twilight.",
        target: "chat",
      },
      {
        title: "Visual Brand Direction",
        prompt:
          "Critique how to unify typography, material finishes, and studio lighting across a boutique botanical fragrance campaign.",
        target: "chat",
      },
    ],
    suggestedTags: ["Flagship Depth", "Storytelling", "Nuanced Critique", "Cinema"],
  },
  "text:gemini:gemini-4-neon": {
    speed: "Fast",
    costTier: "$",
    outputProfile: "Google AI Studio · Gemini 4 Multimodal",
    collections: ["featured", "creative", "budget"],
    shinesAt: [
      "Strong multimodal awareness of color theory, composition geometry, and cultural visual styles",
      "Fast response speeds with generous Google AI Studio developer tier pricing",
      "Great single-key pairing when also using Nano Banana 3 on Image Models BYOK",
    ],
    watchOutFor: "For heavy multi-constraint analytical briefs, switch to Gemini 4 Carbon.",
    promptTips: [
      "Reuse your same Google AI Studio `AIza...` key across both Image and Text BYOK if you want a unified Google stack.",
      "Ask for concrete palette hex cues or historical design movements to unlock rich visual specificity.",
      "Try Gemini 4 Hydrogen when you want near-instant low-cost brainstorming.",
    ],
    samplePrompts: [
      {
        title: "Color Palette Harmony",
        prompt:
          "Suggest a restrained 4-color editorial palette and natural lighting setup for a coastal architectural interior that feels calm rather than clinical.",
        target: "chat",
      },
      {
        title: "Composition Geometry",
        prompt:
          "How should I frame a solitary cyclist on a misty mountain switchback to emphasize immense vertical scale?",
        target: "chat",
      },
    ],
    suggestedTags: ["Multimodal", "Great Value", "Fast", "Color Sense"],
  },
  "text:deepseek:deepseek-flash": {
    speed: "Fast",
    costTier: "$",
    outputProfile: "DeepSeek V4 API · High-efficiency reasoning",
    collections: ["featured", "budget", "reasoning"],
    shinesAt: [
      "Remarkable reasoning and structured prompting quality at ultra-low per-token cost",
      "Clean adherence to Dreambees' JSON layer schema with zero wasted prose",
      "Ideal everyday choice for creators who iterate heavily in Chat without watching token burn",
    ],
    watchOutFor: "Legacy `deepseek-chat` slugs are retired — Dreambees uses current V4 `deepseek-flash` and `deepseek-v4-pro`.",
    promptTips: [
      "Use DeepSeek Flash for rapid multi-turn prompt architecture and step up to DeepSeek V4 Pro for deep critiques.",
      "Give explicit structural goals ('tighten framing, warm up key light, keep subject locked') for crisp layer patches.",
      "Pairs well with budget-friendly image models like Nano Banana 3 or FLUX.2 Dev.",
    ],
    samplePrompts: [
      {
        title: "Structured Prompt Refinement",
        prompt:
          "Tighten my prompt for an industrial Kyoto coffee bar so the lighting, materials, and camera angle feel cohesive and uncluttered.",
        target: "chat",
      },
      {
        title: "Compare Mood Directions",
        prompt:
          "Give me two contrasting lighting directions for a desert glass pavilion: tranquil pre-dawn mist vs dramatic harsh midday geometry.",
        target: "chat",
      },
    ],
    suggestedTags: ["Budget Frontier", "Structured", "Fast", "V4"],
  },
  "text:groq:openai/gpt-oss-120b": {
    speed: "Instant",
    costTier: "$",
    outputProfile: "Groq LPU · Hundreds of tokens/sec",
    collections: ["featured", "speed", "budget"],
    shinesAt: [
      "Near-instant replies on Groq's custom LPU hardware — feels completely synchronous inside Chat",
      "Strong 120B open-weights capability for structured visual critiques and prompt rewrites",
      "Generous developer tier for rapid studio iteration",
    ],
    watchOutFor: "For poetic or ultra-nuanced literary voice, Claude 5.5 or Mistral Large 4 feel warmer.",
    promptTips: [
      "Ideal for high-tempo brainstorming where sub-second feedback keeps you in creative flow.",
      "Ask direct, concrete art-direction questions to get sharp, scannable suggestions immediately.",
      "Switch to `qwen/qwen3.8-27b` if you want crisp multilingual visual vocabulary.",
    ],
    samplePrompts: [
      {
        title: "Rapid Prompt Variants",
        prompt:
          "Give me 3 crisp camera and lighting variations for a vintage alpine railway station in falling snow.",
        target: "chat",
      },
      {
        title: "Clean Up Cluttered Prompt",
        prompt:
          "Distill this messy idea into clean subject, environment, lighting, and framing layers: futuristic cozy greenhouse library floating over clouds at sunset.",
        target: "chat",
      },
    ],
    suggestedTags: ["Instant LPU", "Sub-Second", "Open Weights", "Flow State"],
  },
  "text:cerebras:gpt-oss-120b": {
    speed: "Instant",
    costTier: "$",
    outputProfile: "Cerebras Wafer-Scale · Sub-second inference",
    collections: ["speed", "budget"],
    shinesAt: [
      "Blistering wafer-scale inference latency for full-size 120B open-weight reasoning",
      "Smooth, instant multi-turn prompt crafting with zero waiting spinner fatigue",
      "Clean OpenAI-compatible endpoint with `csk-` API keys",
    ],
    watchOutFor: "Keep custom model slugs matched exactly to Cerebras' active catalog (GPT-OSS 120B, Qwen 3.8 27B, Gemma 4 31B).",
    promptTips: [
      "Use Cerebras when speed is your #1 priority during live creative sessions.",
      "Try `gemma-4-31b` on Cerebras for brisk, natural conversational brainstorming.",
      "Combine with fal.ai on Image Models BYOK for the fastest end-to-end cloud studio loop.",
    ],
    samplePrompts: [
      {
        title: "Lightning Moodboard Brief",
        prompt:
          "Suggest 4 distinct editorial lighting moods for a minimalist Scandinavian pottery studio.",
        target: "chat",
      },
      {
        title: "Lens & Depth Advice",
        prompt:
          "Which focal length and framing will make a small nocturnal ramen counter feel intimate yet cinematic?",
        target: "chat",
      },
    ],
    suggestedTags: ["Wafer-Scale", "Sub-Second", "Open Weights", "Snappy"],
  },
  "text:openrouter:openai/gpt-6-luna": {
    speed: "Fast",
    costTier: "$$",
    outputProfile: "OpenRouter Gateway · Multi-lab single key",
    collections: ["featured", "creative"],
    shinesAt: [
      "Access GPT-6, Claude 5.5 Opus, Gemini 4 Neon, and dozens more with one unified `sk-or-` wallet",
      "Zero friction comparing models from different labs right inside Dreambees",
      "Automatic attribution headers and clean fallback visibility",
    ],
    watchOutFor: "Adds a small routing hop compared to direct lab endpoints, though latency stays very low.",
    promptTips: [
      "Best starting point if you want to audition OpenAI, Anthropic, and Google models before committing to one lab.",
      "Use OpenRouter's `provider/model` slugs cleanly in the model selector or Advanced override.",
      "Pair with OpenRouter Images if you want one unified balance across both Image and Text BYOK.",
    ],
    samplePrompts: [
      {
        title: "Cross-Style Direction",
        prompt:
          "Reimagine a sunlit conservatory cafe as both a Wes Anderson symmetrical frame and a moody Nordic architectural photograph.",
        target: "chat",
      },
      {
        title: "Layer Critique",
        prompt:
          "Review my current composition layers and suggest the single highest-impact lighting improvement.",
        target: "chat",
      },
    ],
    suggestedTags: ["One Wallet", "Multi-Lab", "Flexible", "Comparison"],
  },
  "text:ollama:gemma4": {
    speed: "Fast",
    costTier: "Free",
    outputProfile: "Local Ollama localhost:11434 · 100% private",
    collections: ["featured", "local", "budget"],
    shinesAt: [
      "Completely free and private — every creative chat turn runs locally on your Mac/PC GPU",
      "Fast, articulate art direction on Apple Silicon with zero API quotas or rate limits",
      "Works offline alongside Dreambees' zero-LLM Traditional ML shard index",
    ],
    watchOutFor: "Make sure `ollama serve` is running and you have pulled the tag (`ollama pull gemma4`) before testing.",
    promptTips: [
      "Run `ollama pull gemma4` in Terminal, then click Test connection to verify your local catalog.",
      "Step up to `qwen3.8:27b-q4_K_M` if you have 24GB+ unified memory for deeper prompt craftsmanship.",
      "Enter `ollama` as a placeholder token to activate local routing.",
    ],
    samplePrompts: [
      {
        title: "Offline Creative Direction",
        prompt:
          "Suggest a warm autumn lighting setup and focal length for a wooden cabin library overlooking misty pines.",
        target: "chat",
      },
      {
        title: "Refine Composition Locally",
        prompt:
          "How can I add depth and visual storytelling to a minimalist ceramic still life without crowding the frame?",
        target: "chat",
      },
    ],
    suggestedTags: ["Free Local", "100% Private", "Offline", "Apple Silicon"],
  },
};

/**
 * Resolves a rich App Store Model Experience Dossier for any `(channel, providerId, model)`
 * with curated model-specific craft data and intelligent fallback synthesis for custom slugs.
 */
export function resolveModelDossier(
  channel: ByokChannel,
  providerId: string,
  model: ByokModelGuide,
  providerGuide: ByokProviderGuide,
): ByokModelDossier {
  const exactKey = `${channel}:${providerId}:${model.id}`;
  if (CURATED_DOSSIERS[exactKey]) {
    return CURATED_DOSSIERS[exactKey];
  }

  const modelLower = `${model.role} ${model.label} ${model.summary}`.toLowerCase();
  const isLocal = providerGuide.tier === "local_custom";
  const isFast =
    modelLower.includes("fast") ||
    modelLower.includes("turbo") ||
    modelLower.includes("instant") ||
    modelLower.includes("flash") ||
    modelLower.includes("rapid") ||
    modelLower.includes("sub-second") ||
    modelLower.includes("haiku") ||
    modelLower.includes("hydrogen") ||
    modelLower.includes("light");
  const isFlagship =
    modelLower.includes("flagship") ||
    modelLower.includes("opus") ||
    modelLower.includes("max") ||
    modelLower.includes("ultra") ||
    modelLower.includes("pro") ||
    modelLower.includes("quality") ||
    modelLower.includes("recommended");

  const speed: ByokModelDossier["speed"] =
    modelLower.includes("instant") || modelLower.includes("turbo")
      ? "Instant"
      : isFast
        ? "Fast"
        : modelLower.includes("opus") || modelLower.includes("reasoning")
          ? "Deliberate"
          : "Balanced";

  const costTier: ByokModelDossier["costTier"] = isLocal
    ? "Free"
    : modelLower.includes("budget") ||
        modelLower.includes("value") ||
        modelLower.includes("flash") ||
        modelLower.includes("dev") ||
        modelLower.includes("small") ||
        modelLower.includes("compact") ||
        modelLower.includes("low-credit") ||
        modelLower.includes("low-cost") ||
        modelLower.includes("economical") ||
        modelLower.includes("rapid") ||
        modelLower.includes("haiku") ||
        modelLower.includes("hydrogen") ||
        modelLower.includes("scout")
      ? "$"
      : modelLower.includes("opus") ||
          modelLower.includes("max") ||
          modelLower.includes("ultra") ||
          modelLower.includes("peak fidelity")
        ? "$$$"
        : "$$";

  const collections: ByokCollectionId[] = [];
  if (isLocal) collections.push("local");
  if (isFast) collections.push("speed");
  if (costTier === "$" || costTier === "Free") collections.push("budget");

  if (channel === "image") {
    if (modelLower.includes("typograph") || modelLower.includes("poster")) collections.push("typography");
    if (modelLower.includes("photo") || modelLower.includes("flux") || modelLower.includes("ultra")) {
      collections.push("photorealism");
    }
    if (
      modelLower.includes("styliz") ||
      modelLower.includes("illustrat") ||
      modelLower.includes("cinema") ||
      modelLower.includes("expressive")
    ) {
      collections.push("stylized");
    }
    if (collections.length === 0) collections.push("photorealism");
  } else {
    if (modelLower.includes("reason") || modelLower.includes("magistral") || modelLower.includes("astra")) {
      collections.push("reasoning");
    }
    if (
      modelLower.includes("art") ||
      modelLower.includes("story") ||
      modelLower.includes("creative") ||
      modelLower.includes("balanced") ||
      isFlagship
    ) {
      collections.push("creative");
    }
    if (collections.length === 0) collections.push("creative");
  }

  return {
    speed,
    costTier,
    outputProfile: `${providerGuide.billingHint} · ${model.role}`,
    collections: Array.from(new Set(collections)),
    shinesAt: [
      model.summary,
      `${providerGuide.bestFor} without changing your Dreambees studio workflow`,
      channel === "image"
        ? "Grounded automatically by Dreambees' local Traditional ML visual corpus before rendering"
        : "Pairs with Dreambees' automatic local ML offload so tokens focus on creative direction",
    ],
    watchOutFor: isLocal
      ? "Make sure your local endpoint is running and reachable from this machine before starting a session."
      : "Use Test connection after saving your key to verify that your account has access to this exact model ID.",
    promptTips:
      channel === "image"
        ? [
            "Lead with your primary subject, setting, and light direction in clear natural sentences.",
            "Choose an explicit aspect ratio (1:1, 16:9, 3:4) to match your target composition.",
            "Lock layers you like in Chat so follow-up tweaks stay anchored to your hero frame.",
          ]
        : [
            "Ask open-ended art-direction questions ('how should I light and frame this?') for the richest guidance.",
            "Lock individual layers (subject, style, mood) when you want targeted refinements without drift.",
            "Keep repeatable commands like `/style` or `/ratio` short — local ML handles them instantly for $0.00.",
          ],
    samplePrompts:
      channel === "image"
        ? [
            {
              title: "Editorial Studio Study",
              prompt:
                "Sculpted ceramic vase with dried eucalyptus on warm travertine stone, soft late-afternoon window light, 85mm editorial studio photograph",
              target: "create",
            },
            {
              title: "Atmospheric Scene",
              prompt:
                "Quiet lantern-lit bookshop window on a rain-slicked cobblestone corner at dusk, warm amber interior contrast, 35mm cinematic film still",
              target: "chat",
            },
          ]
        : [
            {
              title: "Lighting & Framing Direction",
              prompt:
                "Suggest a cohesive lighting setup, lens focal length, and color palette to elevate a minimalist coastal timber interior.",
              target: "chat",
            },
            {
              title: "Three Visual Variations",
              prompt:
                "Propose three distinct stylistic interpretations of a nocturnal mountain observatory while preserving a calm, restrained mood.",
              target: "chat",
            },
          ],
    suggestedTags:
      channel === "image"
        ? [model.role, speed, isLocal ? "Local" : "Cloud", "Consistent", "Editorial"]
        : [model.role, speed, isLocal ? "Local" : "Reasoning", "Art Direction", "Helpful"],
  };
}
