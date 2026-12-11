// [LAYER: UI]
import type { ByokChannel, ByokProviderPreset } from "../../../types/micro.ts";
import type { ByokProviderGuide, ByokProviderModule } from "../types.ts";

export class ReplicateProviderModule implements ByokProviderModule {
  readonly id = "replicate";
  readonly displayName = "Replicate";

  imagePreset(): ByokProviderPreset {
    return {
      id: this.id,
      channel: "image",
      category: "cloud",
      wire_protocol: "replicate_predictions",
      auth_scheme: "bearer",
      name: "Replicate",
      description: "FLUX.2 Pro, Ideogram v3, and SD 3.5 via Predictions API.",
      base_url: "https://api.replicate.com/v1",
      default_model: "black-forest-labs/flux-2-pro",
      recommended_models: [
        "black-forest-labs/flux-2-pro",
        "ideogram-ai/ideogram-v3-quality",
        "stability-ai/stable-diffusion-3.5-large",
      ],
      default_image_model: "black-forest-labs/flux-2-pro",
      default_luna_model: "gpt-6-luna",
      key_placeholder: "r8_...",
      key_prefix_hint: "r8_",
      docs_url: "https://replicate.com/account/api-tokens",
      models_url: "https://replicate.com/collections/text-to-image",
      requires_api_key: true,
      supports_responses_api: false,
      recommended: false,
    };
  }

  guide(_channel: ByokChannel): ByokProviderGuide {
    return {
      monogram: "RP",
      accent: { bg: "#26221a", border: "#524630", text: "#e8d2a0" },
      tier: "router_fast",
      bestFor: "One token for FLUX, Ideogram & SD 3.5",
      billingHint: "Pay-per-prediction",
      howItWorks:
        "Runs synchronous Replicate Predictions (Prefer: wait=60) against any owner/model slug using a single r8_ token.",
      setupSteps: [
        "Copy an API token starting with r8_ from replicate.com/account/api-tokens.",
        "Pick any hosted model below — or paste any owner/model slug in Advanced override.",
        "Save & verify to check your Replicate account identity automatically.",
      ],
      models: [
        {
          id: "black-forest-labs/flux-2-pro",
          label: "FLUX.2 Pro",
          role: "Photorealism",
          summary: "Clean editorial detail hosted on Replicate with single-bill convenience.",
        },
        {
          id: "ideogram-ai/ideogram-v3-quality",
          label: "Ideogram v3 Quality",
          role: "Typography",
          summary: "Run Ideogram's poster & text engine without creating a second billing account.",
        },
        {
          id: "stability-ai/stable-diffusion-3.5-large",
          label: "SD 3.5 Large",
          role: "Illustration",
          summary: "Expressive stylized rendering hosted on-demand via Replicate GPUs.",
        },
      ],
    };
  }
}
