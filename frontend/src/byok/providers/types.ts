// [LAYER: UI]
import type { ByokChannel, ByokProviderPreset } from "../../types/micro.ts";

/**
 * Pedagogical workflow grouping so creators immediately recognize *why*
 * they might pick a provider instead of scanning an undifferentiated list.
 */
export type ByokProviderTier = "flagship" | "router_fast" | "local_custom";

export interface ByokProviderAccent {
  /** Subtle dark-mode surface tint for the provider monogram badge. */
  bg: string;
  /** Tinted 1px border harmonized with warm charcoal surfaces. */
  border: string;
  /** Crisp foreground ink for the monogram mark. */
  text: string;
}

export interface ByokModelGuide {
  /** Exact upstream model slug sent to the API. */
  id: string;
  /** Human-friendly name shown first in the model selector. */
  label: string;
  /** Short role cue (e.g. "Balanced", "Fastest", "Typography", "Reasoning"). */
  role: string;
  /** Plain-English guidance on when to choose this model. */
  summary: string;
}

export interface ByokProviderGuide {
  /** 1-2 character brand monogram for rapid visual recognition. */
  monogram: string;
  /** Tasteful low-saturation dark-mode tint. */
  accent: ByokProviderAccent;
  /** Workflow tier for grouped directory presentation. */
  tier: ByokProviderTier;
  /** 3-7 word scannable strength shown right in the directory row. */
  bestFor: string;
  /** Plain-English billing cue ("Pay-per-image", "Pay-per-token", "Free local", etc.). */
  billingHint: string;
  /** Plain-English explanation of how Dreambees connects & routes requests here. */
  howItWorks: string;
  /** Three clear, provider-specific onboarding steps. */
  setupSteps: [string, string, string];
  /** Human-readable model cards aligned with `recommended_models`. */
  models: ByokModelGuide[];
}

export interface ByokProviderGroup {
  tier: ByokProviderTier;
  title: string;
  subtitle: string;
  presets: ByokProviderPreset[];
}

export interface ByokProviderModule {
  readonly id: string;
  readonly displayName: string;
  imagePreset?(): ByokProviderPreset;
  textPreset?(): ByokProviderPreset;
  guide(channel: ByokChannel): ByokProviderGuide;
}
