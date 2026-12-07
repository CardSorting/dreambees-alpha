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
