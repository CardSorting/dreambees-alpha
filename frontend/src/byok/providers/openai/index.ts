// [LAYER: UI]
import type { ByokChannel, ByokProviderPreset } from "../../../types/micro.ts";
import type { ByokProviderGuide, ByokProviderModule } from "../types.ts";

export class OpenAiProviderModule implements ByokProviderModule {
  readonly id = "openai";
  readonly displayName = "OpenAI";

  imagePreset(): ByokProviderPreset {
    return {
      id: this.id,
      channel: "image",
      category: "cloud",
      wire_protocol: "open_ai_images",
      auth_scheme: "bearer",
      name: "OpenAI Images",
      description: "Sunburst and GPT Image 2 native generation.",
      base_url: "https://api.openai.com/v1",
      default_model: "gpt-image-2.6-sunburst",
      recommended_models: ["gpt-image-2.6-sunburst", "gpt-image-2"],
      default_image_model: "gpt-image-2.6-sunburst",
      default_luna_model: "gpt-6-luna",
      key_placeholder: "sk-proj-...",
      key_prefix_hint: "sk-",
      docs_url: "https://platform.openai.com/api-keys",
      models_url: "https://platform.openai.com/docs/guides/image-generation",
      requires_api_key: true,
      supports_responses_api: true,
      recommended: true,
    };
  }

  textPreset(): ByokProviderPreset {
    return {
      id: this.id,
      channel: "text",
      category: "cloud",
      wire_protocol: "open_ai_responses",
      auth_scheme: "bearer",
      name: "OpenAI GPT-6 & Luna",
      description: "GPT-6 Luna, 6.2 Astra & Sol reasoning and art direction.",
      base_url: "https://api.openai.com/v1",
      default_model: "gpt-6-luna",
      recommended_models: ["gpt-6-luna", "gpt-6.2-astra", "gpt-6.2-sol"],
      default_image_model: "gpt-image-2.6-sunburst",
      default_luna_model: "gpt-6-luna",
      key_placeholder: "sk-proj-...",
      key_prefix_hint: "sk-",
      docs_url: "https://platform.openai.com/api-keys",
      models_url: "https://platform.openai.com/docs/models",
      requires_api_key: true,
      supports_responses_api: true,
      recommended: true,
    };
  }

  guide(channel: ByokChannel): ByokProviderGuide {
    if (channel === "image") {
      return {
        monogram: "OA",
        accent: { bg: "#1b2824", border: "#2f4d43", text: "#9bd3be" },
        tier: "flagship",
        bestFor: "Best all-around & Sunburst cached renders",
        billingHint: "Pay-per-image",
        howItWorks:
          "Dreambees grounds your prompt locally first, then sends prefix-cached image calls straight to OpenAI's native Images API.",
        setupSteps: [
          "Open platform.openai.com/api-keys and create a project key starting with sk-.",
          "Pick Sunburst 2.6 for cached multi-turn edits or GPT Image 2 for standalone renders.",
          "Paste the key below and click Save & verify to test live model access.",
        ],
        models: [
          {
            id: "gpt-image-2.6-sunburst",
            label: "Sunburst 2.6",
            role: "Recommended",
            summary: "Dreambees default — pairs with local prefix caching to cut repeat-edit cost.",
          },
          {
            id: "gpt-image-2",
            label: "GPT Image 2",
            role: "High Detail",
            summary: "OpenAI's flagship standalone generator for crisp lighting and prompt adherence.",
          },
        ],
      };
    }
    return {
      monogram: "OA",
      accent: { bg: "#1b2824", border: "#2f4d43", text: "#9bd3be" },
      tier: "flagship",
      bestFor: "Native Luna creative direction & reasoning",
      billingHint: "Pay-per-token",
      howItWorks:
        "Repeatable style/mood tweaks stay free on local ML; open-ended art direction automatically routes to OpenAI's Responses API.",
      setupSteps: [
        "Open platform.openai.com/api-keys and copy an API key (starts with sk-).",
        "Keep GPT-6 Luna for concise art direction, or choose Astra/Sol for deeper reasoning.",
        "Save & verify to confirm the endpoint and model are reachable from your machine.",
      ],
      models: [
        {
          id: "gpt-6-luna",
          label: "GPT-6 Luna",
          role: "Recommended",
          summary: "Fast, structured creative direction tuned for Dreambees composition layers.",
        },
        {
          id: "gpt-6.2-astra",
          label: "GPT-6.2 Astra",
          role: "Deep Reasoning",
          summary: "Richer multi-step scene critique and complex narrative prompt design.",
        },
        {
          id: "gpt-6.2-sol",
          label: "GPT-6.2 Sol",
          role: "Fast & Light",
          summary: "Low-latency suggestions for rapid brainstorming and prompt iteration.",
        },
      ],
    };
  }
}
