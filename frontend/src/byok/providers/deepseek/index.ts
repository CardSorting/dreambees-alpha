// [LAYER: UI]
import type { ByokChannel, ByokProviderPreset } from "../../../types/micro.ts";
import type { ByokProviderGuide, ByokProviderModule } from "../types.ts";

export class DeepSeekProviderModule implements ByokProviderModule {
  readonly id = "deepseek";
  readonly displayName = "DeepSeek V4";

  textPreset(): ByokProviderPreset {
    return {
      id: this.id,
      channel: "text",
      category: "cloud",
      wire_protocol: "open_ai_chat",
      auth_scheme: "bearer",
      name: "DeepSeek V4",
      description: "DeepSeek Flash and V4 Pro frontier reasoning & prompting.",
      base_url: "https://api.deepseek.com/v1",
      default_model: "deepseek-flash",
      recommended_models: ["deepseek-flash", "deepseek-v4-pro"],
      default_image_model: "gpt-image-2.6-sunburst",
      default_luna_model: "deepseek-flash",
      key_placeholder: "sk-...",
      key_prefix_hint: "sk-",
      docs_url: "https://platform.deepseek.com/api_keys",
      models_url: "https://api-docs.deepseek.com",
      requires_api_key: true,
      supports_responses_api: false,
      recommended: false,
    };
  }

  guide(_channel: ByokChannel): ByokProviderGuide {
    return {
      monogram: "DS",
      accent: { bg: "#1a2233", border: "#2f436b", text: "#9abaf5" },
      tier: "flagship",
      bestFor: "High-value frontier reasoning on a budget",
      billingHint: "Low-cost per-token",
      howItWorks:
        "Connects directly to api.deepseek.com/v1 using DeepSeek's current V4 model lineup.",
      setupSteps: [
        "Visit platform.deepseek.com/api_keys and generate a key starting with sk-.",
        "Start with DeepSeek Flash for speedy direction or V4 Pro for deep reasoning.",
        "Save & verify to validate your key against DeepSeek's live model catalog.",
      ],
      models: [
        {
          id: "deepseek-flash",
          label: "DeepSeek Flash",
          role: "Fast & Value",
          summary: "Crisp everyday prompt direction at a fraction of typical frontier cost.",
        },
        {
          id: "deepseek-v4-pro",
          label: "DeepSeek V4 Pro",
          role: "Flagship",
          summary: "Deep analytical reasoning for complex staging, lighting, and multi-turn critiques.",
        },
      ],
    };
  }
}
