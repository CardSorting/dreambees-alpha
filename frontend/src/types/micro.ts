// [LAYER: UI]

export interface ScoreBreakdown {
  bm25_score: number;
  cosine_score: number;
  concept_score: number;
  bigram_score: number;
  fuzzy_score: number;
  style_score?: number;
  mood_score?: number;
  completeness_prior: number;
  raw_total: number;
  likeness_pct: number;
  query_coverage_pct: number;
  dedup_cluster_size: number;
  matched_terms: string[];
  matched_concepts: string[];
  matched_bigrams: string[];
  matched_fuzzy_terms: string[];
}

export interface WeightedInferenceCandidate {
  rank: number;
  shard_id: number;
  image_id: string;
  creation_id: string;
  original_url: string;
  object_path: string;
  source_provider: string;
  canonical_description: string;
  original_prompt: string | null;
  tags_preview: string[];
  source_count: number;
  score: number;
  likeness_pct: number;
  breakdown: ScoreBreakdown;
}

export interface MicroTraceStep {
  step_id: string;
  phase: string;
  status: string;
  label: string;
  detail: string;
  duration_ms: number;
  timestamp_ms: number;
}

export type HybridExecutionMode = "hybrid" | "local_ml" | "sunburst";
export type LunaEscalationPolicy = "auto" | "always" | "off";
export type ByokChannel = "image" | "text";
export type ByokProviderCategory = "cloud" | "gateway" | "local";
export type ByokWireProtocol =
  | "open_ai_images"
  | "open_ai_responses"
  | "open_ai_chat"
  | "anthropic_messages"
  | "gemini_open_ai"
  | "bfl_flux"
  | "fal_run"
  | "replicate_predictions"
  | "ideogram_v3"
  | "stability_v2_beta";
export type ByokAuthScheme =
  | "bearer"
  | "anthropic_api_key"
  | "bfl_x_key"
  | "fal_key"
  | "ideogram_api_key";
export type ByokCircuitState = "closed" | "degraded" | "open";

export interface ByokProviderHealth {
  provider_id: string;
  circuit_state: ByokCircuitState;
  success_count: number;
  failure_count: number;
  consecutive_failures: number;
  avg_latency_ms: number | null;
  last_error: string | null;
  last_success_at: string | null;
  last_failure_at: string | null;
  retry_after_secs: number | null;
}
export type ByokKeySource = "none" | "environment" | "memory" | "vault";
export type ByokVerificationStatus =
  | "unverified"
  | "verified"
  | "invalid_key"
  | "unreachable"
  | "error";

export interface ByokRouteDescriptor {
  provider_id: string;
  display_name: string;
  channel: ByokChannel;
  wire_protocol: ByokWireProtocol;
  auth_scheme: ByokAuthScheme;
  base_url: string;
  model: string;
  supports_keyless: boolean;
}

export interface RegisteredProviderSummary {
  id: string;
  display_name: string;
  supported_channels: ByokChannel[];
  auth_scheme: ByokAuthScheme;
  image_protocol: ByokWireProtocol | null;
  text_protocol: ByokWireProtocol | null;
  supports_keyless: boolean;
}

export interface ByokVerificationState {
  status: ByokVerificationStatus;
  checked_at: string | null;
  latency_ms: number | null;
  message: string | null;
  http_status: number | null;
  models_count: number | null;
  model_found: boolean | null;
  image_model_found: boolean | null;
  luna_model_found: boolean | null;
}

export interface ByokProviderPreset {
  id: string;
  channel: ByokChannel;
  category: ByokProviderCategory;
  wire_protocol: ByokWireProtocol;
  auth_scheme: ByokAuthScheme;
  name: string;
  description: string;
  base_url: string;
  default_model: string;
  recommended_models: string[];
  default_image_model: string;
  default_luna_model: string;
  key_placeholder: string;
  key_prefix_hint: string | null;
  docs_url: string;
  models_url: string;
  requires_api_key: boolean;
  supports_responses_api: boolean;
  recommended: boolean;
}

export interface ByokCapabilities {
  local_ml_ready: boolean;
  image_generation_ready: boolean;
  luna_director_ready: boolean;
  semantic_vision_ready: boolean;
}

export interface HybridTelemetry {
  total_turns: number;
  remote_sunburst_turns: number;
  local_ml_turns: number;
  luna_escalated_turns: number;
  ml_offloaded_turns: number;
  ml_offload_pct: number;
  cumulative_cost_usd: number;
  cumulative_cache_savings_usd: number;
}

export type CreativeIntent =
  | "new_scene"
  | "refine_composition"
  | "style_pivot"
  | "variation"
  | "negative_constraint"
  | "advisory";

export interface LayerDelta {
  layer: string;
  summary: string;
}

export interface SunburstPricing {
  model: string;
  image_input_per_million_usd: number;
  image_output_per_million_usd: number;
  image_cached_input_per_million_usd: number;
  text_input_per_million_usd: number;
  text_output_per_million_usd: number | null;
  text_cached_input_per_million_usd: number;
}

export interface CompositionLayers {
  subject: string;
  environment: string;
  lighting_mood: string;
  style_medium: string;
  camera_framing: string;
  aspect_ratio: string;
  negative_constraints: string[];
  reference_image_url?: string | null;
  reference_image_id?: string | null;
  locked_layers?: string[];
}

export type CompositionLayerPatch = Partial<CompositionLayers>;

export interface TokenCostBreakdown {
  model: string;
  executed_remote: boolean;
  text_input_tokens: number;
  text_cached_input_tokens: number;
  image_input_tokens: number;
  image_cached_input_tokens: number;
  image_output_tokens: number;
  text_cost_usd: number;
  image_cost_usd: number;
  total_cost_usd: number;
  cache_savings_usd: number;
  cache_hit_ratio: number;
  cache_prefix_hash: string;
}

export interface MicroInferenceTurn {
  turn_id: string;
  prompt: string;
  refined_with_context: boolean;
  prompt_tokens_est: number;
  latency_ms: number;
  candidates_scored: number;
  duplicates_collapsed: number;
  total_indexed_docs: number;
  total_shards_loaded: number;
  normalized_tokens: string[];
  expanded_concepts: string[];
  bigrams: string[];
  fuzzy_recoveries: [string, string][];
  hero: WeightedInferenceCandidate | null;
  alternatives: WeightedInferenceCandidate[];
  walkthrough: MicroTraceStep[];
  execution_backend?: string | null;
  assistant_reply?: string | null;
  composition?: CompositionLayers | null;
  cost_breakdown?: TokenCostBreakdown | null;
  refinement_suggestions?: string[];
  creative_intent?: CreativeIntent | null;
  composition_diff?: LayerDelta[];
  learned_prompt_boosts?: string[];
  corpus_density?: string | null;
  llm_escalated?: boolean;
  llm_model?: string | null;
  escalation_reason?: string | null;
  created_at: string;
}

export interface MicroSessionSummary {
  session_id: string;
  title: string;
  session_fingerprint: string;
  turn_count: number;
  total_tokens_est: number;
  preview_image_url: string | null;
  created_at: string;
  updated_at: string;
}

export interface MicroSession {
  session_id: string;
  title: string;
  session_fingerprint: string;
  turns: MicroInferenceTurn[];
  created_at: string;
  updated_at: string;
}

export interface PseudoInferenceRequest {
  prompt: string;
  session_id?: string;
  limit?: number;
  deduplicate?: boolean;
  diversity_lambda?: number;
  refine_from_session?: boolean;
  source_filter?: string;
  aspect_ratio?: string;
  style?: string;
  mood?: string;
}

export interface StyleCollectionItem {
  id: string;
  label: string;
  prompt_boost: string;
  preview_url: string;
  count: number;
}

export interface MoodCollectionItem {
  id: string;
  label: string;
  tagline: string;
  accent_hex: string;
  preview_url: string;
  count: number;
}

export interface PseudoInferenceResponse {
  session_id: string;
  session_title: string;
  session_fingerprint: string;
  runtime: string;
  zero_llm: boolean;
  turn: MicroInferenceTurn;
  weights_state: string;
}

export interface HybridComposeRequest {
  prompt: string;
  session_id?: string;
  mode?: HybridExecutionMode;
  luna_policy?: LunaEscalationPolicy;
  aspect_ratio?: string;
  style?: string;
  mood?: string;
  quality?: "low" | "medium" | "high";
  refine_from_session?: boolean;
  use_reference_image?: boolean;
  layers?: CompositionLayerPatch;
  limit?: number;
}

export interface HybridComposeResponse {
  session_id: string;
  session_title: string;
  session_fingerprint: string;
  runtime: string;
  model: string;
  mode_requested: HybridExecutionMode;
  executed_remote: boolean;
  fallback_reason: string | null;
  pricing: SunburstPricing;
  turn: MicroInferenceTurn;
}

export interface HybridModelInfo {
  runtime: string;
  provider_id: string;
  model: string;
  luna_model: string;
  base_url: string;
  api_key_configured: boolean;
  key_source: ByokKeySource;
  key_hint: string | null;
  persisted: boolean;
  persistence_available: boolean;
  onboarding_ready: boolean;
  default_mode: HybridExecutionMode;
  default_luna_policy: LunaEscalationPolicy;
  capabilities: ByokCapabilities;
  verification: ByokVerificationState;
  presets: ByokProviderPreset[];
  pricing: SunburstPricing;
  telemetry: HybridTelemetry;
}

export interface HybridConfigUpdate {
  provider_id?: string;
  api_key?: string;
  clear_api_key?: boolean;
  persist_key?: boolean;
  base_url?: string;
  model?: string;
  luna_model?: string;
  default_mode?: HybridExecutionMode;
  default_luna_policy?: LunaEscalationPolicy;
}

export interface HybridVerifyRequest {
  provider_id?: string;
  api_key?: string;
  base_url?: string;
  model?: string;
  luna_model?: string;
}

export interface ByokChannelInfo {
  channel: ByokChannel;
  api_base_path: string;
  page_route: string;
  provider_id: string;
  model: string;
  base_url: string;
  api_key_configured: boolean;
  key_source: ByokKeySource;
  key_hint: string | null;
  persisted: boolean;
  persistence_available: boolean;
  route?: ByokRouteDescriptor;
  health?: ByokProviderHealth;
  verification: ByokVerificationState;
  presets: ByokProviderPreset[];
  pricing: SunburstPricing | null;
  telemetry: HybridTelemetry;
}

export interface ByokOverview {
  image: ByokChannelInfo;
  text: ByokChannelInfo;
  capabilities: ByokCapabilities;
}

export interface ByokChannelConfigUpdate {
  provider_id?: string;
  api_key?: string;
  clear_api_key?: boolean;
  persist_key?: boolean;
  base_url?: string;
  model?: string;
}

export interface ByokChannelVerifyRequest {
  provider_id?: string;
  api_key?: string;
  base_url?: string;
  model?: string;
}

export interface ByokModelExperienceReview {
  review_id: string;
  channel: ByokChannel;
  provider_id: string;
  model_id: string;
  author: string;
  rating: number;
  headline: string;
  experience_notes: string;
  prompt_tip: string | null;
  best_for_tags: string[];
  created_at: string;
}

export interface ByokModelExperienceTagCount {
  tag: string;
  count: number;
}

export interface ByokModelExperienceSummary {
  channel: ByokChannel;
  provider_id: string;
  model_id: string;
  review_count: number;
  average_rating: number;
  rating_distribution: [number, number, number, number, number];
  top_tags: ByokModelExperienceTagCount[];
  reviews: ByokModelExperienceReview[];
}

export interface CreateByokModelExperienceRequest {
  channel: ByokChannel;
  provider_id: string;
  model_id: string;
  author?: string;
  rating: number;
  headline: string;
  experience_notes: string;
  prompt_tip?: string;
  best_for_tags?: string[];
}

export type ByokStoreLocation =
  | { view: "catalog"; channel: ByokChannel }
  | { view: "provider"; channel: ByokChannel; providerId: string }
  | { view: "model"; channel: ByokChannel; providerId: string; modelId: string };

export interface WeightIndexStats {
  model_version: number;
  total_docs: number;
  vocab_size: number;
  concept_count: number;
  bigram_count: number;
  total_shards_loaded: number;
  total_records_scanned: number;
  deduped_at_index_time: number;
  build_duration_ms: number;
  avg_doc_len: number;
  source_distribution: Record<string, number>;
}

export interface WeightEngineStatus {
  state: string;
  runtime: string;
  zero_llm: boolean;
  shards_processed: number;
  shards_total: number;
  docs_indexed_so_far: number;
  cache_available: boolean;
  last_error: string | null;
  stats: WeightIndexStats;
}

export function formatShardId(shardId: number): string {
  return `#${String(shardId).padStart(4, "0")}`;
}

export function formatCompactNumber(value: number): string {
  if (value >= 1_000_000) return `${(value / 1_000_000).toFixed(1)}M`;
  if (value >= 1_000) return `${(value / 1_000).toFixed(1)}K`;
  return String(value);
}

export function formatConceptLabel(concept: string): string {
  return concept.replace(/^concept:/, "").replace(/_/g, " ");
}

export function computeFeatureBars(breakdown: ScoreBreakdown): Array<{
  key: string;
  label: string;
  value: number;
  pct: number;
}> {
  const entries = [
    { key: "bm25", label: "BM25F Term Weight", value: breakdown.bm25_score },
    { key: "cosine", label: "TF-IDF Cosine", value: breakdown.cosine_score },
    { key: "concept", label: "Visual Ontology", value: breakdown.concept_score },
    { key: "bigram", label: "Bigram Phrase", value: breakdown.bigram_score },
    { key: "fuzzy", label: "Levenshtein Fuzzy", value: breakdown.fuzzy_score },
    { key: "prior", label: "Metadata Prior", value: breakdown.completeness_prior },
  ];
  const maxVal = Math.max(...entries.map((e) => e.value), 0.01);
  return entries.map((e) => ({
    ...e,
    pct: Math.min(100, Math.round((e.value / maxVal) * 100)),
  }));
}

export function formatByokKeySource(source: ByokKeySource): string {
  switch (source) {
    case "vault":
      return "Encrypted local vault";
    case "memory":
      return "Session memory only";
    case "environment":
      return "Environment variable";
    default:
      return "Not connected";
  }
}

export function formatByokStatusSummary(
  apiKeyConfigured: boolean,
  status?: ByokVerificationStatus,
): { label: string; tone: "success" | "accent" | "danger" | "neutral" } {
  if (!apiKeyConfigured) {
    return { label: "Local ML only", tone: "neutral" };
  }
  switch (status) {
    case "verified":
      return { label: "Connected · Verified", tone: "success" };
    case "invalid_key":
      return { label: "Key rejected", tone: "danger" };
    case "unreachable":
    case "error":
      return { label: "Endpoint unreachable", tone: "danger" };
    default:
      return { label: "Connected · Unverified", tone: "accent" };
  }
}

export function validateByokKeyDraft(
  draft: string,
  prefixHint: string | null,
): { level: "ok" | "warning" | "error"; message: string } | null {
  const trimmed = draft.trim();
  if (!trimmed) return null;
  if (/\s/.test(trimmed)) {
    return {
      level: "error",
      message: "API keys cannot contain spaces or line breaks.",
    };
  }
  if (trimmed.length < 8) {
    return {
      level: "error",
      message: "This key looks too short. Paste the full secret key from your provider.",
    };
  }
  if (prefixHint && !trimmed.startsWith(prefixHint)) {
    return {
      level: "warning",
      message: `Keys for this provider typically start with "${prefixHint}". Double-check before saving.`,
    };
  }
  return {
    level: "ok",
    message: "Format looks valid. Use Test connection to verify live access.",
  };
}

export function getByokChannelSchema(channel: ByokChannel): {
  channel: ByokChannel;
  apiBasePath: string;
  configPath: string;
  verifyPath: string;
  pageRoute: string;
} {
  const apiBasePath = `/api/micro/byok/${channel}`;
  return {
    channel,
    apiBasePath,
    configPath: `${apiBasePath}/config`,
    verifyPath: `${apiBasePath}/verify`,
    pageRoute: `/settings/byok/${channel}`,
  };
}

/**
 * Builds canonical App Store URLs for BYOK channels, individual provider storefronts,
 * and specialized model experience pages (safely preserving `/` and `:` in model slugs).
 */
export function buildByokStorePath(
  channel: ByokChannel,
  providerId?: string,
  modelId?: string,
): string {
  const base = `/settings/byok/${channel}`;
  if (!providerId || !providerId.trim()) return base;
  const safeProvider = encodeURIComponent(providerId.trim().toLowerCase());
  if (!modelId || !modelId.trim()) return `${base}/${safeProvider}`;
  const encodedModelSegments = modelId
    .trim()
    .split("/")
    .filter(Boolean)
    .map((seg) => encodeURIComponent(seg))
    .join("/");
  return `${base}/${safeProvider}/${encodedModelSegments}`;
}

/**
 * Parses `/settings/byok/{image|text}[/{providerId}[/{modelId...}]]` into a typed store route.
 */
export function parseByokStorePath(pathname: string): ByokStoreLocation | null {
  const match = pathname.match(/^\/settings\/byok\/(image|text)(?:\/(.*))?$/);
  if (!match) return null;
  const channel = match[1] as ByokChannel;
  const rest = (match[2] ?? "").replace(/^\/+|\/+$/g, "");
  if (!rest) {
    return { view: "catalog", channel };
  }
  const segments = rest.split("/").filter(Boolean);
  const providerId = decodeURIComponent(segments[0]).trim().toLowerCase();
  if (segments.length === 1) {
    return { view: "provider", channel, providerId };
  }
  const modelId = segments
    .slice(1)
    .map((seg) => {
      try {
        return decodeURIComponent(seg);
      } catch {
        return seg;
      }
    })
    .join("/");
  return { view: "model", channel, providerId, modelId };
}
