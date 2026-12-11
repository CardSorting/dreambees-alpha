// [LAYER: UI]
import type { ByokChannel, ByokProviderPreset } from "../../../types/micro.ts";
import type { ByokProviderGuide, ByokProviderModule } from "../types.ts";

export class GroqProviderModule implements ByokProviderModule {
  readonly id = "groq";
  readonly displayName = "Groq LPU";

  textPreset(): ByokProviderPreset {
    return {
      id: this.id,
      channel: "text",
      category: "cloud",
      wire_protocol: "open_ai_chat",
      auth_scheme: "bearer",
      name: "Groq LPU",
      description: "Ultra-fast GPT-OSS 120B, Qwen 3.8, and Llama on LPU.",
      base_url: "https://api.groq.com/openai/v1",
      default_model: "openai/gpt-oss-120b",
      recommended_models: ["openai/gpt-oss-120b", "qwen/qwen3.8-27b", "openai/gpt-oss-20b"],
      default_image_model: "gpt-image-2.6-sunburst",
      default_luna_model: "openai/gpt-oss-120b",
      key_placeholder: "gsk_...",
      key_prefix_hint: "gsk_",
      docs_url: "https://console.groq.com/keys",
      models_url: "https://console.groq.com/docs/models",
      requires_api_key: true,
      supports_responses_api: false,
      recommended: false,
    };
  }

  guide(_channel: ByokChannel): ByokProviderGuide {
    return {
      monogram: "GQ",
      accent: { bg: "#2c1e1a", border: "#5c392f", text: "#f2ac94" },
      tier: "router_fast",
      bestFor: "Instant LPU responses & open-weights speed",
      billingHint: "Free tier / Pay-per-token",
      howItWorks:
        "Runs open-weight models on Groq's custom LPU chips via OpenAI-compatible Chat Completions for near-zero wait times.",
      setupSteps: [
        "Open console.groq.com/keys and create a key starting with gsk_.",
        "Pick GPT-OSS 120B for highest quality or GPT-OSS 20B for maximum speed.",
        "Paste your key below and click Save & verify.",
      ],
      models: [
        {
          id: "openai/gpt-oss-120b",
          label: "GPT-OSS 120B",
          role: "Flagship Open",
          summary: "High-capability open weights delivered at hundreds of tokens per second.",
        },
        {
          id: "qwen/qwen3.8-27b",
          label: "Qwen 3.8 27B",
          role: "Balanced",
          summary: "Sharp structured prompt writing and crisp multilingual style cues.",
        },
        {
          id: "openai/gpt-oss-20b",
          label: "GPT-OSS 20B",
          role: "Instant",
          summary: "Sub-second turnaround for lightweight creative nudges and edits.",
        },
      ],
    };
  }
}
