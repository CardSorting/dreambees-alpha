// [LAYER: UI]
import type { ByokChannel, ByokProviderPreset } from "../../../types/micro.ts";
import type { ByokProviderGuide, ByokProviderModule } from "../types.ts";

export class IdeogramProviderModule implements ByokProviderModule {
  readonly id = "ideogram";
  readonly displayName = "Ideogram v3";

  imagePreset(): ByokProviderPreset {
    return {
      id: this.id,
      channel: "image",
      category: "cloud",
      wire_protocol: "ideogram_v3",
      auth_scheme: "ideogram_api_key",
      name: "Ideogram v3",
      description: "Precision typography and graphic design via native Api-Key.",
      base_url: "https://api.ideogram.ai",
      default_model: "ideogram-v3-quality",
      recommended_models: [
        "ideogram-v3-quality",
        "ideogram-v3-balanced",
        "ideogram-v3-turbo",
      ],
      default_image_model: "ideogram-v3-quality",
      default_luna_model: "gpt-6-luna",
      key_placeholder: "Paste Ideogram Api-Key",
      key_prefix_hint: null,
      docs_url: "https://ideogram.ai/manage-api",
      models_url: "https://developer.ideogram.ai/api-reference/api-reference/generate-v3",
      requires_api_key: true,
      supports_responses_api: false,
      recommended: false,
    };
  }

  guide(_channel: ByokChannel): ByokProviderGuide {
    return {
      monogram: "ID",
      accent: { bg: "#291e2b", border: "#543759", text: "#dfb3e8" },
      tier: "flagship",
      bestFor: "Typography, posters & clean graphic design",
      billingHint: "Pay-per-image",
      howItWorks:
        "Calls Ideogram's native /v1/ideogram-v3/generate endpoint using the Api-Key header with automatic Magic Prompt tuning.",
      setupSteps: [
        "Open ideogram.ai/manage-api and create a new API key.",
        "Pick Quality for print-grade typography, Balanced for everyday layouts, or Turbo for drafts.",
        "Paste the key below and click Save & verify.",
      ],
      models: [
        {
          id: "ideogram-v3-quality",
          label: "Ideogram v3 Quality",
          role: "Typography",
          summary: "Crispest letterforms, logos, and poster compositions with rich textures.",
        },
        {
          id: "ideogram-v3-balanced",
          label: "Ideogram v3 Balanced",
          role: "Balanced",
          summary: "Strong layout accuracy and readable text at moderate per-image cost.",
        },
        {
          id: "ideogram-v3-turbo",
          label: "Ideogram v3 Turbo",
          role: "Fastest",
          summary: "Rapid concept thumbnails when iterating on poster or packaging ideas.",
        },
      ],
    };
  }
}
