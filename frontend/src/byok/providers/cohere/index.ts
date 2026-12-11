// [LAYER: UI]
import type { ByokChannel, ByokProviderPreset } from "../../../types/micro.ts";
import type { ByokProviderGuide, ByokProviderModule } from "../types.ts";

export class CohereProviderModule implements ByokProviderModule {
  readonly id = "cohere";
  readonly displayName = "Cohere Command A";

  textPreset(): ByokProviderPreset {
    return {
      id: this.id,
      channel: "text",
      category: "cloud",
      wire_protocol: "open_ai_chat",
      auth_scheme: "bearer",
      name: "Cohere Command A",
      description: "Command A Plus, Reasoning, and Vision via Compatibility API.",
      base_url: "https://api.cohere.ai/compatibility/v1",
      default_model: "command-a-plus-05-2026",
      recommended_models: [
        "command-a-plus-05-2026",
        "command-a-reasoning-08-2025",
        "command-a-vision-07-2025",
      ],
      default_image_model: "gpt-image-2.6-sunburst",
      default_luna_model: "command-a-plus-05-2026",
      key_placeholder: "Paste Cohere API key",
      key_prefix_hint: null,
      docs_url: "https://dashboard.cohere.com/api-keys",
      models_url: "https://docs.cohere.com/docs/models",
      requires_api_key: true,
      supports_responses_api: false,
      recommended: false,
    };
  }

  guide(_channel: ByokChannel): ByokProviderGuide {
    return {
      monogram: "CO",
      accent: { bg: "#1b2926", border: "#30524a", text: "#9bd6c8" },
      tier: "flagship",
      bestFor: "Grounded enterprise writing & Command A",
      billingHint: "Trial / Pay-per-token",
      howItWorks:
        "Uses Cohere's OpenAI Compatibility API (/compatibility/v1) with your dashboard API key.",
      setupSteps: [
        "Open dashboard.cohere.com/api-keys and copy a Production or Trial key.",
        "Pick Command A Plus for general direction, Reasoning for critiques, or Vision for image context.",
        "Paste your key below and click Save & verify.",
      ],
      models: [
        {
          id: "command-a-plus-05-2026",
          label: "Command A Plus",
          role: "Flagship",
          summary: "Reliable structured instruction following and crisp art-direction briefs.",
        },
        {
          id: "command-a-reasoning-08-2025",
          label: "Command A Reasoning",
          role: "Reasoning",
          summary: "Deliberate step-by-step analysis for multi-constraint creative prompts.",
        },
        {
          id: "command-a-vision-07-2025",
          label: "Command A Vision",
          role: "Multimodal",
          summary: "Visual-first model tuned for describing scenes, palettes, and framing.",
        },
      ],
    };
  }
}
