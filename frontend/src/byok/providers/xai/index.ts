// [LAYER: UI]
import type { ByokChannel, ByokProviderPreset } from "../../../types/micro.ts";
import type { ByokProviderGuide, ByokProviderModule } from "../types.ts";

export class XaiProviderModule implements ByokProviderModule {
  readonly id = "xai";
  readonly displayName = "xAI Grok";

  imagePreset(): ByokProviderPreset {
    return {
      id: this.id,
      channel: "image",
      category: "cloud",
      wire_protocol: "open_ai_images",
      auth_scheme: "bearer",
      name: "xAI Grok Imagine",
      description: "Grok Imagine 2.0 native image generation via xAI.",
      base_url: "https://api.x.ai/v1",
      default_model: "grok-imagine-image-2.0",
      recommended_models: ["grok-imagine-image-2.0", "grok-imagine-image"],
      default_image_model: "grok-imagine-image-2.0",
      default_luna_model: "grok-4.7",
      key_placeholder: "xai-...",
      key_prefix_hint: "xai-",
      docs_url: "https://console.x.ai",
      models_url: "https://docs.x.ai/docs/models",
      requires_api_key: true,
      supports_responses_api: false,
      recommended: false,
    };
  }

  textPreset(): ByokProviderPreset {
    return {
      id: this.id,
      channel: "text",
      category: "cloud",
      wire_protocol: "open_ai_chat",
      auth_scheme: "bearer",
      name: "xAI Grok 4",
      description: "Grok 4.7 frontier and 4.20 reasoning via xAI API.",
      base_url: "https://api.x.ai/v1",
      default_model: "grok-4.7",
      recommended_models: ["grok-4.7", "grok-4.20-reasoning"],
      default_image_model: "grok-imagine-image-2.0",
      default_luna_model: "grok-4.7",
      key_placeholder: "xai-...",
      key_prefix_hint: "xai-",
      docs_url: "https://console.x.ai",
      models_url: "https://docs.x.ai/docs/models",
      requires_api_key: true,
      supports_responses_api: false,
      recommended: false,
    };
  }

  guide(channel: ByokChannel): ByokProviderGuide {
    if (channel === "image") {
      return {
        monogram: "XA",
        accent: { bg: "#222325", border: "#4a4b4f", text: "#f0efed" },
        tier: "flagship",
        bestFor: "Bold cinematic scenes & Grok Imagine 2.0",
        billingHint: "Pay-per-image",
        howItWorks:
          "Connects directly to xAI's OpenAI-compatible Images endpoint using your xai- Bearer key.",
        setupSteps: [
          "Open console.x.ai and create an API key starting with xai-.",
          "Keep Grok Imagine 2.0 for flagship clarity and cinematic atmosphere.",
          "Save & verify to check live model access on api.x.ai.",
        ],
        models: [
          {
            id: "grok-imagine-image-2.0",
            label: "Grok Imagine 2.0",
            role: "Flagship",
            summary: "Sharp lighting, bold contrast, and expressive cinematic framing.",
          },
          {
            id: "grok-imagine-image",
            label: "Grok Imagine",
            role: "Classic",
            summary: "Fast standard Grok image model for quick visual studies.",
          },
        ],
      };
    }
    return {
      monogram: "XA",
      accent: { bg: "#222325", border: "#4a4b4f", text: "#f0efed" },
      tier: "flagship",
      bestFor: "Direct frontier prompting & Grok 4 reasoning",
      billingHint: "Pay-per-token",
      howItWorks:
        "Routes art-direction requests to api.x.ai/v1/chat/completions with your xai- API key.",
      setupSteps: [
        "Create an API key in console.x.ai (starts with xai-).",
        "Use Grok 4.7 for crisp creative direction or Grok 4.20 Reasoning for complex critiques.",
        "Paste your key below and click Save & verify.",
      ],
      models: [
        {
          id: "grok-4.7",
          label: "Grok 4.7",
          role: "Flagship",
          summary: "Fast, direct creative collaborator with strong visual vocabulary.",
        },
        {
          id: "grok-4.20-reasoning",
          label: "Grok 4.20 Reasoning",
          role: "Reasoning",
          summary: "Step-by-step analytical planning for intricate multi-layer prompts.",
        },
      ],
    };
  }
}
