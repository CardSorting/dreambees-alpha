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

export interface HybridModelInfo {
  runtime: string;
  model: string;
  luna_model: string;
  base_url: string;
  api_key_configured: boolean;
  default_mode: HybridExecutionMode;
  default_luna_policy: LunaEscalationPolicy;
  pricing: SunburstPricing;
  telemetry: HybridTelemetry;
}

export interface HybridConfigUpdate {
  api_key?: string;
  clear_api_key?: boolean;
  base_url?: string;
  default_mode?: HybridExecutionMode;
  default_luna_policy?: LunaEscalationPolicy;
}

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
