// [LAYER: UI]
import type { ByokChannel, ByokProviderPreset } from "../../../types/micro.ts";
import type { ByokProviderGuide, ByokProviderModule } from "../types.ts";

export class GeminiProviderModule implements ByokProviderModule {
  readonly id = "gemini";
  readonly displayName = "Google Gemini";

  imagePreset(): ByokProviderPreset {
    return {
      id: this.id,
      channel: "image",
      category: "cloud",
      wire_protocol: "gemini_open_ai",
      auth_scheme: "bearer",
      name: "Google · Nano Banana 3",
      description: "Nano Banana 3 native image generation & layered editing.",
      base_url: "https://generativelanguage.googleapis.com/v1beta/openai",
      default_model: "gemini-nano-banana-3",
      recommended_models: ["gemini-nano-banana-3"],
      default_image_model: "gemini-nano-banana-3",
      default_luna_model: "gemini-4-neon",
      key_placeholder: "AIzaSy...",
      key_prefix_hint: "AIza",
      docs_url: "https://aistudio.google.com/apikey",
      models_url: "https://ai.google.dev/gemini-api/docs/image-generation",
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
      wire_protocol: "gemini_open_ai",
      auth_scheme: "bearer",
      name: "Google Gemini 4",
      description: "Gemini 4 Neon, Carbon, Hydrogen & Argon via AI Studio.",
      base_url: "https://generativelanguage.googleapis.com/v1beta/openai",
      default_model: "gemini-4-neon",
      recommended_models: [
        "gemini-4-neon",
        "gemini-4-carbon",
        "gemini-4-hydrogen",
        "gemini-4-argon",
      ],
      default_image_model: "gemini-nano-banana-3",
      default_luna_model: "gemini-4-neon",
      key_placeholder: "AIzaSy...",
      key_prefix_hint: "AIza",
      docs_url: "https://aistudio.google.com/apikey",
      models_url: "https://ai.google.dev/gemini-api/docs/models",
      requires_api_key: true,
      supports_responses_api: false,
      recommended: false,
    };
  }

  guide(channel: ByokChannel): ByokProviderGuide {
    if (channel === "image") {
      return {
        monogram: "GG",
        accent: { bg: "#1b2433", border: "#30466b", text: "#9ec0f5" },
        tier: "flagship",
        bestFor: "Layered edits & vibrant multimodal renders",
        billingHint: "AI Studio / Pay-per-image",
        howItWorks:
          "Connects directly to Google AI Studio's OpenAI-compatible image endpoint with a single AIza key.",
        setupSteps: [
          "Create a key in Google AI Studio (aistudio.google.com/apikey) starting with AIza.",
          "Nano Banana 3 is preselected for crisp generation and iterative edits.",
          "Save & verify to confirm your AI Studio key is active.",
        ],
        models: [
          {
            id: "gemini-nano-banana-3",
            label: "Nano Banana 3",
            role: "Flagship",
            summary: "Google's native image model built for coherent edits and expressive color.",
          },
        ],
      };
    }
    return {
      monogram: "GG",
      accent: { bg: "#1b2433", border: "#30466b", text: "#9ec0f5" },
      tier: "flagship",
      bestFor: "Long-context multimodal reasoning & speed",
      billingHint: "Free tier / Pay-per-token",
      howItWorks:
        "Routes art-direction turns through Google AI Studio's Gemini 4 endpoint using your AIza API key.",
      setupSteps: [
        "Open aistudio.google.com/apikey and copy an API key starting with AIza.",
        "Start with Gemini 4 Neon for balanced quality or Hydrogen for ultra-fast responses.",
        "Save & verify to validate credentials and list active models.",
      ],
      models: [
        {
          id: "gemini-4-neon",
          label: "Gemini 4 Neon",
          role: "Balanced",
          summary: "Go-to multimodal assistant balancing creative depth and quick latency.",
        },
        {
          id: "gemini-4-carbon",
          label: "Gemini 4 Carbon",
          role: "Flagship",
          summary: "Heavyweight reasoning for demanding art direction and multi-constraint briefs.",
        },
        {
          id: "gemini-4-hydrogen",
          label: "Gemini 4 Hydrogen",
          role: "Fastest",
          summary: "Snappy, economical tier ideal for high-tempo interactive brainstorming.",
        },
        {
          id: "gemini-4-argon",
          label: "Gemini 4 Argon",
          role: "Compact",
          summary: "Lightweight model tailored for crisp structured prompt tweaks.",
        },
      ],
    };
  }
}
