// [LAYER: UI]
import assert from "node:assert/strict";
import test from "node:test";
import { ByokProviderFactory } from "../src/byok/factory.ts";
import {
  buildByokStorePath,
  computeFeatureBars,
  formatByokKeySource,
  formatByokStatusSummary,
  formatCompactNumber,
  formatConceptLabel,
  formatShardId,
  getByokChannelSchema,
  parseByokStorePath,
  validateByokKeyDraft,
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

test("formatByokKeySource returns clear storage origin labels", () => {
  assert.equal(formatByokKeySource("vault"), "Encrypted local vault");
  assert.equal(formatByokKeySource("memory"), "Session memory only");
  assert.equal(formatByokKeySource("environment"), "Environment variable");
  assert.equal(formatByokKeySource("none"), "Not connected");
});

test("formatByokStatusSummary reflects connection and verification states", () => {
  assert.deepEqual(formatByokStatusSummary(false, "unverified"), {
    label: "Local ML only",
    tone: "neutral",
  });
  assert.deepEqual(formatByokStatusSummary(true, "verified"), {
    label: "Connected · Verified",
    tone: "success",
  });
  assert.deepEqual(formatByokStatusSummary(true, "invalid_key"), {
    label: "Key rejected",
    tone: "danger",
  });
  assert.deepEqual(formatByokStatusSummary(true, "unverified"), {
    label: "Connected · Unverified",
    tone: "accent",
  });
});

test("validateByokKeyDraft flags whitespace, short keys, and prefix mismatches", () => {
  assert.equal(validateByokKeyDraft("   ", "sk-"), null);
  assert.equal(validateByokKeyDraft("sk-abc 123", "sk-")?.level, "error");
  assert.equal(validateByokKeyDraft("short", "sk-")?.level, "error");
  assert.equal(validateByokKeyDraft("pk-1234567890", "sk-")?.level, "warning");
  assert.equal(validateByokKeyDraft("sk-proj-1234567890", "sk-")?.level, "ok");
});

test("getByokChannelSchema maps image and text BYOK to separate API and page routes", () => {
  assert.deepEqual(getByokChannelSchema("image"), {
    channel: "image",
    apiBasePath: "/api/micro/byok/image",
    configPath: "/api/micro/byok/image/config",
    verifyPath: "/api/micro/byok/image/verify",
    pageRoute: "/settings/byok/image",
  });
  assert.deepEqual(getByokChannelSchema("text"), {
    channel: "text",
    apiBasePath: "/api/micro/byok/text",
    configPath: "/api/micro/byok/text/config",
    verifyPath: "/api/micro/byok/text/verify",
    pageRoute: "/settings/byok/text",
  });
});

test("ByokProviderFactory exposes image and text provider modules, search, filtering, and protocol labels", () => {
  const factory = new ByokProviderFactory();
  assert.equal(factory.registeredCount(), 20);

  const imagePresets = factory.presetsForChannel("image");
  const textPresets = factory.presetsForChannel("text");
  assert.equal(imagePresets.length, 12);
  assert.equal(textPresets.length, 14);

  assert.ok(imagePresets.some((p) => p.id === "openai" && p.recommended_models.includes("gpt-image-2")));
  assert.ok(imagePresets.some((p) => p.id === "gemini" && p.default_model === "gemini-nano-banana-3"));
  assert.ok(imagePresets.some((p) => p.id === "bfl" && p.default_model === "flux-3.1-image"));
  assert.ok(imagePresets.some((p) => p.id === "fal" && p.default_model === "fal-ai/flux-2-pro"));
  assert.ok(imagePresets.some((p) => p.id === "replicate" && p.default_model === "black-forest-labs/flux-2-pro"));
  assert.ok(imagePresets.some((p) => p.id === "ideogram" && p.default_model === "ideogram-v3-quality"));
  assert.ok(imagePresets.some((p) => p.id === "stability" && p.default_model === "stable-image-ultra"));
  assert.ok(imagePresets.some((p) => p.id === "xai" && p.default_model === "grok-imagine-image-2.0"));
  assert.ok(imagePresets.some((p) => p.id === "together" && p.default_model === "black-forest-labs/FLUX.2-pro"));
  assert.ok(!imagePresets.some((p) => p.id === "anthropic"));
  assert.ok(!imagePresets.some((p) => p.id === "deepseek"));

  assert.ok(textPresets.some((p) => p.id === "anthropic" && p.default_model === "claude-sonnet-5-5"));
  assert.ok(textPresets.some((p) => p.id === "gemini" && p.default_model === "gemini-4-neon"));
  assert.ok(textPresets.some((p) => p.id === "groq" && p.default_model === "openai/gpt-oss-120b"));
  assert.ok(textPresets.some((p) => p.id === "xai" && p.default_model === "grok-4.7"));
  assert.ok(textPresets.some((p) => p.id === "deepseek" && p.default_model === "deepseek-flash"));
  assert.ok(textPresets.some((p) => p.id === "mistral" && p.default_model === "mistral-large-4"));
  assert.ok(textPresets.some((p) => p.id === "cohere" && p.default_model === "command-a-plus-05-2026"));
  assert.ok(textPresets.some((p) => p.id === "cerebras" && p.default_model === "gpt-oss-120b"));
  assert.ok(textPresets.some((p) => p.id === "fireworks" && p.default_model === "deepseek-ai/DeepSeek-V4.1-Flash"));
  assert.ok(textPresets.some((p) => p.id === "ollama" && p.default_model === "gemma4"));
  assert.ok(!textPresets.some((p) => p.id === "bfl"));
  assert.ok(!textPresets.some((p) => p.id === "ideogram"));

  const localText = factory.filterPresets(textPresets, "local");
  assert.equal(localText.length, 1);
  assert.equal(localText[0].id, "ollama");

  const searchHits = factory.searchPresets(textPresets, "command-a");
  assert.equal(searchHits.length, 1);
  assert.equal(searchHits[0].id, "cohere");

  const imgSearch = factory.searchPresets(imagePresets, "typography", "cloud");
  assert.deepEqual(
    imgSearch.map((p) => p.id),
    ["ideogram", "replicate"],
  );

  assert.equal(factory.get("anthropic").displayName, "Anthropic Claude");
  assert.equal(factory.get("replicate").displayName, "Replicate");
  assert.equal(factory.get("unknown-provider").id, "custom");
  assert.equal(factory.formatWireProtocol("anthropic_messages"), "Anthropic /v1/messages");
  assert.equal(factory.formatWireProtocol("replicate_predictions"), "Replicate Predictions API");
  assert.equal(factory.formatWireProtocol("ideogram_v3"), "Ideogram /v1/ideogram-v3");
  assert.equal(factory.formatWireProtocol("stability_v2_beta"), "Stability v2beta Multipart");
  assert.equal(factory.formatAuthScheme("bfl_x_key"), "x-key");
  assert.equal(factory.formatAuthScheme("fal_key"), "Authorization: Key");
  assert.equal(factory.formatAuthScheme("ideogram_api_key"), "Api-Key");
  assert.deepEqual(factory.formatCircuitState("open"), { label: "Circuit open", tone: "danger" });
  assert.deepEqual(factory.formatCircuitState("degraded"), { label: "Degraded", tone: "warning" });
  assert.deepEqual(factory.formatCircuitState("closed"), { label: "Healthy", tone: "success" });
});

test("Every provider module internalizes visual identity, pedagogy steps, and model guides", () => {
  const factory = new ByokProviderFactory();

  for (const channel of ["image", "text"] as const) {
    const presets = factory.presetsForChannel(channel);
    const groups = factory.groupPresetsByTier(presets, channel);
    assert.equal(groups.length, 3, `${channel} channel should organize into 3 workflow tiers`);
    assert.deepEqual(
      groups.map((g) => g.tier),
      ["flagship", "router_fast", "local_custom"],
    );

    const groupedCount = groups.reduce((sum, g) => sum + g.presets.length, 0);
    assert.equal(groupedCount, presets.length);

    for (const preset of presets) {
      const guide = factory.getGuide(preset.id, channel);
      assert.ok(guide.monogram.length >= 1 && guide.monogram.length <= 3, `${preset.id} monogram`);
      assert.ok(guide.bestFor.length >= 8, `${preset.id} bestFor`);
      assert.ok(guide.billingHint.length >= 4, `${preset.id} billingHint`);
      assert.ok(guide.howItWorks.length >= 20, `${preset.id} howItWorks`);
      assert.equal(guide.setupSteps.length, 3, `${preset.id} setupSteps`);

      const guideIds = new Set(guide.models.map((m) => m.id));
      for (const modelId of preset.recommended_models) {
        assert.ok(
          guideIds.has(modelId),
          `${preset.id} (${channel}) missing internalized model guide for ${modelId}`,
        );
      }
    }
  }

  const imagePresets = factory.presetsForChannel("image");
  const freeLocalImage = factory.groupPresetsByTier(imagePresets, "image", "self-hosted");
  assert.equal(freeLocalImage.length, 1);
  assert.equal(freeLocalImage[0].tier, "local_custom");
  assert.equal(freeLocalImage[0].presets[0].id, "litellm");

  const textPresets = factory.presetsForChannel("text");
  const privateText = factory.groupPresetsByTier(textPresets, "text", "private");
  assert.equal(privateText.length, 1);
  assert.equal(privateText[0].presets[0].id, "ollama");
});

test("BYOK App Store URL builder/parser handles providers, slashed slugs, and colon tags", () => {
  assert.equal(buildByokStorePath("image"), "/settings/byok/image");
  assert.equal(buildByokStorePath("image", "ideogram"), "/settings/byok/image/ideogram");
  assert.equal(
    buildByokStorePath("image", "replicate", "black-forest-labs/flux-2-pro"),
    "/settings/byok/image/replicate/black-forest-labs/flux-2-pro",
  );
  assert.equal(
    buildByokStorePath("text", "ollama", "qwen3.8:27b-q4_K_M"),
    "/settings/byok/text/ollama/qwen3.8%3A27b-q4_K_M",
  );

  assert.deepEqual(parseByokStorePath("/settings/byok/image"), {
    view: "catalog",
    channel: "image",
  });
  assert.deepEqual(parseByokStorePath("/settings/byok/text/anthropic"), {
    view: "provider",
    channel: "text",
    providerId: "anthropic",
  });
  assert.deepEqual(
    parseByokStorePath("/settings/byok/image/replicate/black-forest-labs/flux-2-pro"),
    {
      view: "model",
      channel: "image",
      providerId: "replicate",
      modelId: "black-forest-labs/flux-2-pro",
    },
  );
  assert.deepEqual(parseByokStorePath("/settings/byok/text/ollama/qwen3.8%3A27b-q4_K_M"), {
    view: "model",
    channel: "text",
    providerId: "ollama",
    modelId: "qwen3.8:27b-q4_K_M",
  });
  assert.equal(parseByokStorePath("/settings"), null);
});

test("ByokProviderFactory curates App Store models, collections, dossiers, and custom model synthesis", () => {
  const factory = new ByokProviderFactory();

  const allImageModels = factory.listCatalogModels("image");
  const allTextModels = factory.listCatalogModels("text");
  assert.ok(allImageModels.length >= 25, "expected rich curated image model catalog");
  assert.ok(allTextModels.length >= 30, "expected rich curated text model catalog");

  const featuredImage = factory.featuredModels("image");
  assert.ok(featuredImage.some((m) => m.model.id === "gpt-image-2.6-sunburst"));
  assert.ok(featuredImage.some((m) => m.model.id === "ideogram-v3-quality"));

  const typoModels = factory.listCatalogModels("image", undefined, "", "typography");
  assert.ok(typoModels.some((m) => m.preset.id === "ideogram"));

  const sunburst = factory.getModelEntry("image", "openai", "gpt-image-2.6-sunburst");
  assert.ok(sunburst);
  assert.equal(sunburst.isCustomModel, false);
  assert.equal(sunburst.dossier.shinesAt.length, 3);
  assert.equal(sunburst.dossier.promptTips.length, 3);
  assert.equal(sunburst.dossier.samplePrompts.length, 2);

  // Per-model cost/speed classification must not leak sibling keywords from provider bestFor
  const stableCore = factory.getModelEntry("image", "stability", "stable-image-core");
  assert.ok(stableCore);
  assert.equal(stableCore.dossier.costTier, "$");
  assert.equal(stableCore.dossier.speed, "Fast");

  // Custom/fine-tuned slugs synthesize a clean Model Detail page without 404ing
  const customFt = factory.getModelEntry("text", "openai", "ft:gpt-6-luna:studio-v1");
  assert.ok(customFt);
  assert.equal(customFt.isCustomModel, true);
  assert.equal(customFt.model.id, "ft:gpt-6-luna:studio-v1");
  assert.equal(customFt.dossier.promptTips.length, 3);
});
