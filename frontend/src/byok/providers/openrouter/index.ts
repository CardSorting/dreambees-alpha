// [LAYER: UI]
import type { ByokChannel, ByokProviderPreset } from "../../../types/micro.ts";
import type { ByokProviderGuide, ByokProviderModule } from "../types.ts";

export class OpenRouterProviderModule implements ByokProviderModule {
  readonly id = "openrouter";
  readonly displayName = "OpenRouter";

  imagePreset(): ByokProviderPreset {
    return {
      id: this.id,
      channel: "image",
      category: "gateway",
      wire_protocol: "open_ai_images",
      auth_scheme: "bearer",
      name: "OpenRouter Images",
      description: "Route GPT Image 2 and FLUX.2 Pro with one key.",
      base_url: "https://openrouter.ai/api/v1",
      default_model: "openai/gpt-image-2",
      recommended_models: ["openai/gpt-image-2", "black-forest-labs/flux.2-pro"],
      default_image_model: "openai/gpt-image-2",
      default_luna_model: "openai/gpt-6-luna",
      key_placeholder: "sk-or-v1-...",
      key_prefix_hint: "sk-or-",
      docs_url: "https://openrouter.ai/keys",
      models_url: "https://openrouter.ai/models?output_modalities=image",
      requires_api_key: true,
      supports_responses_api: false,
      recommended: false,
    };
  }

  textPreset(): ByokProviderPreset {
    return {
      id: this.id,
      channel: "text",
      category: "gateway",
      wire_protocol: "open_ai_chat",
      auth_scheme: "bearer",
      name: "OpenRouter Text AI",
      description: "GPT-6, Claude 5.5, and Gemini 4 via one OpenRouter key.",
      base_url: "https://openrouter.ai/api/v1",
      default_model: "openai/gpt-6-luna",
      recommended_models: [
        "openai/gpt-6-luna",
        "anthropic/claude-opus-5.5",
        "google/gemini-4-neon",
        "openai/gpt-6.2-astra",
      ],
      default_image_model: "openai/gpt-image-2",
      default_luna_model: "openai/gpt-6-luna",
      key_placeholder: "sk-or-v1-...",
      key_prefix_hint: "sk-or-",
      docs_url: "https://openrouter.ai/keys",
      models_url: "https://openrouter.ai/models?output_modalities=text",
      requires_api_key: true,
      supports_responses_api: false,
      recommended: false,
    };
  }

  guide(channel: ByokChannel): ByokProviderGuide {
    if (channel === "image") {
      return {
        monogram: "OR",
        accent: { bg: "#221e2e", border: "#493e69", text: "#c7b8f5" },
        tier: "router_fast",
        bestFor: "One unified wallet for every major image lab",
        billingHint: "Unified wallet",
        howItWorks:
          "Sends image calls through OpenRouter with automatic Dreambees attribution headers so you can switch labs without swapping keys.",
        setupSteps: [
          "Create a key starting with sk-or- at openrouter.ai/keys.",
          "Pick GPT Image 2 or FLUX.2 Pro — or enter any OpenRouter image slug.",
          "Save & verify to test balance and live model routing.",
        ],
        models: [
          {
            id: "openai/gpt-image-2",
            label: "GPT Image 2",
            role: "All-Around",
            summary: "OpenAI's flagship image model billed straight through your OpenRouter balance.",
          },
          {
            id: "black-forest-labs/flux.2-pro",
            label: "FLUX.2 Pro",
            role: "Photorealism",
            summary: "Crisp BFL studio photography without needing a separate BFL account.",
          },
        ],
      };
    }
    return {
      monogram: "OR",
      accent: { bg: "#221e2e", border: "#493e69", text: "#c7b8f5" },
      tier: "router_fast",
      bestFor: "One key for GPT-6, Claude 5.5 & Gemini 4",
      billingHint: "Unified wallet",
      howItWorks:
        "Routes through OpenRouter's multi-provider gateway so you can test OpenAI, Anthropic, and Google models with one key.",
      setupSteps: [
        "Open openrouter.ai/keys and generate a key starting with sk-or-.",
        "Switch freely between GPT-6 Luna, Claude 5.5 Opus, Gemini 4 Neon, or Astra below.",
        "Save & verify to confirm live routing through OpenRouter.",
      ],
      models: [
        {
          id: "openai/gpt-6-luna",
          label: "GPT-6 Luna",
          role: "Recommended",
          summary: "Balanced Dreambees creative direction routed through your OpenRouter wallet.",
        },
        {
          id: "anthropic/claude-opus-5.5",
          label: "Claude 5.5 Opus",
          role: "Art Direction",
          summary: "Top-tier visual taste and nuanced scene critiques via OpenRouter.",
        },
        {
          id: "google/gemini-4-neon",
          label: "Gemini 4 Neon",
          role: "Multimodal",
          summary: "Fast, broad-context brainstorming and visual style comparisons.",
        },
        {
          id: "openai/gpt-6.2-astra",
          label: "GPT-6.2 Astra",
          role: "Deep Reasoning",
          summary: "Structured multi-turn planning for ambitious creative briefs.",
        },
      ],
    };
  }
}
