// [LAYER: UI]
import type { ByokChannel, ByokProviderPreset } from "../../../types/micro.ts";
import type { ByokProviderGuide, ByokProviderModule } from "../types.ts";

export class BflProviderModule implements ByokProviderModule {
  readonly id = "bfl";
  readonly displayName = "Black Forest Labs · FLUX 3";

  imagePreset(): ByokProviderPreset {
    return {
      id: this.id,
      channel: "image",
      category: "cloud",
      wire_protocol: "bfl_flux",
      auth_scheme: "bfl_x_key",
      name: "Black Forest Labs · FLUX 3",
      description: "FLUX 3.1, FLUX 3, and FLUX.2 Pro via native x-key.",
      base_url: "https://api.bfl.ai/v1",
      default_model: "flux-3.1-image",
      recommended_models: ["flux-3.1-image", "flux-3-image", "flux-2-pro"],
      default_image_model: "flux-3.1-image",
      default_luna_model: "gpt-6-luna",
      key_placeholder: "bfl_... (x-key)",
      key_prefix_hint: null,
      docs_url: "https://dashboard.bfl.ai/keys",
      models_url: "https://docs.bfl.ai",
      requires_api_key: true,
      supports_responses_api: false,
      recommended: false,
    };
  }

  guide(_channel: ByokChannel): ByokProviderGuide {
    return {
      monogram: "BF",
      accent: { bg: "#232528", border: "#484c52", text: "#e2e5ea" },
      tier: "flagship",
      bestFor: "Photorealism, studio lighting & FLUX 3",
      billingHint: "Pay-per-image",
      howItWorks:
        "Uses Black Forest Labs' native async job API with automatic x-key authentication and result polling.",
      setupSteps: [
        "Open dashboard.bfl.ai/keys and generate an API key.",
        "Pick FLUX 3.1 for flagship photorealism or FLUX.2 Pro for classic high-speed renders.",
        "Paste the key below — Dreambees handles x-key headers and polling automatically.",
      ],
      models: [
        {
          id: "flux-3.1-image",
          label: "FLUX 3.1 Image",
          role: "Flagship",
          summary: "BFL's latest flagship for editorial photography, materials, and natural lighting.",
        },
        {
          id: "flux-3-image",
          label: "FLUX 3 Image",
          role: "Balanced",
          summary: "Strong composition accuracy and cinematic detail at lower per-frame cost.",
        },
        {
          id: "flux-2-pro",
          label: "FLUX.2 Pro",
          role: "Classic Pro",
          summary: "Battle-tested studio workhorse with dependable prompt adherence.",
        },
      ],
    };
  }
}
