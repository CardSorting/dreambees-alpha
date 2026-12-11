// [LAYER: UI]
import type { ByokChannel, ByokProviderPreset } from "../../../types/micro.ts";
import type { ByokProviderGuide, ByokProviderModule } from "../types.ts";

export class LiteLlmProviderModule implements ByokProviderModule {
  readonly id = "litellm";
  readonly displayName = "Local / LiteLLM Proxy";

  imagePreset(): ByokProviderPreset {
    return {
      id: this.id,
      channel: "image",
      category: "local",
      wire_protocol: "open_ai_images",
      auth_scheme: "bearer",
      name: "Local / LiteLLM Proxy",
      description: "Self-hosted LiteLLM or FLUX.2 local image proxy.",
      base_url: "http://localhost:4000/v1",
      default_model: "gpt-image-2.6-sunburst",
      recommended_models: ["gpt-image-2.6-sunburst", "flux-2-dev"],
      default_image_model: "gpt-image-2.6-sunburst",
      default_luna_model: "gpt-6-luna",
      key_placeholder: "sk-local-... (optional)",
      key_prefix_hint: null,
      docs_url: "https://docs.litellm.ai/docs/image_generation",
      models_url: "https://docs.litellm.ai/docs/image_generation",
      requires_api_key: false,
      supports_responses_api: true,
      recommended: false,
    };
  }

  guide(_channel: ByokChannel): ByokProviderGuide {
    return {
      monogram: "LL",
      accent: { bg: "#1c2821", border: "#355442", text: "#a8dbb9" },
      tier: "local_custom",
      bestFor: "Self-hosted proxy or local GPU image server",
      billingHint: "Free / Self-hosted",
      howItWorks:
        "Talks to a local LiteLLM or OpenAI-compatible image server on localhost:4000 with optional auth token.",
      setupSteps: [
        "Start your local LiteLLM or FLUX image server (default http://localhost:4000/v1).",
        "Confirm the model alias matches your local proxy config (e.g. flux-2-dev).",
        "Enter any local token if required (or leave keyless) and click Test connection.",
      ],
      models: [
        {
          id: "gpt-image-2.6-sunburst",
          label: "Sunburst Alias",
          role: "Proxy Default",
          summary: "Routes through your LiteLLM model mapping for Sunburst or OpenAI-compatible backends.",
        },
        {
          id: "flux-2-dev",
          label: "FLUX.2 Dev Local",
          role: "Self-Hosted GPU",
          summary: "Run open-weights FLUX.2 locally with zero per-image API fees.",
        },
      ],
    };
  }
}

export class OllamaProviderModule implements ByokProviderModule {
  readonly id = "ollama";
  readonly displayName = "Local Ollama / LiteLLM";

  textPreset(): ByokProviderPreset {
    return {
      id: this.id,
      channel: "text",
      category: "local",
      wire_protocol: "open_ai_chat",
      auth_scheme: "bearer",
      name: "Local Ollama / LiteLLM",
      description: "Self-hosted Gemma 4, Qwen 3.8, or local LiteLLM server.",
      base_url: "http://localhost:11434/v1",
      default_model: "gemma4",
      recommended_models: ["gemma4", "qwen3.8:27b-q4_K_M", "qwen3"],
      default_image_model: "gpt-image-2.6-sunburst",
      default_luna_model: "gemma4",
      key_placeholder: "ollama (optional)",
      key_prefix_hint: null,
      docs_url: "https://ollama.com/library",
      models_url: "https://ollama.com/library",
      requires_api_key: false,
      supports_responses_api: false,
      recommended: false,
    };
  }

  guide(_channel: ByokChannel): ByokProviderGuide {
    return {
      monogram: "OL",
      accent: { bg: "#1c2821", border: "#355442", text: "#a8dbb9" },
      tier: "local_custom",
      bestFor: "100% private & free on your own machine",
      billingHint: "Free local",
      howItWorks:
        "Connects directly to your local Ollama server (localhost:11434/v1) so prompts never leave your computer.",
      setupSteps: [
        "Run `ollama pull gemma4` (or another model) and make sure Ollama is running locally.",
        "Pick the installed model tag below or type your exact Ollama tag in Advanced override.",
        "Enter `ollama` as a placeholder token to activate routing, then click Test connection.",
      ],
      models: [
        {
          id: "gemma4",
          label: "Gemma 4",
          role: "Recommended Local",
          summary: "Fast, capable local art-direction assistant that runs smoothly on Apple Silicon.",
        },
        {
          id: "qwen3.8:27b-q4_K_M",
          label: "Qwen 3.8 27B (Q4)",
          role: "High Detail",
          summary: "Quantized 27B open weights for stronger multi-turn prompt craftsmanship.",
        },
        {
          id: "qwen3",
          label: "Qwen 3",
          role: "Compact",
          summary: "Lightweight local fallback for machines with tighter unified memory.",
        },
      ],
    };
  }
}

export class CustomProviderModule implements ByokProviderModule {
  readonly id = "custom";
  readonly displayName = "Custom Endpoint";

  imagePreset(): ByokProviderPreset {
    return {
      id: this.id,
      channel: "image",
      category: "gateway",
      wire_protocol: "open_ai_images",
      auth_scheme: "bearer",
      name: "Custom Image Endpoint",
      description: "Any OpenAI-compatible /images/generations URL.",
      base_url: "https://api.openai.com/v1",
      default_model: "gpt-image-2.6-sunburst",
      recommended_models: ["gpt-image-2.6-sunburst", "gpt-image-2"],
      default_image_model: "gpt-image-2.6-sunburst",
      default_luna_model: "gpt-6-luna",
      key_placeholder: "Paste image provider API key",
      key_prefix_hint: null,
      docs_url: "https://platform.openai.com/docs/api-reference/images",
      models_url: "https://platform.openai.com/docs/api-reference/images",
      requires_api_key: true,
      supports_responses_api: true,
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
      name: "Custom Text Endpoint",
      description: "Any OpenAI-compatible text or reasoning API URL.",
      base_url: "https://api.openai.com/v1",
      default_model: "gpt-6-luna",
      recommended_models: ["gpt-6-luna", "gpt-6.2-astra"],
      default_image_model: "gpt-image-2.6-sunburst",
      default_luna_model: "gpt-6-luna",
      key_placeholder: "Paste text AI provider API key",
      key_prefix_hint: null,
      docs_url: "https://platform.openai.com/docs/api-reference/chat",
      models_url: "https://platform.openai.com/docs/api-reference/chat",
      requires_api_key: true,
      supports_responses_api: true,
      recommended: false,
    };
  }

  guide(channel: ByokChannel): ByokProviderGuide {
    return {
      monogram: "CU",
      accent: { bg: "#242426", border: "#47474a", text: "#d1ceca" },
      tier: "local_custom",
      bestFor: "Enterprise gateway or any OpenAI-compatible URL",
      billingHint: "Custom billing",
      howItWorks:
        channel === "image"
          ? "Sends standard Bearer-authenticated POST /images/generations calls to any custom base URL you specify."
          : "Sends standard Bearer-authenticated POST /chat/completions calls to any custom base URL you specify.",
      setupSteps: [
        "Set your gateway's Base URL (for example https://gateway.company.internal/v1).",
        "Enter the exact model slug exposed by your endpoint.",
        "Paste your API key below and click Test connection to probe /models.",
      ],
      models:
        channel === "image"
          ? [
              {
                id: "gpt-image-2.6-sunburst",
                label: "Sunburst 2.6",
                role: "Standard Slug",
                summary: "Default OpenAI-compatible image model identifier.",
              },
              {
                id: "gpt-image-2",
                label: "GPT Image 2",
                role: "Alternate",
                summary: "Common image generation model slug across OpenAI-compatible gateways.",
              },
            ]
          : [
              {
                id: "gpt-6-luna",
                label: "GPT-6 Luna",
                role: "Standard Slug",
                summary: "Default OpenAI-compatible text model identifier.",
              },
              {
                id: "gpt-6.2-astra",
                label: "GPT-6.2 Astra",
                role: "Alternate",
                summary: "Alternate flagship reasoning slug supported by proxy routers.",
              },
            ],
    };
  }
}
