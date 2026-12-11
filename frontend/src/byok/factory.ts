// [LAYER: UI]
import {
  buildByokStorePath,
  type ByokAuthScheme,
  type ByokChannel,
  type ByokCircuitState,
  type ByokProviderCategory,
  type ByokProviderPreset,
  type ByokWireProtocol,
} from "../types/micro.ts";
import {
  IMAGE_COLLECTIONS,
  TEXT_COLLECTIONS,
  resolveModelDossier,
  type ByokCollectionId,
  type ByokCollectionMeta,
  type ByokModelDossier,
} from "./modelExperiences.ts";
import {
  AnthropicProviderModule,
  BflProviderModule,
  CerebrasProviderModule,
  CohereProviderModule,
  CustomProviderModule,
  DeepSeekProviderModule,
  FalProviderModule,
  FireworksProviderModule,
  GeminiProviderModule,
  GroqProviderModule,
  IdeogramProviderModule,
  LiteLlmProviderModule,
  MistralProviderModule,
  OllamaProviderModule,
  OpenAiProviderModule,
  OpenRouterProviderModule,
  ReplicateProviderModule,
  StabilityProviderModule,
  TogetherProviderModule,
  XaiProviderModule,
  type ByokModelGuide,
  type ByokProviderGroup,
  type ByokProviderGuide,
  type ByokProviderModule,
  type ByokProviderTier,
} from "./providers/index.ts";

export interface ByokCatalogModelEntry {
  channel: ByokChannel;
  preset: ByokProviderPreset;
  guide: ByokProviderGuide;
  model: ByokModelGuide;
  dossier: ByokModelDossier;
  /** Canonical App Store detail route for this specific model. */
  path: string;
  /** Canonical Provider Storefront route for the parent provider. */
  providerPath: string;
  /** True when `modelId` was not in the built-in curated list and was synthesized. */
  isCustomModel: boolean;
}

const TIER_ORDER: ByokProviderTier[] = ["flagship", "router_fast", "local_custom"];

const TIER_METADATA: Record<
  ByokProviderTier,
  { id: ByokProviderTier; title: string; shortLabel: string; subtitle: string }
> = {
  flagship: {
    id: "flagship",
    title: "Direct Model Labs",
    shortLabel: "Direct Labs",
    subtitle: "Connect straight to the lab for flagship quality and newest releases.",
  },
  router_fast: {
    id: "router_fast",
    title: "Fast & Multi-Model Hubs",
    shortLabel: "Fast & Hubs",
    subtitle: "One key across multiple labs, or sub-second open-weights acceleration.",
  },
  local_custom: {
    id: "local_custom",
    title: "Local & Custom Gateways",
    shortLabel: "Local & Custom",
    subtitle: "Private self-hosted models on your own machine or custom OpenAI proxies.",
  },
};

/**
 * Frontend `ByokProviderFactory`: canonical registry for all Image Models and
 * AI Text Models provider modules, internalized pedagogy guides, tier grouping,
 * search filtering, circuit-state formatting, and wire-protocol / auth labels.
 */
export class ByokProviderFactory {
  private readonly modules = new Map<string, ByokProviderModule>();
  private readonly order: string[] = [];

  constructor() {
    this.register(new OpenAiProviderModule());
    this.register(new AnthropicProviderModule());
    this.register(new GeminiProviderModule());
    this.register(new BflProviderModule());
    this.register(new IdeogramProviderModule());
    this.register(new StabilityProviderModule());
    this.register(new XaiProviderModule());
    this.register(new DeepSeekProviderModule());
    this.register(new MistralProviderModule());
    this.register(new CohereProviderModule());
    this.register(new OpenRouterProviderModule());
    this.register(new FalProviderModule());
    this.register(new ReplicateProviderModule());
    this.register(new GroqProviderModule());
    this.register(new CerebrasProviderModule());
    this.register(new TogetherProviderModule());
    this.register(new FireworksProviderModule());
    this.register(new LiteLlmProviderModule());
    this.register(new OllamaProviderModule());
    this.register(new CustomProviderModule());
  }

  register(provider: ByokProviderModule): void {
    if (!this.modules.has(provider.id)) {
      this.order.push(provider.id);
    }
    this.modules.set(provider.id, provider);
  }

  get(providerId: string): ByokProviderModule {
    const key = providerId.trim().toLowerCase();
    return this.modules.get(key) ?? this.modules.get("custom")!;
  }

  getGuide(providerId: string, channel: ByokChannel): ByokProviderGuide {
    return this.get(providerId).guide(channel);
  }

  tierMeta(tier: ByokProviderTier) {
    return TIER_METADATA[tier];
  }

  allTiers() {
    return TIER_ORDER.map((tier) => TIER_METADATA[tier]);
  }

  registeredCount(): number {
    return this.modules.size;
  }

  presetsForChannel(channel: ByokChannel): ByokProviderPreset[] {
    const list: ByokProviderPreset[] = [];
    for (const id of this.order) {
      const mod = this.modules.get(id);
      if (!mod) continue;
      const preset = channel === "image" ? mod.imagePreset?.() : mod.textPreset?.();
      if (preset) list.push(preset);
    }
    return list;
  }

  filterPresets(
    presets: ByokProviderPreset[],
    category: "all" | ByokProviderCategory,
  ): ByokProviderPreset[] {
    if (category === "all") return presets;
    return presets.filter((p) => p.category === category);
  }

  private matchesQuery(preset: ByokProviderPreset, needle: string): boolean {
    if (!needle) return true;
    if (preset.id.toLowerCase().includes(needle)) return true;
    if (preset.name.toLowerCase().includes(needle)) return true;
    if (preset.description.toLowerCase().includes(needle)) return true;
    if (preset.default_model.toLowerCase().includes(needle)) return true;
    if (preset.recommended_models.some((m) => m.toLowerCase().includes(needle))) return true;
    const guide = this.getGuide(preset.id, preset.channel);
    if (guide.bestFor.toLowerCase().includes(needle)) return true;
    if (guide.billingHint.toLowerCase().includes(needle)) return true;
    return guide.models.some(
      (m) =>
        m.label.toLowerCase().includes(needle) ||
        m.role.toLowerCase().includes(needle) ||
        m.summary.toLowerCase().includes(needle),
    );
  }

  searchPresets(
    presets: ByokProviderPreset[],
    query: string,
    category: "all" | ByokProviderCategory = "all",
  ): ByokProviderPreset[] {
    const byCategory = this.filterPresets(presets, category);
    const needle = query.trim().toLowerCase();
    if (!needle) return byCategory;
    return byCategory.filter((p) => this.matchesQuery(p, needle));
  }

  groupPresetsByTier(
    presets: ByokProviderPreset[],
    channel: ByokChannel,
    query = "",
    tierFilter: "all" | ByokProviderTier = "all",
  ): ByokProviderGroup[] {
    const needle = query.trim().toLowerCase();
    const buckets = new Map<ByokProviderTier, ByokProviderPreset[]>();
    for (const tier of TIER_ORDER) {
      buckets.set(tier, []);
    }

    for (const preset of presets) {
      const guide = this.getGuide(preset.id, channel);
      if (tierFilter !== "all" && guide.tier !== tierFilter) continue;
      if (!this.matchesQuery(preset, needle)) continue;
      buckets.get(guide.tier)?.push(preset);
    }

    const groups: ByokProviderGroup[] = [];
    for (const tier of TIER_ORDER) {
      const items = buckets.get(tier) ?? [];
      if (items.length === 0) continue;
      const meta = TIER_METADATA[tier];
      groups.push({
        tier,
        title: meta.title,
        subtitle: meta.subtitle,
        presets: items,
      });
    }
    return groups;
  }

  curatedCollections(channel: ByokChannel): ByokCollectionMeta[] {
    return channel === "image" ? IMAGE_COLLECTIONS : TEXT_COLLECTIONS;
  }

  /**
   * Lists every curated model across all providers in a channel as App Store entries,
   * supporting collection filtering and semantic search across provider, model, role, and craft cues.
   */
  listCatalogModels(
    channel: ByokChannel,
    presets?: ByokProviderPreset[],
    query = "",
    collection: ByokCollectionId = "all",
  ): ByokCatalogModelEntry[] {
    const sourcePresets = presets?.length ? presets : this.presetsForChannel(channel);
    const needle = query.trim().toLowerCase();
    const entries: ByokCatalogModelEntry[] = [];

    for (const preset of sourcePresets) {
      const guide = this.getGuide(preset.id, channel);
      for (const model of guide.models) {
        const dossier = resolveModelDossier(channel, preset.id, model, guide);
        if (collection !== "all" && !dossier.collections.includes(collection)) {
          continue;
        }
        if (needle) {
          const haystack = [
            preset.id,
            preset.name,
            guide.bestFor,
            guide.billingHint,
            model.id,
            model.label,
            model.role,
            model.summary,
            dossier.speed,
            dossier.outputProfile,
            ...dossier.shinesAt,
            ...dossier.suggestedTags,
          ]
            .join(" ")
            .toLowerCase();
          if (!haystack.includes(needle)) continue;
        }
        entries.push({
          channel,
          preset,
          guide,
          model,
          dossier,
          path: buildByokStorePath(channel, preset.id, model.id),
          providerPath: buildByokStorePath(channel, preset.id),
          isCustomModel: false,
        });
      }
    }
    return entries;
  }

  /**
   * Resolves a single Model Experience Page entry for `(channel, providerId, modelId)`.
   * Synthesizes a clean custom entry when a user navigates to a custom or fine-tuned model ID.
   */
  getModelEntry(
    channel: ByokChannel,
    providerId: string,
    modelId: string,
    presets?: ByokProviderPreset[],
  ): ByokCatalogModelEntry | null {
    const sourcePresets = presets?.length ? presets : this.presetsForChannel(channel);
    const normProvider = providerId.trim().toLowerCase();
    const preset = sourcePresets.find((p) => p.id === normProvider);
    if (!preset) return null;

    const guide = this.getGuide(preset.id, channel);
    const cleanModelId = modelId.trim();
    const exact = guide.models.find((m) => m.id.toLowerCase() === cleanModelId.toLowerCase());
    const model: ByokModelGuide = exact ?? {
      id: cleanModelId,
      label: cleanModelId,
      role: "Custom Model",
      summary: `Custom ${preset.name} model slug routed through ${preset.base_url}.`,
    };
    const dossier = resolveModelDossier(channel, preset.id, model, guide);
    return {
      channel,
      preset,
      guide,
      model,
      dossier,
      path: buildByokStorePath(channel, preset.id, model.id),
      providerPath: buildByokStorePath(channel, preset.id),
      isCustomModel: !exact,
    };
  }

  featuredModels(channel: ByokChannel, presets?: ByokProviderPreset[]): ByokCatalogModelEntry[] {
    return this.listCatalogModels(channel, presets, "", "featured");
  }

  formatWireProtocol(protocol: ByokWireProtocol): string {
    switch (protocol) {
      case "open_ai_images":
        return "OpenAI /images/generations";
      case "open_ai_responses":
        return "OpenAI /responses";
      case "open_ai_chat":
        return "OpenAI /chat/completions";
      case "anthropic_messages":
        return "Anthropic /v1/messages";
      case "gemini_open_ai":
        return "Gemini OpenAI Endpoint";
      case "bfl_flux":
        return "BFL FLUX Async API";
      case "fal_run":
        return "fal.run Direct API";
      case "replicate_predictions":
        return "Replicate Predictions API";
      case "ideogram_v3":
        return "Ideogram /v1/ideogram-v3";
      case "stability_v2_beta":
        return "Stability v2beta Multipart";
    }
  }

  formatAuthScheme(scheme: ByokAuthScheme): string {
    switch (scheme) {
      case "bearer":
        return "Bearer token";
      case "anthropic_api_key":
        return "x-api-key";
      case "bfl_x_key":
        return "x-key";
      case "fal_key":
        return "Authorization: Key";
      case "ideogram_api_key":
        return "Api-Key";
    }
  }

  formatCircuitState(state: ByokCircuitState): {
    label: string;
    tone: "success" | "warning" | "danger";
  } {
    switch (state) {
      case "open":
        return { label: "Circuit open", tone: "danger" };
      case "degraded":
        return { label: "Degraded", tone: "warning" };
      default:
        return { label: "Healthy", tone: "success" };
    }
  }

  docsLinkLabel(preset: ByokProviderPreset): string {
    switch (preset.id) {
      case "litellm":
        return "LiteLLM docs";
      case "ollama":
        return "Ollama library";
      case "bfl":
        return "Get BFL key";
      case "fal":
        return "Get fal.ai key";
      case "gemini":
        return "Get AI Studio key";
      case "replicate":
        return "Get Replicate token";
      case "ideogram":
        return "Get Ideogram key";
      case "stability":
        return "Get Stability key";
      case "deepseek":
        return "Get DeepSeek key";
      case "mistral":
        return "Get Mistral key";
      case "cohere":
        return "Get Cohere key";
      case "cerebras":
        return "Get Cerebras key";
      case "fireworks":
        return "Get Fireworks key";
      case "custom":
        return "API reference";
      default:
        return `Get ${preset.name.split(" ")[0]} key`;
    }
  }
}

export const byokProviderFactory = new ByokProviderFactory();
