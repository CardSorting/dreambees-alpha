// [LAYER: UI]
import type { ByokChannel, ByokProviderPreset } from "../../../types/micro.ts";
import type { ByokProviderGuide, ByokProviderModule } from "../types.ts";

export class CerebrasProviderModule implements ByokProviderModule {
  readonly id = "cerebras";
  readonly displayName = "Cerebras Wafer-Scale";

  textPreset(): ByokProviderPreset {
    return {
      id: this.id,
      channel: "text",
      category: "cloud",
      wire_protocol: "open_ai_chat",
      auth_scheme: "bearer",
      name: "Cerebras Wafer-Scale",
      description: "Sub-second GPT-OSS 120B, Qwen 3.8, and Gemma 4 inference.",
      base_url: "https://api.cerebras.ai/v1",
      default_model: "gpt-oss-120b",
      recommended_models: ["gpt-oss-120b", "qwen-3.8-27b", "gemma-4-31b"],
      default_image_model: "gpt-image-2.6-sunburst",
      default_luna_model: "gpt-oss-120b",
      key_placeholder: "csk-...",
      key_prefix_hint: "csk-",
      docs_url: "https://cloud.cerebras.ai",
      models_url: "https://inference-docs.cerebras.ai/models/overview",
      requires_api_key: true,
      supports_responses_api: false,
      recommended: false,
    };
  }

  guide(_channel: ByokChannel): ByokProviderGuide {
    return {
      monogram: "CB",
      accent: { bg: "#2b201b", border: "#593e30", text: "#f0b999" },
      tier: "router_fast",
      bestFor: "Sub-second wafer-scale drafting speed",
      billingHint: "Free tier / Pay-per-token",
      howItWorks:
        "Runs open-weights models on Cerebras wafer-scale engines over api.cerebras.ai/v1 for instant replies.",
      setupSteps: [
        "Sign in at cloud.cerebras.ai and copy an API key starting with csk-.",
        "Pick GPT-OSS 120B for flagship open reasoning or Gemma 4 31B for compact fluency.",
        "Paste your key below and click Save & verify.",
      ],
      models: [
        {
          id: "gpt-oss-120b",
          label: "GPT-OSS 120B",
          role: "Fast Flagship",
          summary: "Full-scale open reasoning returning complete art direction in under a second.",
        },
        {
          id: "qwen-3.8-27b",
          label: "Qwen 3.8 27B",
          role: "Structured",
          summary: "Crisp layer-by-layer JSON edits and clean visual composition phrasing.",
        },
        {
          id: "gemma-4-31b",
          label: "Gemma 4 31B",
          role: "Fluent",
          summary: "Natural conversational tone for brainstorming visual concepts quickly.",
        },
      ],
    };
  }
}
