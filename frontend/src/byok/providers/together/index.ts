// [LAYER: UI]
import type { ByokChannel, ByokProviderPreset } from "../../../types/micro.ts";
import type { ByokProviderGuide, ByokProviderModule } from "../types.ts";

export class TogetherProviderModule implements ByokProviderModule {
  readonly id = "together";
  readonly displayName = "Together AI";

  imagePreset(): ByokProviderPreset {
    return {
      id: this.id,
      channel: "image",
      category: "cloud",
      wire_protocol: "open_ai_images",
      auth_scheme: "bearer",
      name: "Together AI Images",
      description: "Fast FLUX.2 Pro, Max, and Dev image inference.",
      base_url: "https://api.together.xyz/v1",
      default_model: "black-forest-labs/FLUX.2-pro",
      recommended_models: [
        "black-forest-labs/FLUX.2-pro",
        "black-forest-labs/FLUX.2-max",
        "black-forest-labs/FLUX.2-dev",
      ],
      default_image_model: "black-forest-labs/FLUX.2-pro",
      default_luna_model: "meta-llama/Llama-4-Maverick-17B-128E-Instruct",
      key_placeholder: "Paste Together API key",
      key_prefix_hint: null,
      docs_url: "https://api.together.xyz/settings/api-keys",
      models_url: "https://api.together.xyz/models",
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
      name: "Together AI Text",
      description: "Open-weights Llama 4 Maverick/Scout and Qwen 3 inference.",
      base_url: "https://api.together.xyz/v1",
      default_model: "meta-llama/Llama-4-Maverick-17B-128E-Instruct",
      recommended_models: [
        "meta-llama/Llama-4-Maverick-17B-128E-Instruct",
        "meta-llama/Llama-4-Scout-17B-16E-Instruct",
        "Qwen/Qwen3-235B-A22B-Instruct-2507-tput",
      ],
      default_image_model: "black-forest-labs/FLUX.2-pro",
      default_luna_model: "meta-llama/Llama-4-Maverick-17B-128E-Instruct",
      key_placeholder: "Paste Together API key",
      key_prefix_hint: null,
      docs_url: "https://api.together.xyz/settings/api-keys",
      models_url: "https://api.together.xyz/models",
      requires_api_key: true,
      supports_responses_api: false,
      recommended: false,
    };
  }

  guide(channel: ByokChannel): ByokProviderGuide {
    if (channel === "image") {
      return {
        monogram: "TG",
        accent: { bg: "#1b2530", border: "#304861", text: "#9bc6ed" },
        tier: "router_fast",
        bestFor: "Fast open-weights FLUX.2 cloud inference",
        billingHint: "Pay-per-image",
        howItWorks:
          "Sends OpenAI-compatible image requests to Together AI's high-throughput GPU cluster.",
        setupSteps: [
          "Grab your API key from api.together.xyz/settings/api-keys.",
          "Pick FLUX.2 Pro for everyday quality, Max for peak fidelity, or Dev for budget drafts.",
          "Paste the key below and click Save & verify.",
        ],
        models: [
          {
            id: "black-forest-labs/FLUX.2-pro",
            label: "FLUX.2 Pro",
            role: "Balanced",
            summary: "Dependable commercial quality at fast serverless speeds.",
          },
          {
            id: "black-forest-labs/FLUX.2-max",
            label: "FLUX.2 Max",
            role: "Peak Fidelity",
            summary: "Highest detail tier for hero artwork and print-ready scenes.",
          },
          {
            id: "black-forest-labs/FLUX.2-dev",
            label: "FLUX.2 Dev",
            role: "Budget",
            summary: "Economical open-weights tier ideal for rapid visual iteration.",
          },
        ],
      };
    }
    return {
      monogram: "TG",
      accent: { bg: "#1b2530", border: "#304861", text: "#9bc6ed" },
      tier: "router_fast",
      bestFor: "Hosted open-weights Llama 4 & Qwen 3",
      billingHint: "Pay-per-token",
      howItWorks:
        "Routes art-direction prompts to Together AI's OpenAI-compatible Chat Completions cluster.",
      setupSteps: [
        "Copy your API key from api.together.xyz/settings/api-keys.",
        "Pick Llama 4 Maverick for rich guidance, Scout for speed, or Qwen 3 235B for deep reasoning.",
        "Save & verify to check live model availability.",
      ],
      models: [
        {
          id: "meta-llama/Llama-4-Maverick-17B-128E-Instruct",
          label: "Llama 4 Maverick",
          role: "Balanced",
          summary: "Strong mixture-of-experts open model for creative direction and rewrites.",
        },
        {
          id: "meta-llama/Llama-4-Scout-17B-16E-Instruct",
          label: "Llama 4 Scout",
          role: "Fast & Light",
          summary: "Low-cost, rapid responses for iterative prompt refinement.",
        },
        {
          id: "Qwen/Qwen3-235B-A22B-Instruct-2507-tput",
          label: "Qwen 3 235B",
          role: "High Reasoning",
          summary: "Large-scale open weights built for nuanced multi-constraint scene direction.",
        },
      ],
    };
  }
}
