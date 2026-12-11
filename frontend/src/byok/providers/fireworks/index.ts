// [LAYER: UI]
import type { ByokChannel, ByokProviderPreset } from "../../../types/micro.ts";
import type { ByokProviderGuide, ByokProviderModule } from "../types.ts";

export class FireworksProviderModule implements ByokProviderModule {
  readonly id = "fireworks";
  readonly displayName = "Fireworks AI";

  textPreset(): ByokProviderPreset {
    return {
      id: this.id,
      channel: "text",
      category: "cloud",
      wire_protocol: "open_ai_chat",
      auth_scheme: "bearer",
      name: "Fireworks AI",
      description: "Serverless DeepSeek V4.1 Flash, Kimi K3.1 Pro, and Qwen 4 Max.",
      base_url: "https://api.fireworks.ai/inference/v1",
      default_model: "deepseek-ai/DeepSeek-V4.1-Flash",
      recommended_models: [
        "deepseek-ai/DeepSeek-V4.1-Flash",
        "moonshotai/Kimi-K3.1-Pro",
        "Qwen4-Max",
      ],
      default_image_model: "gpt-image-2.6-sunburst",
      default_luna_model: "deepseek-ai/DeepSeek-V4.1-Flash",
      key_placeholder: "fw_...",
      key_prefix_hint: "fw_",
      docs_url: "https://fireworks.ai/account/api-keys",
      models_url: "https://fireworks.ai/models",
      requires_api_key: true,
      supports_responses_api: false,
      recommended: false,
    };
  }

  guide(_channel: ByokChannel): ByokProviderGuide {
    return {
      monogram: "FW",
      accent: { bg: "#2b1d22", border: "#593542", text: "#f2adc3" },
      tier: "router_fast",
      bestFor: "Fast serverless DeepSeek V4.1, Kimi & Qwen 4",
      billingHint: "Pay-per-token",
      howItWorks:
        "Dispatches serverless MoE inference to Fireworks AI's OpenAI-compatible /inference/v1 endpoint.",
      setupSteps: [
        "Open fireworks.ai/account/api-keys and generate a key starting with fw_.",
        "Pick DeepSeek V4.1 Flash for speed, Kimi K3.1 Pro for long briefs, or Qwen 4 Max for depth.",
        "Save & verify to check live serverless endpoint access.",
      ],
      models: [
        {
          id: "deepseek-ai/DeepSeek-V4.1-Flash",
          label: "DeepSeek V4.1 Flash",
          role: "Fast & Value",
          summary: "High-speed serverless DeepSeek hosted on US/EU infrastructure.",
        },
        {
          id: "moonshotai/Kimi-K3.1-Pro",
          label: "Kimi K3.1 Pro",
          role: "Long Context",
          summary: "Great for cohesive multi-turn visual storytelling and style consistency.",
        },
        {
          id: "Qwen4-Max",
          label: "Qwen 4 Max",
          role: "Flagship Open",
          summary: "Strong creative reasoning and precision across detailed visual prompts.",
        },
      ],
    };
  }
}
