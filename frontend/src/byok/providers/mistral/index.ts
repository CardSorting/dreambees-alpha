// [LAYER: UI]
import type { ByokChannel, ByokProviderPreset } from "../../../types/micro.ts";
import type { ByokProviderGuide, ByokProviderModule } from "../types.ts";

export class MistralProviderModule implements ByokProviderModule {
  readonly id = "mistral";
  readonly displayName = "Mistral AI 4";

  textPreset(): ByokProviderPreset {
    return {
      id: this.id,
      channel: "text",
      category: "cloud",
      wire_protocol: "open_ai_chat",
      auth_scheme: "bearer",
      name: "Mistral AI 4",
      description: "Mistral Large 4, Small 4, and Magistral Medium reasoning.",
      base_url: "https://api.mistral.ai/v1",
      default_model: "mistral-large-4",
      recommended_models: ["mistral-large-4", "mistral-small-4", "magistral-medium"],
      default_image_model: "gpt-image-2.6-sunburst",
      default_luna_model: "mistral-large-4",
      key_placeholder: "Paste Mistral API key",
      key_prefix_hint: null,
      docs_url: "https://console.mistral.ai/api-keys",
      models_url: "https://docs.mistral.ai/getting-started/models",
      requires_api_key: true,
      supports_responses_api: false,
      recommended: false,
    };
  }

  guide(_channel: ByokChannel): ByokProviderGuide {
    return {
      monogram: "MI",
      accent: { bg: "#2b2118", border: "#59412b", text: "#f2c38f" },
      tier: "flagship",
      bestFor: "European flagship models & multilingual style",
      billingHint: "Pay-per-token",
      howItWorks:
        "Connects directly to La Plateforme (api.mistral.ai/v1) via standard Bearer authentication.",
      setupSteps: [
        "Open console.mistral.ai/api-keys and create a La Plateforme API key.",
        "Choose Mistral Large 4 for flagship craft, Small 4 for speed, or Magistral for reasoning.",
        "Paste your key below and click Save & verify.",
      ],
      models: [
        {
          id: "mistral-large-4",
          label: "Mistral Large 4",
          role: "Flagship",
          summary: "Eloquent art direction with strong multilingual and aesthetic sensitivity.",
        },
        {
          id: "mistral-small-4",
          label: "Mistral Small 4",
          role: "Fast & Light",
          summary: "Quick, low-cost refinements for rapid creative iteration.",
        },
        {
          id: "magistral-medium",
          label: "Magistral Medium",
          role: "Reasoning",
          summary: "Dedicated reasoning model for structured composition problem-solving.",
        },
      ],
    };
  }
}
