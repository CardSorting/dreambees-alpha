// [LAYER: UI]
import type { ByokChannel, ByokProviderPreset } from "../../../types/micro.ts";
import type { ByokProviderGuide, ByokProviderModule } from "../types.ts";

export class AnthropicProviderModule implements ByokProviderModule {
  readonly id = "anthropic";
  readonly displayName = "Anthropic Claude";

  textPreset(): ByokProviderPreset {
    return {
      id: this.id,
      channel: "text",
      category: "cloud",
      wire_protocol: "anthropic_messages",
      auth_scheme: "anthropic_api_key",
      name: "Anthropic Claude 5.5",
      description: "Claude 5.5 Sonnet, Opus, Haiku & Fable 5.2 via x-api-key.",
      base_url: "https://api.anthropic.com/v1",
      default_model: "claude-sonnet-5-5",
      recommended_models: [
        "claude-sonnet-5-5",
        "claude-opus-5-5",
        "claude-haiku-5-5",
        "claude-fable-5-2",
      ],
      default_image_model: "gpt-image-2.6-sunburst",
      default_luna_model: "claude-sonnet-5-5",
      key_placeholder: "sk-ant-api03-...",
      key_prefix_hint: "sk-ant-",
      docs_url: "https://console.anthropic.com/settings/keys",
      models_url: "https://docs.anthropic.com/en/docs/about-claude/models",
      requires_api_key: true,
      supports_responses_api: false,
      recommended: false,
    };
  }

  guide(_channel: ByokChannel): ByokProviderGuide {
    return {
      monogram: "CL",
      accent: { bg: "#2b211b", border: "#573d2e", text: "#e6b394" },
      tier: "flagship",
      bestFor: "Nuanced art direction & editorial writing",
      billingHint: "Pay-per-token",
      howItWorks:
        "Dreambees speaks Anthropic's native Messages protocol automatically, sending your key via the x-api-key header.",
      setupSteps: [
        "Visit console.anthropic.com/settings/keys and generate a key starting with sk-ant-.",
        "Choose Sonnet 5.5 for everyday balance, Opus 5.5 for depth, or Haiku 5.5 for speed.",
        "Paste your key below and click Save & verify to check live model availability.",
      ],
      models: [
        {
          id: "claude-sonnet-5-5",
          label: "Claude 5.5 Sonnet",
          role: "Balanced",
          summary: "Sharp visual taste and strong structured edits at everyday speed.",
        },
        {
          id: "claude-opus-5-5",
          label: "Claude 5.5 Opus",
          role: "Flagship",
          summary: "Highest creative nuance for intricate lighting, staging, and worldbuilding.",
        },
        {
          id: "claude-haiku-5-5",
          label: "Claude 5.5 Haiku",
          role: "Fastest",
          summary: "Near-instant lightweight guidance for quick prompt refinements.",
        },
        {
          id: "claude-fable-5-2",
          label: "Claude Fable 5.2",
          role: "Storytelling",
          summary: "Expressive narrative framing ideal for character scenes and concept series.",
        },
      ],
    };
  }
}
