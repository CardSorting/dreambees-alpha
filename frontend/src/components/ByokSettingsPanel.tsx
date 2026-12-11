// [LAYER: UI]
import { useEffect, useMemo, useState } from "react";
import {
  AlertCircle,
  ArrowRight,
  BookOpen,
  Check,
  CheckCircle2,
  ChevronDown,
  ChevronUp,
  Cpu,
  ExternalLink,
  Eye,
  EyeOff,
  Image as ImageIcon,
  Loader2,
  Lock,
  MessageSquareText,
  RefreshCw,
  RotateCcw,
  Search,
  ShieldCheck,
  SlidersHorizontal,
  Sparkles,
  Trash2,
} from "lucide-react";
import type { ByokProviderTier } from "../byok/providers/index";
import { byokChannelRouter } from "../byok/router";
import {
  formatByokKeySource,
  formatByokStatusSummary,
  validateByokKeyDraft,
  type ByokChannel,
  type ByokChannelInfo,
  type ByokProviderPreset,
  type ByokVerificationState,
} from "../types/micro";

interface ByokSettingsPanelProps {
  channel: ByokChannel;
  channelInfo: ByokChannelInfo | null;
  onChannelInfoChange: (info: ByokChannelInfo) => void;
  onToast: (message: string) => void;
}

const TIER_TABS: Array<{ id: "all" | ByokProviderTier; label: string }> = [
  { id: "all", label: "All" },
  { id: "flagship", label: "Direct" },
  { id: "router_fast", label: "Hubs" },
  { id: "local_custom", label: "Local" },
];

export function ByokSettingsPanel({
  channel,
  channelInfo,
  onChannelInfoChange,
  onToast,
}: ByokSettingsPanelProps) {
  const isImage = channel === "image";
  const schema = byokChannelRouter.schema(channel);
  const factory = byokChannelRouter.factory;

  const presets = useMemo(
    () =>
      channelInfo?.presets?.length
        ? channelInfo.presets
        : byokChannelRouter.fallbackPresets(channel),
    [channel, channelInfo?.presets],
  );
  const isConnected = Boolean(channelInfo?.api_key_configured);
  const connectedProviderId = isConnected ? channelInfo?.provider_id ?? null : null;

  const [tierFilter, setTierFilter] = useState<"all" | ByokProviderTier>("all");
  const [providerQuery, setProviderQuery] = useState("");
  const [providerId, setProviderId] = useState<string>("openai");
  const [replacingKey, setReplacingKey] = useState(false);
  const [guideOpen, setGuideOpen] = useState(true);
  const [apiKeyDraft, setApiKeyDraft] = useState("");
  const [showKey, setShowKey] = useState(false);
  const [persistKey, setPersistKey] = useState(true);
  const [baseUrlDraft, setBaseUrlDraft] = useState("https://api.openai.com/v1");
  const [modelDraft, setModelDraft] = useState(isImage ? "gpt-image-2.6-sunburst" : "gpt-6-luna");
  const [advancedOpen, setAdvancedOpen] = useState(false);
  const [pricingOpen, setPricingOpen] = useState(false);

  const [saving, setSaving] = useState(false);
  const [testing, setTesting] = useState(false);
  const [resettingCircuit, setResettingCircuit] = useState(false);
  const [formError, setFormError] = useState<string | null>(null);
  const [probeResult, setProbeResult] = useState<ByokVerificationState | null>(null);
  const [hydratedKey, setHydratedKey] = useState<string | null>(null);

  useEffect(() => {
    setReplacingKey(false);
    setTierFilter("all");
    setProviderQuery("");
    setApiKeyDraft("");
    setShowKey(false);
    setFormError(null);
    setProbeResult(null);
    setAdvancedOpen(false);
    setPricingOpen(false);
    setHydratedKey(null);
  }, [channel]);

  useEffect(() => {
    if (!channelInfo) return;
    const key = `${channel}:${channelInfo.provider_id}:${channelInfo.base_url}:${channelInfo.model}:${channelInfo.persisted}:${channelInfo.api_key_configured}`;
    if (hydratedKey !== key) {
      setProviderId(channelInfo.provider_id || "openai");
      setBaseUrlDraft(channelInfo.base_url || "https://api.openai.com/v1");
      setModelDraft(channelInfo.model || (isImage ? "gpt-image-2.6-sunburst" : "gpt-6-luna"));
      setPersistKey(
        channelInfo.persistence_available
          ? channelInfo.api_key_configured
            ? channelInfo.persisted
            : true
          : false,
      );
      setGuideOpen(!channelInfo.api_key_configured);
      setHydratedKey(key);
    }
  }, [channel, channelInfo, hydratedKey, isImage]);

  const activePreset = useMemo(
    () => presets.find((p) => p.id === providerId) ?? presets[0],
    [presets, providerId],
  );

  const activeGuide = useMemo(
    () => factory.getGuide(activePreset?.id ?? providerId, channel),
    [factory, activePreset?.id, providerId, channel],
  );

  const groupedPresets = useMemo(
    () => factory.groupPresetsByTier(presets, channel, providerQuery, tierFilter),
    [factory, presets, channel, providerQuery, tierFilter],
  );

  const totalVisiblePresets = useMemo(
    () => groupedPresets.reduce((sum, g) => sum + g.presets.length, 0),
    [groupedPresets],
  );

  const viewingConnectedProvider = Boolean(
    isConnected && connectedProviderId && connectedProviderId === activePreset?.id,
  );

  const connectedPreset = useMemo(
    () => (connectedProviderId ? presets.find((p) => p.id === connectedProviderId) ?? null : null),
    [presets, connectedProviderId],
  );

  const keyHintCheck = useMemo(
    () => validateByokKeyDraft(apiKeyDraft, activePreset?.key_prefix_hint ?? null),
    [apiKeyDraft, activePreset?.key_prefix_hint],
  );

  const displayedVerification = viewingConnectedProvider
    ? probeResult ?? channelInfo?.verification ?? null
    : probeResult;

  const statusSummary = formatByokStatusSummary(isConnected, channelInfo?.verification?.status);
  const showKeyForm = !viewingConnectedProvider || replacingKey;
  const modelChangedOnConnected =
    viewingConnectedProvider && Boolean(channelInfo) && modelDraft.trim() !== channelInfo?.model;

  const handleSelectPreset = (preset: ByokProviderPreset) => {
    setProviderId(preset.id);
    if (isConnected && channelInfo && preset.id === channelInfo.provider_id) {
      setBaseUrlDraft(channelInfo.base_url);
      setModelDraft(channelInfo.model);
      setReplacingKey(false);
      setGuideOpen(false);
    } else {
      setBaseUrlDraft(preset.base_url);
      setModelDraft(preset.default_model);
      setGuideOpen(true);
    }
    setProbeResult(null);
    setFormError(null);
    setAdvancedOpen(preset.id === "custom" || preset.id === "litellm" || preset.id === "ollama");
  };

  const handleTestConnection = async (useDraftOverrides: boolean) => {
    setFormError(null);
    if (useDraftOverrides && apiKeyDraft.trim() && keyHintCheck?.level === "error") {
      setFormError(keyHintCheck.message);
      return;
    }
    setTesting(true);
    try {
      const result = await byokChannelRouter.verifyConnection(
        channel,
        useDraftOverrides
          ? {
              provider_id: providerId,
              api_key: apiKeyDraft.trim() || undefined,
              base_url: baseUrlDraft.trim() || undefined,
              model: modelDraft.trim() || undefined,
            }
          : {},
      );
      setProbeResult(result);
      if (!useDraftOverrides) {
        const refreshed = await byokChannelRouter.getChannelInfo(channel);
        onChannelInfoChange(refreshed);
      }
      if (result.status === "verified") {
        onToast(`${activePreset?.name ?? (isImage ? "Image" : "Text AI")} verified`);
      } else if (result.message) {
        onToast(result.message);
      }
    } catch (err) {
      setFormError(err instanceof Error ? err.message : "Connection test failed");
    } finally {
      setTesting(false);
    }
  };

  const handleSaveCredentials = async () => {
    setFormError(null);
    const trimmedKey = apiKeyDraft.trim();
    if ((!viewingConnectedProvider || !isConnected) && !trimmedKey && activePreset?.requires_api_key) {
      setFormError(`Paste your ${activePreset.name} API key to connect.`);
      return;
    }
    if (trimmedKey && keyHintCheck?.level === "error") {
      setFormError(keyHintCheck.message);
      return;
    }

    setSaving(true);
    try {
      const updated = await byokChannelRouter.updateConfig(channel, {
        provider_id: providerId,
        api_key: trimmedKey || undefined,
        persist_key: channelInfo?.persistence_available ? persistKey : false,
        base_url: baseUrlDraft.trim() || undefined,
        model: modelDraft.trim() || undefined,
      });
      onChannelInfoChange(updated);
      setApiKeyDraft("");
      setShowKey(false);

      if (updated.api_key_configured) {
        setTesting(true);
        try {
          const verified = await byokChannelRouter.verifyConnection(channel, {});
          setProbeResult(verified);
          const refreshed = await byokChannelRouter.getChannelInfo(channel);
          onChannelInfoChange(refreshed);
          if (verified.status === "verified") {
            setReplacingKey(false);
            setGuideOpen(false);
            onToast(`${activePreset?.name ?? "Provider"} connected and verified`);
          } else {
            onToast("Saved key, but verification reported an issue");
          }
        } finally {
          setTesting(false);
        }
      } else {
        setReplacingKey(false);
        onToast(`Saved ${isImage ? "image" : "text AI"} provider preferences`);
      }
    } catch (err) {
      setFormError(err instanceof Error ? err.message : "Failed to save BYOK configuration");
    } finally {
      setSaving(false);
    }
  };

  const handleDisconnect = async () => {
    setFormError(null);
    setSaving(true);
    try {
      const updated = await byokChannelRouter.updateConfig(channel, { clear_api_key: true });
      onChannelInfoChange(updated);
      setApiKeyDraft("");
      setProbeResult(null);
      setReplacingKey(false);
      setGuideOpen(true);
      onToast(
        isImage
          ? "Image API key cleared — local Traditional ML remains active at $0.00"
          : "Text AI API key cleared — local ML creative planning remains active",
      );
    } catch (err) {
      setFormError(err instanceof Error ? err.message : "Failed to clear API key");
    } finally {
      setSaving(false);
    }
  };

  const handleTogglePersistence = async (nextPersist: boolean) => {
    setPersistKey(nextPersist);
    if (!viewingConnectedProvider || replacingKey || !channelInfo?.persistence_available) return;
    setSaving(true);
    try {
      const updated = await byokChannelRouter.updateConfig(channel, {
        persist_key: nextPersist,
      });
      onChannelInfoChange(updated);
      onToast(
        nextPersist
          ? "Key sealed to local encrypted vault"
          : "Key switched to session memory only",
      );
    } catch (err) {
      setFormError(err instanceof Error ? err.message : "Failed to update storage mode");
    } finally {
      setSaving(false);
    }
  };

  const handleSaveAdvancedOverrides = async () => {
    setFormError(null);
    setSaving(true);
    try {
      const updated = await byokChannelRouter.updateConfig(channel, {
        provider_id: providerId,
        base_url: baseUrlDraft.trim() || undefined,
        model: modelDraft.trim() || undefined,
      });
      onChannelInfoChange(updated);
      setProbeResult(null);
      onToast(`Saved ${activePreset?.name ?? "provider"} model & endpoint`);
    } catch (err) {
      setFormError(err instanceof Error ? err.message : "Invalid endpoint or model settings");
    } finally {
      setSaving(false);
    }
  };

  const handleResetCircuit = async () => {
    setFormError(null);
    setResettingCircuit(true);
    try {
      const targetId = channelInfo?.route?.provider_id ?? channelInfo?.provider_id ?? providerId;
      await byokChannelRouter.resetRouterCircuit(targetId);
      const refreshed = await byokChannelRouter.getChannelInfo(channel);
      onChannelInfoChange(refreshed);
      onToast("Router circuit breaker reset");
    } catch (err) {
      setFormError(err instanceof Error ? err.message : "Failed to reset router circuit");
    } finally {
      setResettingCircuit(false);
    }
  };

  const statusPillClass =
    statusSummary.tone === "success"
      ? "border-[#3c5945] bg-[#1b2b20] text-[#b0d3bb]"
      : statusSummary.tone === "danger"
        ? "border-[#6e3f43] bg-[#2c1b1d] text-[#ffb3b3]"
        : statusSummary.tone === "accent"
          ? "border-[#5d4338] bg-[#2a201b] text-[#edab93]"
          : "border-[#3c3c3d] bg-[#202122] text-[#b5b2af]";

  const telemetry = channelInfo?.telemetry;
  const activeHealth = viewingConnectedProvider ? channelInfo?.health ?? null : null;
  const circuitMeta = activeHealth
    ? factory.formatCircuitState(activeHealth.circuit_state)
    : null;
  const tierMeta = factory.tierMeta(activeGuide.tier);

  const activeProtocolLabel = activePreset
    ? factory.formatWireProtocol(activePreset.wire_protocol)
    : "OpenAI compatible";
  const activeAuthLabel = activePreset
    ? factory.formatAuthScheme(activePreset.auth_scheme)
    : "Bearer token";

  const hasCustomModelDraft =
    modelDraft.trim().length > 0 && !activeGuide.models.some((m) => m.id === modelDraft.trim());

  return (
    <section
      id={`byok-${channel}`}
      aria-labelledby={`byok-${channel}-heading`}
      className="pb-8 pt-1"
    >
      {/* Channel Header + Live Status */}
      <div className="mb-5 flex flex-wrap items-start justify-between gap-3">
        <div className="max-w-[62ch]">
          <h2
            id={`byok-${channel}-heading`}
            className="flex items-center gap-2 text-[17px] font-semibold tracking-[-0.02em] text-[#f3f0ec]"
          >
            {isImage ? (
              <ImageIcon className="h-4 w-4 text-[#edab93]" />
            ) : (
              <MessageSquareText className="h-4 w-4 text-[#edab93]" />
            )}
            {isImage ? "Choose an Image Provider" : "Choose a Text AI Provider"}
          </h2>
          <p className="mt-1 text-[13px] leading-[1.55] text-[#b5b2af]">
            {isImage
              ? "Pick a provider on the left to compare models, follow its quick setup guide, and connect your key. Local Traditional ML remains free whenever no key is connected."
              : "Pick a provider on the left to power Luna art direction and prompt critique. Repeatable style tweaks always stay free on local Traditional ML."}
          </p>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <code className="rounded-[6px] border border-[#303132] bg-[#171819] px-2 py-1 font-mono text-[11px] text-[#a19e9c]">
            {schema.apiBasePath}
          </code>
          <span
            className={`inline-flex items-center gap-1.5 rounded-full border px-3 py-1 text-[11.5px] font-medium ${statusPillClass}`}
          >
            <span
              className={`h-1.5 w-1.5 rounded-full ${
                statusSummary.tone === "success"
                  ? "bg-[#b0d3bb]"
                  : statusSummary.tone === "danger"
                    ? "bg-[#ffb3b3]"
                    : statusSummary.tone === "accent"
                      ? "bg-[#edab93]"
                      : "bg-[#8d8a88]"
              }`}
            />
            {statusSummary.label}
          </span>
        </div>
      </div>

      {/* Familiar Master-Detail Provider Workspace */}
      <div className="grid grid-cols-1 gap-5 lg:grid-cols-[316px_minmax(0,1fr)] lg:items-start">
        {/* LEFT RAIL: Grouped, Scannable Provider Directory */}
        <aside
          aria-label={`${isImage ? "Image" : "Text AI"} provider directory`}
          className="overflow-hidden rounded-[14px] border border-[#303132] bg-[#1b1c1d]"
        >
          {/* Search + Workflow Tier Filter */}
          <div className="space-y-2.5 border-b border-[#2b2c2d] p-3">
            <div className="relative">
              <Search className="pointer-events-none absolute left-3 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-[#8d8a88]" />
              <input
                type="search"
                value={providerQuery}
                onChange={(e) => setProviderQuery(e.target.value)}
                placeholder="Search providers, models, or goals…"
                aria-label="Search providers, models, or goals"
                className="h-[34px] w-full rounded-[8px] border border-[#303132] bg-[#141516] pl-8 pr-3 text-[12px] text-[#f3f0ec] placeholder:text-[#7f7c79] focus:border-[#edab93] focus:outline-none"
              />
            </div>

            <div
              className="grid grid-cols-4 gap-0.5 rounded-[8px] border border-[#2b2c2d] bg-[#141516] p-0.5"
              role="group"
              aria-label="Filter providers by workflow tier"
            >
              {TIER_TABS.map((tab) => (
                <button
                  key={tab.id}
                  type="button"
                  aria-pressed={tierFilter === tab.id}
                  onClick={() => setTierFilter(tab.id)}
                  className={`whitespace-nowrap rounded-[6px] px-1.5 py-1 text-[11px] font-medium transition ${
                    tierFilter === tab.id
                      ? "bg-[#292a2b] text-[#f3f0ec]"
                      : "text-[#a19e9c] hover:text-[#f3f0ec]"
                  }`}
                >
                  {tab.label}
                </button>
              ))}
            </div>
          </div>

          {/* Grouped Provider List */}
          <div
            role="listbox"
            aria-label={`${isImage ? "Image" : "Text AI"} BYOK providers`}
            className="max-h-[420px] space-y-4 overflow-y-auto p-2.5 lg:max-h-[680px]"
          >
            {totalVisiblePresets === 0 ? (
              <div className="rounded-[10px] border border-dashed border-[#343537] bg-[#161718] px-3.5 py-5 text-center text-[12px] text-[#a19e9c]">
                <p>No providers match “{providerQuery.trim()}”.</p>
                <button
                  type="button"
                  onClick={() => {
                    setProviderQuery("");
                    setTierFilter("all");
                  }}
                  className="mt-2 font-medium text-[#edab93] underline-offset-4 hover:underline"
                >
                  Show all {presets.length} providers
                </button>
              </div>
            ) : (
              groupedPresets.map((group) => (
                <div key={group.tier}>
                  <div className="mb-1.5 flex items-center justify-between px-2">
                    <span className="text-[10.5px] font-semibold uppercase tracking-[0.06em] text-[#8d8a88]">
                      {group.title}
                    </span>
                    <span className="font-mono text-[10px] text-[#75726f]">
                      {group.presets.length}
                    </span>
                  </div>

                  <div className="space-y-1">
                    {group.presets.map((preset) => {
                      const guide = factory.getGuide(preset.id, channel);
                      const selected = preset.id === activePreset?.id;
                      const activeLive = connectedProviderId === preset.id;

                      return (
                        <button
                          key={preset.id}
                          type="button"
                          role="option"
                          aria-selected={selected}
                          onClick={() => handleSelectPreset(preset)}
                          className={`group flex w-full items-center gap-2.5 rounded-[10px] border px-2.5 py-2 text-left transition ${
                            selected
                              ? "border-[#edab93]/80 bg-[#28201d] text-[#f3f0ec]"
                              : "border-transparent bg-transparent text-[#b5b2af] hover:border-[#2e2f30] hover:bg-[#222324] hover:text-[#f3f0ec]"
                          }`}
                        >
                          {/* Brand Monogram Badge */}
                          <span
                            aria-hidden="true"
                            style={{
                              backgroundColor: guide.accent.bg,
                              borderColor: guide.accent.border,
                              color: guide.accent.text,
                            }}
                            className="flex h-8 w-8 shrink-0 items-center justify-center rounded-[8px] border font-mono text-[11px] font-semibold tracking-[-0.02em]"
                          >
                            {guide.monogram}
                          </span>

                          <div className="min-w-0 flex-1">
                            <div className="flex items-center justify-between gap-1.5">
                              <span
                                className={`truncate text-[12.5px] font-semibold ${
                                  selected ? "text-[#f3f0ec]" : "text-[#e5e1dc]"
                                }`}
                              >
                                {preset.name}
                              </span>
                              {activeLive ? (
                                <span className="inline-flex shrink-0 items-center gap-1 rounded-full border border-[#3c5945] bg-[#1a291f] px-1.5 py-0.5 text-[9.5px] font-medium text-[#b0d3bb]">
                                  <span className="h-1.5 w-1.5 rounded-full bg-[#b0d3bb]" />
                                  Active
                                </span>
                              ) : preset.recommended ? (
                                <span className="shrink-0 rounded-full bg-[#362821] px-1.5 py-0.5 text-[9.5px] font-medium text-[#edab93]">
                                  Default
                                </span>
                              ) : null}
                            </div>
                            <p className="mt-0.5 truncate text-[11px] text-[#9b9895]">
                              {guide.bestFor}
                            </p>
                          </div>
                        </button>
                      );
                    })}
                  </div>
                </div>
              ))
            )}
          </div>

          <div className="flex items-center justify-between border-t border-[#2b2c2d] bg-[#161718] px-3.5 py-2 text-[11px] text-[#8d8a88]">
            <span>
              {totalVisiblePresets} of {presets.length} providers
            </span>
            <span className="font-mono text-[10.5px]">
              {isImage ? "Image channel" : "Text AI channel"}
            </span>
          </div>
        </aside>

        {/* RIGHT CANVAS: Guided Provider Setup & Connection Workspace */}
        <div className="space-y-4">
          {/* Quiet Orientation Banner when Inspecting a Different Provider while Connected */}
          {isConnected && connectedPreset && !viewingConnectedProvider && (
            <div className="flex flex-wrap items-center justify-between gap-2 rounded-[10px] border border-[#34493b] bg-[#18221b] px-4 py-2.5 text-[12px] text-[#cfe5d6]">
              <div className="flex flex-wrap items-center gap-2">
                <CheckCircle2 className="h-3.5 w-3.5 shrink-0 text-[#b0d3bb]" />
                <span>
                  Currently connected to{" "}
                  <strong className="font-semibold text-[#f3f0ec]">{connectedPreset.name}</strong>
                  {channelInfo?.key_hint ? (
                    <code className="ml-1.5 rounded bg-[#121914] px-1.5 py-0.5 font-mono text-[11px] text-[#b0d3bb]">
                      {channelInfo.key_hint}
                    </code>
                  ) : null}
                </span>
              </div>
              <button
                type="button"
                onClick={() => handleSelectPreset(connectedPreset)}
                className="inline-flex items-center gap-1 font-medium text-[#b0d3bb] underline-offset-4 hover:underline"
              >
                Back to active
                <ArrowRight className="h-3.5 w-3.5" />
              </button>
            </div>
          )}

          {/* Main Provider Setup Card */}
          <div className="rounded-[14px] border border-[#3c3c3d] bg-[#202122] p-5">
            {/* Provider Identity Header */}
            <div className="flex flex-wrap items-start justify-between gap-4 border-b border-[#303132] pb-4">
              <div className="flex items-start gap-3.5">
                <span
                  aria-hidden="true"
                  style={{
                    backgroundColor: activeGuide.accent.bg,
                    borderColor: activeGuide.accent.border,
                    color: activeGuide.accent.text,
                  }}
                  className="flex h-11 w-11 shrink-0 items-center justify-center rounded-[11px] border font-mono text-[14px] font-semibold tracking-[-0.02em]"
                >
                  {activeGuide.monogram}
                </span>

                <div className="min-w-0">
                  <div className="flex flex-wrap items-center gap-2">
                    <h3 className="text-[17px] font-semibold tracking-[-0.02em] text-[#f3f0ec]">
                      {activePreset?.name ?? "Custom Provider"}
                    </h3>
                    {viewingConnectedProvider && (
                      <span className="inline-flex items-center gap-1 rounded-full border border-[#3c5945] bg-[#1a291f] px-2 py-0.5 text-[10.5px] font-medium text-[#b0d3bb]">
                        <span className="h-1.5 w-1.5 rounded-full bg-[#b0d3bb]" />
                        Connected
                      </span>
                    )}
                  </div>
                  <p className="mt-0.5 text-[13px] text-[#c7c3be]">{activeGuide.bestFor}</p>
                  <div className="mt-2 flex flex-wrap items-center gap-1.5 text-[11px]">
                    <span className="rounded-[6px] border border-[#303132] bg-[#171819] px-2 py-0.5 text-[#b5b2af]">
                      {tierMeta.shortLabel}
                    </span>
                    <span className="rounded-[6px] border border-[#303132] bg-[#171819] px-2 py-0.5 text-[#b5b2af]">
                      {activeGuide.billingHint}
                    </span>
                    {activePreset && activePreset.auth_scheme !== "bearer" && (
                      <span className="rounded-[6px] border border-[#303132] bg-[#171819] px-2 py-0.5 font-mono text-[10.5px] text-[#d7d3cf]">
                        Header: {activeAuthLabel}
                      </span>
                    )}
                  </div>
                </div>
              </div>

              {/* Direct External Key & Docs Links */}
              <div className="flex flex-wrap items-center gap-2">
                {activePreset?.docs_url && (
                  <a
                    href={activePreset.docs_url}
                    target="_blank"
                    rel="noopener noreferrer"
                    className="nova-btn !min-h-[36px] !border-[#5d4338] !bg-[#28201d] !px-3 !text-[12px] !text-[#f5c0ac] hover:!bg-[#332723]"
                  >
                    {factory.docsLinkLabel(activePreset)}
                    <ExternalLink className="h-3.5 w-3.5" />
                  </a>
                )}
                {activePreset?.models_url && (
                  <a
                    href={activePreset.models_url}
                    target="_blank"
                    rel="noopener noreferrer"
                    className="nova-btn !min-h-[36px] !px-3 !text-[12px]"
                  >
                    Models
                    <ExternalLink className="h-3.5 w-3.5" />
                  </a>
                )}
              </div>
            </div>

            {/* Active Connection Management Box (when viewing the currently connected provider) */}
            {viewingConnectedProvider && !replacingKey && (
              <div className="mt-4 rounded-[11px] border border-[#34493b] bg-[#17211a] p-4">
                <div className="flex flex-wrap items-center justify-between gap-3">
                  <div className="min-w-0 space-y-1">
                    <div className="flex flex-wrap items-center gap-2">
                      <span className="text-[13px] font-semibold text-[#f3f0ec]">
                        Active credentials
                      </span>
                      {channelInfo?.key_hint && (
                        <code className="rounded-[6px] border border-[#2c4033] bg-[#121a15] px-2 py-0.5 font-mono text-[11.5px] text-[#edab93]">
                          {channelInfo.key_hint}
                        </code>
                      )}
                      <span className="inline-flex items-center gap-1 rounded-[6px] border border-[#2c4033] bg-[#121a15] px-2 py-0.5 text-[11px] text-[#b5b2af]">
                        <Lock className="h-3 w-3 text-[#b0d3bb]" />
                        {formatByokKeySource(channelInfo?.key_source ?? "memory")}
                      </span>
                      {activeHealth && circuitMeta && (
                        <span
                          className={`inline-flex items-center gap-1 rounded-[6px] border px-2 py-0.5 text-[10.5px] font-medium ${
                            circuitMeta.tone === "danger"
                              ? "border-[#6e3f43] bg-[#2c1b1d] text-[#ffb3b3]"
                              : circuitMeta.tone === "warning"
                                ? "border-[#6a5233] bg-[#2b2217] text-[#f2cc92]"
                                : "border-[#2c4033] bg-[#121a15] text-[#b0d3bb]"
                          }`}
                        >
                          Router: {circuitMeta.label}
                          {activeHealth.avg_latency_ms !== null && (
                            <span className="font-mono text-[#a19e9c]">
                              · {activeHealth.avg_latency_ms}ms
                            </span>
                          )}
                        </span>
                      )}
                    </div>
                    <p className="truncate font-mono text-[11px] text-[#9eb5a6]">
                      {channelInfo?.base_url} · {channelInfo?.model}
                    </p>
                  </div>

                  <div className="flex flex-wrap items-center gap-2">
                    {activeHealth && activeHealth.circuit_state !== "closed" && (
                      <button
                        type="button"
                        disabled={resettingCircuit || saving}
                        onClick={() => void handleResetCircuit()}
                        className="nova-btn !min-h-[34px] !border-[#6a5233] !px-2.5 !text-[11.5px] !text-[#f2cc92] hover:!bg-[#2b2217]"
                      >
                        {resettingCircuit ? (
                          <Loader2 className="h-3.5 w-3.5 animate-spin" />
                        ) : (
                          <RotateCcw className="h-3.5 w-3.5" />
                        )}
                        Reset circuit
                      </button>
                    )}
                    <button
                      type="button"
                      disabled={testing || saving}
                      onClick={() => void handleTestConnection(false)}
                      className="nova-btn !min-h-[34px] !px-2.5 !text-[11.5px]"
                    >
                      {testing ? (
                        <Loader2 className="h-3.5 w-3.5 animate-spin" />
                      ) : (
                        <RefreshCw className="h-3.5 w-3.5" />
                      )}
                      Test
                    </button>
                    <button
                      type="button"
                      disabled={saving}
                      onClick={() => {
                        setReplacingKey(true);
                        setFormError(null);
                      }}
                      className="nova-btn !min-h-[34px] !px-2.5 !text-[11.5px]"
                    >
                      Replace key
                    </button>
                    <button
                      type="button"
                      disabled={saving}
                      onClick={() => void handleDisconnect()}
                      className="nova-btn !min-h-[34px] !border-[#56383b] !px-2.5 !text-[11.5px] !text-[#ffb3b3] hover:!bg-[#2f1e20]"
                    >
                      <Trash2 className="h-3.5 w-3.5" />
                      Disconnect
                    </button>
                  </div>
                </div>

                {channelInfo?.persistence_available && channelInfo.key_source !== "environment" && (
                  <div className="mt-3 flex flex-wrap items-center justify-between gap-2 border-t border-[#293d30] pt-2.5 text-[11.5px]">
                    <span className="text-[#b5b2af]">
                      Remember this key across restarts (AES-256-GCM local vault)
                    </span>
                    <button
                      type="button"
                      role="switch"
                      aria-checked={channelInfo.persisted}
                      disabled={saving}
                      onClick={() => void handleTogglePersistence(!channelInfo.persisted)}
                      className={`inline-flex items-center gap-1.5 rounded-full border px-2.5 py-0.5 text-[11px] font-medium transition ${
                        channelInfo.persisted
                          ? "border-[#3c5945] bg-[#1b2b20] text-[#b0d3bb]"
                          : "border-[#3c3c3d] bg-[#171819] text-[#b5b2af]"
                      }`}
                    >
                      <Lock className="h-3 w-3" />
                      {channelInfo.persisted ? "Encrypted on disk" : "Session memory only"}
                    </button>
                  </div>
                )}

                {channelInfo?.key_source === "environment" && (
                  <p className="mt-2.5 border-t border-[#293d30] pt-2 text-[11px] text-[#9eb5a6]">
                    Loaded from environment variable (
                    <code className="font-mono">
                      {isImage
                        ? "SUNBURST_API_KEY / OPENAI_API_KEY"
                        : "LUNA_API_KEY / OPENAI_API_KEY"}
                    </code>
                    ). You can override or disconnect it above.
                  </p>
                )}
              </div>
            )}

            {/* Pedagogical Quick-Start Guide ("How this provider works") */}
            <div className="mt-4 rounded-[10px] border border-[#2e2f31] bg-[#18191a]">
              <button
                type="button"
                aria-expanded={guideOpen}
                onClick={() => setGuideOpen((v) => !v)}
                className="flex w-full items-center justify-between gap-2 px-3.5 py-2.5 text-left text-[12px] font-medium text-[#d7d3cf] transition hover:text-[#f3f0ec]"
              >
                <span className="inline-flex items-center gap-2">
                  <BookOpen className="h-3.5 w-3.5 text-[#edab93]" />
                  How {activePreset?.name ?? "this provider"} works in Dreambees
                </span>
                {guideOpen ? (
                  <ChevronUp className="h-3.5 w-3.5 text-[#a19e9c]" />
                ) : (
                  <ChevronDown className="h-3.5 w-3.5 text-[#a19e9c]" />
                )}
              </button>

              {guideOpen && (
                <div className="space-y-3 border-t border-[#2a2b2c] px-3.5 py-3">
                  <p className="text-[12px] leading-[1.55] text-[#b5b2af]">
                    {activeGuide.howItWorks}
                  </p>
                  <ol className="space-y-1.5 text-[12px] text-[#d7d3cf]">
                    {activeGuide.setupSteps.map((step, idx) => (
                      <li key={idx} className="flex items-start gap-2.5">
                        <span className="mt-0.5 flex h-4 w-4 shrink-0 items-center justify-center rounded-full bg-[#2a211d] font-mono text-[10px] font-semibold text-[#edab93]">
                          {idx + 1}
                        </span>
                        <span className="leading-[1.45] text-[#c4c0bb]">{step}</span>
                      </li>
                    ))}
                  </ol>
                </div>
              )}
            </div>

            {/* Step 1: Visual Model Selection Cards */}
            <div className="mt-5">
              <div className="mb-2.5 flex flex-wrap items-center justify-between gap-2">
                <span className="text-[12.5px] font-semibold text-[#f3f0ec]">
                  1. Choose your {isImage ? "image" : "text AI"} model
                </span>
                {modelChangedOnConnected && !replacingKey && (
                  <button
                    type="button"
                    disabled={saving}
                    onClick={() => void handleSaveAdvancedOverrides()}
                    className="nova-btn nova-btn-primary !min-h-[30px] !px-3 !text-[11.5px]"
                  >
                    {saving ? (
                      <Loader2 className="h-3.5 w-3.5 animate-spin" />
                    ) : (
                      <Check className="h-3.5 w-3.5" />
                    )}
                    Apply model
                  </button>
                )}
              </div>

              <div
                className={`grid grid-cols-1 gap-2 ${
                  activeGuide.models.length > 1 ? "sm:grid-cols-2" : ""
                }`}
                role="radiogroup"
                aria-label={`Recommended models for ${activePreset?.name ?? "provider"}`}
              >
                {activeGuide.models.map((modelCard) => {
                  const chosen = modelDraft.trim() === modelCard.id;
                  return (
                    <button
                      key={modelCard.id}
                      type="button"
                      role="radio"
                      aria-checked={chosen}
                      onClick={() => setModelDraft(modelCard.id)}
                      className={`flex flex-col items-start rounded-[10px] border p-3 text-left transition ${
                        chosen
                          ? "border-[#edab93] bg-[#2a211d] text-[#f3f0ec]"
                          : "border-[#303132] bg-[#171819] text-[#b5b2af] hover:border-[#4b4a48] hover:text-[#f3f0ec]"
                      }`}
                    >
                      <div className="flex w-full items-center justify-between gap-2">
                        <div className="flex items-center gap-2 min-w-0">
                          <span className="truncate text-[13px] font-semibold text-[#f3f0ec]">
                            {modelCard.label}
                          </span>
                          <span
                            className={`shrink-0 rounded-[5px] px-1.5 py-0.5 text-[10px] font-medium ${
                              chosen
                                ? "bg-[#3c2b24] text-[#f5bca8]"
                                : "bg-[#232425] text-[#a19e9c]"
                            }`}
                          >
                            {modelCard.role}
                          </span>
                        </div>
                        <span
                          aria-hidden="true"
                          className={`flex h-4 w-4 shrink-0 items-center justify-center rounded-full border ${
                            chosen
                              ? "border-[#edab93] bg-[#edab93] text-[#171819]"
                              : "border-[#4b4a48]"
                          }`}
                        >
                          {chosen && <Check className="h-2.5 w-2.5 stroke-[3]" />}
                        </span>
                      </div>
                      <p className="mt-1 text-[11.5px] leading-[1.45] text-[#a8a4a0]">
                        {modelCard.summary}
                      </p>
                      <code className="mt-2 truncate font-mono text-[10.5px] text-[#8d8a88]">
                        {modelCard.id}
                      </code>
                    </button>
                  );
                })}
              </div>

              {hasCustomModelDraft && (
                <div className="mt-2 flex items-center justify-between rounded-[8px] border border-[#3c3c3d] bg-[#171819] px-3 py-1.5 text-[11.5px] text-[#c7c3be]">
                  <span>
                    Custom model ID active:{" "}
                    <code className="font-mono text-[#edab93]">{modelDraft}</code>
                  </span>
                  <button
                    type="button"
                    onClick={() => setModelDraft(activePreset?.default_model ?? modelDraft)}
                    className="text-[#a19e9c] underline-offset-4 hover:text-[#f3f0ec] hover:underline"
                  >
                    Reset to default
                  </button>
                </div>
              )}
            </div>

            {/* Step 2: Paste Key & Storage Policy (when connecting or replacing key) */}
            {showKeyForm && (
              <div className="mt-5 space-y-4 border-t border-[#303132] pt-5">
                <div className="grid grid-cols-1 gap-4 xl:grid-cols-[minmax(0,1.3fr)_minmax(0,1fr)]">
                  <div>
                    <label
                      htmlFor={`byok-${channel}-key-input`}
                      className="flex flex-wrap items-center justify-between gap-2 text-[12.5px] font-semibold text-[#f3f0ec]"
                    >
                      <span>2. API key</span>
                      {activePreset?.key_prefix_hint && (
                        <span className="font-mono text-[10.5px] font-normal text-[#8d8a88]">
                          Starts with {activePreset.key_prefix_hint}
                        </span>
                      )}
                    </label>
                    <div className="relative mt-1.5">
                      <input
                        id={`byok-${channel}-key-input`}
                        type={showKey ? "text" : "password"}
                        autoComplete="off"
                        spellCheck={false}
                        value={apiKeyDraft}
                        onChange={(e) => {
                          setApiKeyDraft(e.target.value);
                          setFormError(null);
                        }}
                        placeholder={
                          viewingConnectedProvider
                            ? `${channelInfo?.key_hint ?? "••••••••"} (enter new key to replace)`
                            : activePreset?.key_placeholder ?? "sk-..."
                        }
                        className="nova-input pr-11 font-mono text-[12.5px]"
                      />
                      <button
                        type="button"
                        onClick={() => setShowKey((v) => !v)}
                        aria-label={showKey ? "Hide API key" : "Show API key"}
                        className="absolute right-2 top-1/2 flex h-8 w-8 -translate-y-1/2 items-center justify-center rounded-md text-[#a19e9c] transition hover:bg-[#292a2b] hover:text-[#f3f0ec]"
                      >
                        {showKey ? <EyeOff className="h-4 w-4" /> : <Eye className="h-4 w-4" />}
                      </button>
                    </div>
                    {keyHintCheck ? (
                      <p
                        className={`mt-1.5 text-[11.5px] ${
                          keyHintCheck.level === "error"
                            ? "text-[#ffb3b3]"
                            : keyHintCheck.level === "warning"
                              ? "text-[#f2cc92]"
                              : "text-[#b0d3bb]"
                        }`}
                      >
                        {keyHintCheck.message}
                      </p>
                    ) : (
                      <p className="mt-1.5 text-[11.5px] text-[#a19e9c]">
                        {activePreset?.requires_api_key
                          ? isImage
                            ? "Used only for image renders — completely separate from your text AI key."
                            : "Used only for text reasoning, Luna art direction, and vision calls."
                          : "Optional for local servers. Enter a token like `ollama` to activate routing."}
                      </p>
                    )}
                  </div>

                  <div>
                    <span className="block text-[12.5px] font-semibold text-[#f3f0ec]">
                      Where to keep it
                    </span>
                    <div
                      className="mt-1.5 grid grid-cols-2 gap-1.5 rounded-[10px] border border-[#303132] bg-[#171819] p-1"
                      role="radiogroup"
                      aria-label="Key storage policy"
                    >
                      <button
                        type="button"
                        role="radio"
                        aria-checked={persistKey && Boolean(channelInfo?.persistence_available)}
                        disabled={!channelInfo?.persistence_available}
                        onClick={() => setPersistKey(true)}
                        className={`flex items-center justify-center gap-1.5 rounded-[7px] px-2.5 py-2 text-[12px] font-medium transition disabled:cursor-not-allowed disabled:opacity-60 ${
                          persistKey && channelInfo?.persistence_available
                            ? "bg-[#292a2b] text-[#f3f0ec]"
                            : "text-[#a19e9c] hover:text-[#f3f0ec]"
                        }`}
                      >
                        <Lock className="h-3.5 w-3.5 text-[#edab93]" />
                        Encrypted disk
                      </button>
                      <button
                        type="button"
                        role="radio"
                        aria-checked={!persistKey || !channelInfo?.persistence_available}
                        onClick={() => setPersistKey(false)}
                        className={`flex items-center justify-center gap-1.5 rounded-[7px] px-2.5 py-2 text-[12px] font-medium transition ${
                          !persistKey || !channelInfo?.persistence_available
                            ? "bg-[#292a2b] text-[#f3f0ec]"
                            : "text-[#a19e9c] hover:text-[#f3f0ec]"
                        }`}
                      >
                        <Cpu className="h-3.5 w-3.5 text-[#b5b2af]" />
                        Memory only
                      </button>
                    </div>
                    <p className="mt-1.5 text-[11.5px] text-[#a19e9c]">
                      {!channelInfo?.persistence_available
                        ? "Server is running in memory-only mode; keys clear on restart."
                        : persistKey
                          ? "Sealed with AES-256-GCM in your local data folder (0600 permissions)."
                          : "Held in backend RAM only and wiped automatically when you stop the server."}
                    </p>
                  </div>
                </div>

                {formError && (
                  <div
                    role="alert"
                    className="flex items-start gap-2 rounded-[9px] border border-[#6e3f43] bg-[#2a1a1c] px-3.5 py-2.5 text-[12.5px] text-[#ffd1d1]"
                  >
                    <AlertCircle className="mt-0.5 h-4 w-4 shrink-0 text-[#ffb3b3]" />
                    <span>{formError}</span>
                  </div>
                )}

                {/* Action Bar + Local Privacy Assurance */}
                <div className="flex flex-wrap items-center justify-between gap-3 border-t border-[#303132] pt-4">
                  <div className="flex flex-wrap items-center gap-2">
                    <button
                      type="button"
                      disabled={saving || testing}
                      onClick={() => void handleSaveCredentials()}
                      className="nova-btn nova-btn-primary"
                    >
                      {saving ? (
                        <Loader2 className="h-4 w-4 animate-spin" />
                      ) : (
                        <Check className="h-4 w-4" />
                      )}
                      {isConnected && !viewingConnectedProvider
                        ? `Switch to ${activePreset?.name.split(" ")[0] ?? "provider"}`
                        : "Save & verify key"}
                    </button>
                    <button
                      type="button"
                      disabled={testing || saving}
                      onClick={() => void handleTestConnection(true)}
                      className="nova-btn"
                    >
                      {testing ? (
                        <Loader2 className="h-4 w-4 animate-spin" />
                      ) : (
                        <Sparkles className="h-4 w-4 text-[#edab93]" />
                      )}
                      Test connection
                    </button>
                    {viewingConnectedProvider && replacingKey && (
                      <button
                        type="button"
                        disabled={saving || testing}
                        onClick={() => {
                          setReplacingKey(false);
                          setApiKeyDraft("");
                          setFormError(null);
                          setProbeResult(null);
                        }}
                        className="nova-btn"
                      >
                        Cancel
                      </button>
                    )}
                  </div>

                  <span className="inline-flex items-center gap-1.5 text-[11.5px] text-[#a19e9c]">
                    <ShieldCheck className="h-3.5 w-3.5 shrink-0 text-[#b0d3bb]" />
                    Sent from your local backend — never stored in browser storage.
                  </span>
                </div>
              </div>
            )}

            {/* Live Verification Diagnostics */}
            {displayedVerification && displayedVerification.status !== "unverified" && (
              <div
                role="status"
                className={`mt-4 rounded-[10px] border px-4 py-3 text-[12px] ${
                  displayedVerification.status === "verified"
                    ? "border-[#3c5945] bg-[#1a271e] text-[#cfe5d6]"
                    : "border-[#6e3f43] bg-[#2a1a1c] text-[#ffd1d1]"
                }`}
              >
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="flex items-center gap-2 font-medium">
                    {displayedVerification.status === "verified" ? (
                      <CheckCircle2 className="h-4 w-4 shrink-0 text-[#b0d3bb]" />
                    ) : (
                      <AlertCircle className="h-4 w-4 shrink-0 text-[#ffb3b3]" />
                    )}
                    <span>{displayedVerification.message}</span>
                  </div>
                  {displayedVerification.latency_ms !== null && (
                    <span className="font-mono text-[11px] tabular-nums opacity-85">
                      {displayedVerification.latency_ms}ms
                    </span>
                  )}
                </div>

                {displayedVerification.status === "verified" &&
                  displayedVerification.model_found !== null && (
                    <div className="mt-2 border-t border-[#2e4736] pt-2 text-[11.5px]">
                      {isImage ? "Image model" : "Text AI model"}{" "}
                      <code className="font-mono text-[#f3f0ec]">{modelDraft}</code>:{" "}
                      {displayedVerification.model_found
                        ? "confirmed in provider catalog"
                        : "not listed (custom or preview alias)"}
                    </div>
                  )}
              </div>
            )}

            {/* Collapsible Advanced: Endpoint, Custom Model & Router Protocol Inspector */}
            <div className="mt-5 border-t border-[#303132] pt-3.5">
              <button
                type="button"
                aria-expanded={advancedOpen}
                onClick={() => setAdvancedOpen((v) => !v)}
                className="flex w-full items-center justify-between gap-2 py-1 text-left text-[12.5px] font-medium text-[#b5b2af] transition hover:text-[#f3f0ec]"
              >
                <span className="inline-flex items-center gap-2">
                  <SlidersHorizontal className="h-3.5 w-3.5 text-[#a19e9c]" />
                  Advanced endpoint, custom model &amp; protocol details
                </span>
                <span className="inline-flex items-center gap-2 font-mono text-[11px] text-[#8d8a88]">
                  <span className="hidden sm:inline">{activeProtocolLabel}</span>
                  {advancedOpen ? (
                    <ChevronUp className="h-4 w-4" />
                  ) : (
                    <ChevronDown className="h-4 w-4" />
                  )}
                </span>
              </button>

              {advancedOpen && (
                <div className="mt-3 space-y-3 rounded-[10px] border border-[#303132] bg-[#171819] p-4">
                  <div className="flex flex-wrap items-center gap-x-4 gap-y-1 border-b border-[#28292a] pb-2.5 font-mono text-[11px] text-[#9b9895]">
                    <span>Protocol: {activeProtocolLabel}</span>
                    <span>Auth: {activeAuthLabel}</span>
                    <span>Route: {schema.apiBasePath}</span>
                  </div>
                  <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                    <label className="block">
                      <span className="text-[11.5px] font-medium text-[#b5b2af]">API Base URL</span>
                      <input
                        type="url"
                        value={baseUrlDraft}
                        onChange={(e) => setBaseUrlDraft(e.target.value)}
                        placeholder={activePreset?.base_url ?? "https://api.openai.com/v1"}
                        className="nova-input mt-1 font-mono text-[12px]"
                      />
                    </label>
                    <label className="block">
                      <span className="text-[11.5px] font-medium text-[#b5b2af]">
                        Custom {isImage ? "image" : "text"} model ID
                      </span>
                      <input
                        type="text"
                        value={modelDraft}
                        onChange={(e) => setModelDraft(e.target.value)}
                        placeholder={
                          activePreset?.default_model ??
                          (isImage ? "gpt-image-2.6-sunburst" : "gpt-6-luna")
                        }
                        className="nova-input mt-1 font-mono text-[12px]"
                      />
                    </label>
                  </div>
                  <div className="flex flex-wrap items-center gap-2 pt-1">
                    {viewingConnectedProvider && (
                      <button
                        type="button"
                        disabled={saving}
                        onClick={() => void handleSaveAdvancedOverrides()}
                        className="nova-btn !min-h-[36px] !px-3.5 !text-[12px]"
                      >
                        Save endpoint &amp; model
                      </button>
                    )}
                    <button
                      type="button"
                      onClick={() => {
                        if (!activePreset) return;
                        setBaseUrlDraft(activePreset.base_url);
                        setModelDraft(activePreset.default_model);
                      }}
                      className="px-2 py-1.5 text-[12px] text-[#a19e9c] transition hover:text-[#f3f0ec]"
                    >
                      Reset to {activePreset?.name ?? "preset"} defaults
                    </button>
                  </div>
                </div>
              )}
            </div>
          </div>

          {/* Channel Telemetry & Optional Rate Card */}
          <div className="rounded-[12px] border border-[#303132] bg-[#1a1b1c] px-4 py-3.5">
            {isImage ? (
              <div className="grid grid-cols-2 gap-3 sm:grid-cols-4">
                <div>
                  <div className="text-[11px] text-[#a19e9c]">Remote renders</div>
                  <div className="mt-0.5 font-mono text-[14px] font-semibold tabular-nums text-[#f3f0ec]">
                    {telemetry?.remote_sunburst_turns ?? 0}
                  </div>
                </div>
                <div>
                  <div className="text-[11px] text-[#a19e9c]">Local ML turns</div>
                  <div className="mt-0.5 font-mono text-[14px] font-semibold tabular-nums text-[#f3f0ec]">
                    {telemetry?.local_ml_turns ?? 0}
                  </div>
                </div>
                <div>
                  <div className="text-[11px] text-[#a19e9c]">Session spend</div>
                  <div className="mt-0.5 font-mono text-[14px] font-semibold tabular-nums text-[#f3f0ec]">
                    ${(telemetry?.cumulative_cost_usd ?? 0).toFixed(4)}
                  </div>
                </div>
                <div>
                  <div className="text-[11px] text-[#a19e9c]">Cache savings</div>
                  <div className="mt-0.5 font-mono text-[14px] font-semibold tabular-nums text-[#b0d3bb]">
                    ${(telemetry?.cumulative_cache_savings_usd ?? 0).toFixed(4)}
                  </div>
                </div>
              </div>
            ) : (
              <div className="grid grid-cols-2 gap-3 sm:grid-cols-3">
                <div>
                  <div className="text-[11px] text-[#a19e9c]">Luna text escalations</div>
                  <div className="mt-0.5 font-mono text-[14px] font-semibold tabular-nums text-[#f3f0ec]">
                    {telemetry?.luna_escalated_turns ?? 0}
                  </div>
                </div>
                <div>
                  <div className="text-[11px] text-[#a19e9c]">Offloaded to local ML</div>
                  <div className="mt-0.5 font-mono text-[14px] font-semibold tabular-nums text-[#f3f0ec]">
                    {telemetry?.ml_offloaded_turns ?? 0}
                  </div>
                </div>
                <div>
                  <div className="text-[11px] text-[#a19e9c]">ML offload rate</div>
                  <div className="mt-0.5 font-mono text-[14px] font-semibold tabular-nums text-[#b0d3bb]">
                    {telemetry && telemetry.total_turns > 0
                      ? `${Math.round(telemetry.ml_offload_pct)}%`
                      : "100%"}
                  </div>
                </div>
              </div>
            )}

            {isImage && channelInfo?.pricing && (
              <>
                <button
                  type="button"
                  aria-expanded={pricingOpen}
                  onClick={() => setPricingOpen((v) => !v)}
                  className="mt-3.5 flex w-full items-center justify-between gap-2 border-t border-[#2b2c2d] pt-3 text-left text-[12px] font-medium text-[#b5b2af] transition hover:text-[#f3f0ec]"
                >
                  <span>
                    Rate card ·{" "}
                    <code className="font-mono text-[#d7d3cf]">{channelInfo.pricing.model}</code>
                  </span>
                  {pricingOpen ? (
                    <ChevronUp className="h-4 w-4" />
                  ) : (
                    <ChevronDown className="h-4 w-4" />
                  )}
                </button>

                {pricingOpen && (
                  <div className="mt-3 overflow-x-auto rounded-[10px] border border-[#303132] bg-[#161718]">
                    <table className="w-full text-left text-[12px] tabular-nums">
                      <thead>
                        <tr className="border-b border-[#303132] text-[10.5px] uppercase tracking-wider text-[#a19e9c]">
                          <th className="px-3.5 py-2">Modality</th>
                          <th className="px-3.5 py-2">Input / 1M</th>
                          <th className="px-3.5 py-2">Output / 1M</th>
                          <th className="px-3.5 py-2">Cached Input / 1M</th>
                        </tr>
                      </thead>
                      <tbody className="divide-y divide-[#303132] font-mono text-[#f3f0ec]">
                        <tr>
                          <td className="px-3.5 py-2 font-sans font-medium">Image</td>
                          <td className="px-3.5 py-2">
                            ${channelInfo.pricing.image_input_per_million_usd.toFixed(2)}
                          </td>
                          <td className="px-3.5 py-2">
                            ${channelInfo.pricing.image_output_per_million_usd.toFixed(2)}
                          </td>
                          <td className="px-3.5 py-2 text-[#b0d3bb]">
                            ${channelInfo.pricing.image_cached_input_per_million_usd.toFixed(2)}
                          </td>
                        </tr>
                        <tr>
                          <td className="px-3.5 py-2 font-sans font-medium">Text</td>
                          <td className="px-3.5 py-2">
                            ${channelInfo.pricing.text_input_per_million_usd.toFixed(2)}
                          </td>
                          <td className="px-3.5 py-2 text-[#a19e9c]">—</td>
                          <td className="px-3.5 py-2 text-[#b0d3bb]">
                            ${channelInfo.pricing.text_cached_input_per_million_usd.toFixed(3)}
                          </td>
                        </tr>
                      </tbody>
                    </table>
                  </div>
                )}
              </>
            )}
          </div>
        </div>
      </div>
    </section>
  );
}
