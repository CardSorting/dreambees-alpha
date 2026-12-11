// [LAYER: UI]
import { useCallback, useEffect, useMemo, useState } from "react";
import { useLocation } from "react-router-dom";
import { byokChannelRouter } from "../byok/router";
import {
  parseByokStorePath,
  type ByokChannel,
  type ByokChannelInfo,
  type ByokModelExperienceSummary,
} from "../types/micro";
import { ByokModelDetailPage } from "./byok/ByokModelDetailPage";
import { ByokProviderDetailPage } from "./byok/ByokProviderDetailPage";
import { ByokStoreCatalogView } from "./byok/ByokStoreCatalogView";

interface ByokSettingsPanelProps {
  channel: ByokChannel;
  channelInfo: ByokChannelInfo | null;
  onChannelInfoChange: (info: ByokChannelInfo) => void;
  onToast: (message: string) => void;
}

/**
 * Modular BYOK App Store Router Shell.
 * Dispatches cleanly between:
 * - `/settings/byok/{image|text}` → Curated App Store Catalog
 * - `/settings/byok/{image|text}/{providerId}` → Dedicated Provider Storefront Page
 * - `/settings/byok/{image|text}/{providerId}/{modelId...}` → Specialized Model Experience Page
 */
export function ByokSettingsPanel({
  channel,
  channelInfo,
  onChannelInfoChange,
  onToast,
}: ByokSettingsPanelProps) {
  const location = useLocation();
  const [experiences, setExperiences] = useState<ByokModelExperienceSummary[]>([]);

  const presets = useMemo(
    () =>
      channelInfo?.presets?.length
        ? channelInfo.presets
        : byokChannelRouter.fallbackPresets(channel),
    [channel, channelInfo?.presets],
  );

  const refreshExperiences = useCallback(async () => {
    try {
      const res = await byokChannelRouter.listModelExperiences({ channel });
      setExperiences(res.models ?? []);
    } catch {
      // Non-fatal: catalog renders cleanly even if experiences haven't loaded
    }
  }, [channel]);

  useEffect(() => {
    void refreshExperiences();
  }, [refreshExperiences]);

  const parsedRoute = useMemo(
    () => parseByokStorePath(location.pathname) ?? { view: "catalog" as const, channel },
    [location.pathname, channel],
  );

  if (parsedRoute.view === "model") {
    return (
      <ByokModelDetailPage
        channel={channel}
        providerId={parsedRoute.providerId}
        modelId={parsedRoute.modelId}
        presets={presets}
        channelInfo={channelInfo}
        experiences={experiences}
        onChannelInfoChange={onChannelInfoChange}
        onExperiencesChanged={refreshExperiences}
        onToast={onToast}
      />
    );
  }

  if (parsedRoute.view === "provider") {
    return (
      <ByokProviderDetailPage
        channel={channel}
        providerId={parsedRoute.providerId}
        presets={presets}
        channelInfo={channelInfo}
        experiences={experiences}
        onChannelInfoChange={onChannelInfoChange}
        onToast={onToast}
      />
    );
  }

  return (
    <ByokStoreCatalogView
      channel={channel}
      channelInfo={channelInfo}
      presets={presets}
      experiences={experiences}
    />
  );
}
