// [LAYER: UI]
import type { ByokChannel, ByokProviderPreset } from "../../../types/micro.ts";
import type { ByokProviderGuide, ByokProviderModule } from "../types.ts";

export class StabilityProviderModule implements ByokProviderModule {
  readonly id = "stability";
  readonly displayName = "Stability AI";

  imagePreset(): ByokProviderPreset {
    return {
      id: this.id,
      channel: "image",
      category: "cloud",
      wire_protocol: "stability_v2_beta",
      auth_scheme: "bearer",
      name: "Stability AI",
      description: "Stable Image Ultra, Core, and SD 3.5 Large via v2beta.",
      base_url: "https://api.stability.ai",
      default_model: "stable-image-ultra",
      recommended_models: ["stable-image-ultra", "stable-image-core", "sd3.5-large"],
      default_image_model: "stable-image-ultra",
      default_luna_model: "gpt-6-luna",
      key_placeholder: "sk-...",
      key_prefix_hint: "sk-",
      docs_url: "https://platform.stability.ai/account/keys",
      models_url: "https://platform.stability.ai/docs/api-reference",
      requires_api_key: true,
      supports_responses_api: false,
      recommended: false,
    };
  }

  guide(_channel: ByokChannel): ByokProviderGuide {
    return {
      monogram: "ST",
      accent: { bg: "#211e30", border: "#423a66", text: "#c1b6f5" },
      tier: "flagship",
      bestFor: "Painterly illustration & Stable Image Ultra",
      billingHint: "Credit-based",
      howItWorks:
        "Sends native multipart/form-data requests directly to Stability AI's v2beta Stable Image endpoints and verifies via /v1/user/account.",
      setupSteps: [
        "Open platform.stability.ai/account/keys and copy your sk- API key.",
        "Choose Stable Image Ultra for peak realism, Core for everyday speed, or SD 3.5 Large for stylized art.",
        "Save & verify to check account credentials directly against Stability AI.",
      ],
      models: [
        {
          id: "stable-image-ultra",
          label: "Stable Image Ultra",
          role: "Highest Detail",
          summary: "Flagship photorealism, fine surface lighting, and complex multi-subject scenes.",
        },
        {
          id: "stable-image-core",
          label: "Stable Image Core",
          role: "Everyday",
          summary: "Fast, low-credit renders with dependable framing and color balance.",
        },
        {
          id: "sd3.5-large",
          label: "SD 3.5 Large",
          role: "Stylized",
          summary: "Versatile open-lineage aesthetic great for illustration, concept art, and film stills.",
        },
      ],
    };
  }
}
