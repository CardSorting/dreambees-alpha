// [LAYER: UI]
import assert from "node:assert/strict";
import test from "node:test";
import {
  computeFeatureBars,
  formatCompactNumber,
  formatConceptLabel,
  formatShardId,
} from "../src/types/micro.ts";

test("formatShardId zero-pads shard numbers", () => {
  assert.equal(formatShardId(0), "#0000");
  assert.equal(formatShardId(42), "#0042");
  assert.equal(formatShardId(1023), "#1023");
});

test("formatCompactNumber formats K and M counts", () => {
  assert.equal(formatCompactNumber(512), "512");
  assert.equal(formatCompactNumber(8448), "8.4K");
  assert.equal(formatCompactNumber(528324), "528.3K");
  assert.equal(formatCompactNumber(1_250_000), "1.3M");
});

test("formatConceptLabel strips concept prefix and underscores", () => {
  assert.equal(formatConceptLabel("concept:silver_white"), "silver white");
  assert.equal(formatConceptLabel("concept:anime_illustration"), "anime illustration");
});

test("computeFeatureBars normalizes relative feature bars to 0..100", () => {
  const bars = computeFeatureBars({
    bm25_score: 20,
    cosine_score: 2,
    concept_score: 10,
    bigram_score: 5,
    fuzzy_score: 0,
    completeness_prior: 0.6,
    raw_total: 37.6,
    likeness_pct: 84.5,
    query_coverage_pct: 90,
    dedup_cluster_size: 2,
    matched_terms: ["silver", "hair"],
    matched_concepts: ["concept:silver_white"],
    matched_bigrams: ["silver hair"],
    matched_fuzzy_terms: [],
  });
  assert.equal(bars.length, 6);
  assert.equal(bars[0].key, "bm25");
  assert.equal(bars[0].pct, 100);
  assert.equal(bars[2].pct, 50);
  assert.equal(bars[4].pct, 0);
});
