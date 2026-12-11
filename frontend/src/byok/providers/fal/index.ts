// [LAYER: UI]
import type { ByokChannel, ByokProviderPreset } from "../../../types/micro.ts";
import type { ByokProviderGuide, ByokProviderModule } from "../types.ts";

export class FalProviderModule implements ByokProviderModule {
  readonly id = "fal";
  readonly displayName = "fal.ai";

  imagePreset(): ByokProviderPreset {
    return {
      id: this.id,
      channel: "image",
      category: "cloud",
      wire_protocol: "fal_run",
      auth_scheme: "fal_key",
      name: "fal.ai",
      description: "Low-latency FLUX.2 Pro and Nano Banana Pro endpoints.",
      base_url: "https://fal.run",
      default_model: "fal-ai/flux-2-pro",
      recommended_models: ["fal-ai/flux-2-pro", "fal-ai/nano-banana-pro", "fal-ai/flux-2-flex"],
      default_image_model: "fal-ai/flux-2-pro",
      default_luna_model: "gpt-6-luna",
      key_placeholder: "key_id:key_secret",
      key_prefix_hint: null,
      docs_url: "https://fal.ai/dashboard/keys",
      models_url: "https://fal.ai/models?categories=text-to-image",
      requires_api_key: true,
      supports_responses_api: false,
      recommended: false,
    };
  }

  guide(_channel: ByokChannel): ByokProviderGuide {
    return {
      monogram: "FA",
      accent: { bg: "#201e30", border: "#443d6b", text: "#c4bcf5" },
      tier: "router_fast",
      bestFor: "Ultra-low-latency GPU image endpoints",
      billingHint: "Pay-per-megapixel",
      howItWorks:
        "Dispatches direct requests to fal.run using fal's native Authorization: Key header for rapid turnaround.",
      setupSteps: [
        "Open fal.ai/dashboard/keys and generate a key_id:key_secret pair.",
        "Select FLUX.2 Pro for flagship polish, Nano Banana Pro for vivid edits, or FLUX.2 Flex for speed.",
        "Save & verify to validate your fal Key credentials directly.",
      ],
      models: [
        {
          id: "fal-ai/flux-2-pro",
          label: "FLUX.2 Pro",
          role: "Fast Flagship",
          summary: "High-detail FLUX rendering served on fal's low-latency inference fleet.",
        },
        {
          id: "fal-ai/nano-banana-pro",
          label: "Nano Banana Pro",
          role: "Expressive",
          summary: "Vibrant editorial color and responsive compositional control.",
        },
        {
          id: "fal-ai/flux-2-flex",
          label: "FLUX.2 Flex",
          role: "Rapid Drafts",
          summary: "Fast, flexible model for rapid multi-variation exploration.",
        },
      ],
    };
  }
}
