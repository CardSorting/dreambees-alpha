// [LAYER: UI]
import { useEffect, useMemo, useState } from "react";
import {
  AlertCircle,
  Check,
  CheckCircle2,
  ChevronDown,
  ChevronUp,
  Cpu,
  ExternalLink,
  Eye,
  EyeOff,
  Loader2,
  Lock,
  RefreshCw,
  RotateCcw,
  ShieldCheck,
  SlidersHorizontal,
  Sparkles,
  Trash2,
} from "lucide-react";
import { byokChannelRouter } from "../../byok/router";
import {
  formatByokKeySource,
  validateByokKeyDraft,
  type ByokChannel,
  type ByokChannelInfo,
  type ByokProviderPreset,
  type ByokVerificationState,
} from "../../types/micro";

interface ByokConnectCardProps {
  channel: ByokChannel;
  preset: ByokProviderPreset;
  /** Target model ID to activate when saving or switching models. */
  targetModelId: string;
  targetModelLabel?: string;
  channelInfo: ByokChannelInfo | null;
  onChannelInfoChange: (info: ByokChannelInfo) => void;
  onToast: (message: string) => void;
  compact?: boolean;
}

/**
 * Reusable credential, live verification, encrypted AES-256-GCM vault,
 * router circuit-breaker recovery, and advanced endpoint override card.
 * Shared across dedicated Provider Storefront and Model Experience pages.
 */
export function ByokConnectCard({
  channel,
  preset,
  targetModelId,
  targetModelLabel,
  channelInfo,
  onChannelInfoChange,
  onToast,
  compact = false,
}: ByokConnectCardProps) {
  const isImage = channel === "image";
  const schema = byokChannelRouter.schema(channel);
  const factory = byokChannelRouter.factory;

  const isConnected = Boolean(channelInfo?.api_key_configured);
  const providerConnected = Boolean(isConnected && channelInfo?.provider_id === preset.id);
  const modelAlreadyActive = Boolean(
    providerConnected && channelInfo?.model.toLowerCase() === targetModelId.toLowerCase(),
  );

  const [replacingKey, setReplacingKey] = useState(false);
  const [apiKeyDraft, setApiKeyDraft] = useState("");
  const [showKey, setShowKey] = useState(false);
  const [persistKey, setPersistKey] = useState(true);
  const [baseUrlDraft, setBaseUrlDraft] = useState(preset.base_url);
  const [modelDraft, setModelDraft] = useState(targetModelId);
  const [advancedOpen, setAdvancedOpen] = useState(
    preset.id === "custom" || preset.id === "litellm" || preset.id === "ollama",
  );

  const [saving, setSaving] = useState(false);
  const [testing, setTesting] = useState(false);
  const [resettingCircuit, setResettingCircuit] = useState(false);
  const [formError, setFormError] = useState<string | null>(null);
  const [probeResult, setProbeResult] = useState<ByokVerificationState | null>(null);

  useEffect(() => {
    setReplacingKey(false);
    setApiKeyDraft("");
    setShowKey(false);
    setFormError(null);
    setProbeResult(null);
    setBaseUrlDraft(providerConnected && channelInfo ? channelInfo.base_url : preset.base_url);
    setModelDraft(targetModelId);
    setPersistKey(
      channelInfo?.persistence_available
        ? channelInfo.api_key_configured
          ? channelInfo.persisted
          : true
        : false,
    );
    setAdvancedOpen(preset.id === "custom" || preset.id === "litellm" || preset.id === "ollama");
  }, [
    channel,
    preset.id,
    preset.base_url,
    targetModelId,
    providerConnected,
    channelInfo?.base_url,
    channelInfo?.persistence_available,
    channelInfo?.api_key_configured,
    channelInfo?.persisted,
  ]);

  const keyHintCheck = useMemo(
    () => validateByokKeyDraft(apiKeyDraft, preset.key_prefix_hint ?? null),
    [apiKeyDraft, preset.key_prefix_hint],
  );

  const displayedVerification = providerConnected
    ? probeResult ?? channelInfo?.verification ?? null
    : probeResult;

  const activeHealth = providerConnected ? channelInfo?.health ?? null : null;
  const circuitMeta = activeHealth ? factory.formatCircuitState(activeHealth.circuit_state) : null;

  const activeProtocolLabel = factory.formatWireProtocol(preset.wire_protocol);
  const activeAuthLabel = factory.formatAuthScheme(preset.auth_scheme);
  const showKeyForm = !providerConnected || replacingKey;

  const handleActivateModelOnConnectedProvider = async () => {
    setFormError(null);
    setSaving(true);
    try {
      const updated = await byokChannelRouter.updateConfig(channel, {
        provider_id: preset.id,
        model: modelDraft.trim() || targetModelId,
        base_url: baseUrlDraft.trim() || undefined,
      });
      onChannelInfoChange(updated);
      onToast(`Switched active ${isImage ? "image" : "text AI"} model to ${targetModelLabel ?? targetModelId}`);
    } catch (err) {
      setFormError(err instanceof Error ? err.message : "Failed to switch model");
    } finally {
      setSaving(false);
    }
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
              provider_id: preset.id,
              api_key: apiKeyDraft.trim() || undefined,
              base_url: baseUrlDraft.trim() || undefined,
              model: modelDraft.trim() || targetModelId,
            }
          : {},
      );
      setProbeResult(result);
      if (!useDraftOverrides) {
        const refreshed = await byokChannelRouter.getChannelInfo(channel);
        onChannelInfoChange(refreshed);
      }
      if (result.status === "verified") {
        onToast(`${preset.name} verified`);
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
    if (!providerConnected && !trimmedKey && preset.requires_api_key) {
      setFormError(`Paste your ${preset.name} API key to connect.`);
      return;
    }
    if (trimmedKey && keyHintCheck?.level === "error") {
      setFormError(keyHintCheck.message);
      return;
    }

    setSaving(true);
    try {
      const updated = await byokChannelRouter.updateConfig(channel, {
        provider_id: preset.id,
        api_key: trimmedKey || undefined,
        persist_key: channelInfo?.persistence_available ? persistKey : false,
        base_url: baseUrlDraft.trim() || preset.base_url,
        model: modelDraft.trim() || targetModelId,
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
            onToast(`${targetModelLabel ?? preset.name} connected and verified`);
          } else {
            onToast("Saved key, but verification reported an issue");
          }
        } finally {
          setTesting(false);
        }
      } else {
        setReplacingKey(false);
        onToast(`Saved ${preset.name} configuration`);
      }
    } catch (err) {
      setFormError(err instanceof Error ? err.message : "Failed to save credentials");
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
      onToast(
        isImage
          ? "Image API key cleared — local Traditional ML remains active at $0.00"
          : "Text AI API key cleared — local ML planning remains active",
      );
    } catch (err) {
      setFormError(err instanceof Error ? err.message : "Failed to disconnect");
    } finally {
      setSaving(false);
    }
  };

  const handleTogglePersistence = async (nextPersist: boolean) => {
    setPersistKey(nextPersist);
    if (!providerConnected || replacingKey || !channelInfo?.persistence_available) return;
    setSaving(true);
    try {
      const updated = await byokChannelRouter.updateConfig(channel, { persist_key: nextPersist });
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

  const handleResetCircuit = async () => {
    setFormError(null);
    setResettingCircuit(true);
    try {
      await byokChannelRouter.resetRouterCircuit(preset.id);
      const refreshed = await byokChannelRouter.getChannelInfo(channel);
      onChannelInfoChange(refreshed);
      onToast("Router circuit breaker reset");
    } catch (err) {
      setFormError(err instanceof Error ? err.message : "Failed to reset circuit");
    } finally {
      setResettingCircuit(false);
    }
  };

  return (
    <div
      id="byok-connect-card"
      className="rounded-[14px] border border-[#3c3c3d] bg-[#202122] p-4 sm:p-5"
    >
      {/* Card Header */}
      <div className="flex flex-wrap items-start justify-between gap-2 border-b border-[#303132] pb-3.5">
        <div>
          <h3 className="text-[14.5px] font-semibold text-[#f3f0ec]">
            {providerConnected
              ? modelAlreadyActive
                ? "Active in your studio"
                : `${preset.name} connected`
              : `Connect ${preset.name}`}
          </h3>
          <p className="mt-0.5 text-[12px] text-[#a8a4a0]">
            {providerConnected
              ? modelAlreadyActive
                ? `Powering ${isImage ? "image renders" : "Luna art direction"} right now.`
                : `Your ${preset.name} key is ready — activate this model in one click.`
              : `Bring your own ${preset.name} key to unlock ${targetModelLabel ?? targetModelId}.`}
          </p>
        </div>
        {preset.docs_url && (
          <a
            href={preset.docs_url}
            target="_blank"
            rel="noopener noreferrer"
            className="inline-flex items-center gap-1 text-[11.5px] font-medium text-[#edab93] underline-offset-4 hover:underline"
          >
            {factory.docsLinkLabel(preset)}
            <ExternalLink className="h-3 w-3" />
          </a>
        )}
      </div>

      {/* Connected Status Block */}
      {providerConnected && !replacingKey && (
        <div className="mt-3.5 space-y-3">
          {!modelAlreadyActive && (
            <button
              type="button"
              disabled={saving}
              onClick={() => void handleActivateModelOnConnectedProvider()}
              className="nova-btn nova-btn-primary w-full justify-center"
            >
              {saving ? (
                <Loader2 className="h-4 w-4 animate-spin" />
              ) : (
                <Check className="h-4 w-4" />
              )}
              Use {targetModelLabel ?? targetModelId}
            </button>
          )}

          <div className="rounded-[10px] border border-[#34493b] bg-[#17211a] p-3.5 text-[12px]">
            <div className="flex flex-wrap items-center gap-1.5">
              {channelInfo?.key_hint && (
                <code className="rounded-[5px] border border-[#2c4033] bg-[#121a15] px-2 py-0.5 font-mono text-[11px] text-[#edab93]">
                  {channelInfo.key_hint}
                </code>
              )}
              <span className="inline-flex items-center gap-1 rounded-[5px] border border-[#2c4033] bg-[#121a15] px-2 py-0.5 text-[11px] text-[#b5b2af]">
                <Lock className="h-3 w-3 text-[#b0d3bb]" />
                {formatByokKeySource(channelInfo?.key_source ?? "memory")}
              </span>
              {activeHealth && circuitMeta && (
                <span
                  className={`inline-flex items-center gap-1 rounded-[5px] border px-2 py-0.5 text-[10.5px] font-medium ${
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

            <div className="mt-2.5 flex flex-wrap items-center gap-1.5">
              {activeHealth && activeHealth.circuit_state !== "closed" && (
                <button
                  type="button"
                  disabled={resettingCircuit || saving}
                  onClick={() => void handleResetCircuit()}
                  className="nova-btn !min-h-[32px] !border-[#6a5233] !px-2.5 !text-[11.5px] !text-[#f2cc92] hover:!bg-[#2b2217]"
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
                className="nova-btn !min-h-[32px] !px-2.5 !text-[11.5px]"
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
                className="nova-btn !min-h-[32px] !px-2.5 !text-[11.5px]"
              >
                Replace key
              </button>
              <button
                type="button"
                disabled={saving}
                onClick={() => void handleDisconnect()}
                className="nova-btn !min-h-[32px] !border-[#56383b] !px-2.5 !text-[11.5px] !text-[#ffb3b3] hover:!bg-[#2f1e20]"
              >
                <Trash2 className="h-3.5 w-3.5" />
                Disconnect
              </button>
            </div>

            {channelInfo?.persistence_available && channelInfo.key_source !== "environment" && (
              <div className="mt-3 flex flex-wrap items-center justify-between gap-2 border-t border-[#293d30] pt-2.5 text-[11px]">
                <span className="text-[#b5b2af]">Remember key (AES-256-GCM)</span>
                <button
                  type="button"
                  role="switch"
                  aria-checked={channelInfo.persisted}
                  disabled={saving}
                  onClick={() => void handleTogglePersistence(!channelInfo.persisted)}
                  className={`inline-flex items-center gap-1 rounded-full border px-2 py-0.5 text-[10.5px] font-medium transition ${
                    channelInfo.persisted
                      ? "border-[#3c5945] bg-[#1b2b20] text-[#b0d3bb]"
                      : "border-[#3c3c3d] bg-[#171819] text-[#b5b2af]"
                  }`}
                >
                  <Lock className="h-2.5 w-2.5" />
                  {channelInfo.persisted ? "Encrypted disk" : "Memory only"}
                </button>
              </div>
            )}
          </div>
        </div>
      )}

      {/* Key Input Form */}
      {showKeyForm && (
        <div className="mt-4 space-y-3.5">
          <div>
            <label
              htmlFor={`connect-key-${channel}-${preset.id}`}
              className="flex items-center justify-between gap-2 text-[12px] font-semibold text-[#f3f0ec]"
            >
              <span>API key</span>
              {preset.key_prefix_hint && (
                <span className="font-mono text-[10.5px] font-normal text-[#8d8a88]">
                  Starts with {preset.key_prefix_hint}
                </span>
              )}
            </label>
            <div className="relative mt-1.5">
              <input
                id={`connect-key-${channel}-${preset.id}`}
                type={showKey ? "text" : "password"}
                autoComplete="off"
                spellCheck={false}
                value={apiKeyDraft}
                onChange={(e) => {
                  setApiKeyDraft(e.target.value);
                  setFormError(null);
                }}
                placeholder={
                  providerConnected
                    ? `${channelInfo?.key_hint ?? "••••••••"} (enter new key)`
                    : preset.key_placeholder
                }
                className="nova-input pr-10 font-mono text-[12px]"
              />
              <button
                type="button"
                onClick={() => setShowKey((v) => !v)}
                aria-label={showKey ? "Hide API key" : "Show API key"}
                className="absolute right-2 top-1/2 flex h-7 w-7 -translate-y-1/2 items-center justify-center rounded-md text-[#a19e9c] transition hover:bg-[#292a2b] hover:text-[#f3f0ec]"
              >
                {showKey ? <EyeOff className="h-3.5 w-3.5" /> : <Eye className="h-3.5 w-3.5" />}
              </button>
            </div>
            {keyHintCheck ? (
              <p
                className={`mt-1.5 text-[11px] ${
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
              <p className="mt-1.5 text-[11px] text-[#9b9895]">
                {preset.requires_api_key
                  ? `Scoped only to ${isImage ? "image generation" : "text AI & Luna"} calls.`
                  : "Optional for local servers (e.g. type `ollama` to enable routing)."}
              </p>
            )}
          </div>

          <div>
            <span className="block text-[12px] font-semibold text-[#f3f0ec]">Storage</span>
            <div
              className="mt-1.5 grid grid-cols-2 gap-1 rounded-[9px] border border-[#303132] bg-[#171819] p-1"
              role="radiogroup"
              aria-label="Key storage policy"
            >
              <button
                type="button"
                role="radio"
                aria-checked={persistKey && Boolean(channelInfo?.persistence_available)}
                disabled={!channelInfo?.persistence_available}
                onClick={() => setPersistKey(true)}
                className={`flex items-center justify-center gap-1.5 rounded-[6px] px-2 py-1.5 text-[11.5px] font-medium transition disabled:cursor-not-allowed disabled:opacity-55 ${
                  persistKey && channelInfo?.persistence_available
                    ? "bg-[#292a2b] text-[#f3f0ec]"
                    : "text-[#a19e9c] hover:text-[#f3f0ec]"
                }`}
              >
                <Lock className="h-3 w-3 text-[#edab93]" />
                Encrypted disk
              </button>
              <button
                type="button"
                role="radio"
                aria-checked={!persistKey || !channelInfo?.persistence_available}
                onClick={() => setPersistKey(false)}
                className={`flex items-center justify-center gap-1.5 rounded-[6px] px-2 py-1.5 text-[11.5px] font-medium transition ${
                  !persistKey || !channelInfo?.persistence_available
                    ? "bg-[#292a2b] text-[#f3f0ec]"
                    : "text-[#a19e9c] hover:text-[#f3f0ec]"
                }`}
              >
                <Cpu className="h-3 w-3 text-[#b5b2af]" />
                Memory only
              </button>
            </div>
          </div>

          {formError && (
            <div
              role="alert"
              className="flex items-start gap-2 rounded-[8px] border border-[#6e3f43] bg-[#2a1a1c] px-3 py-2 text-[11.5px] text-[#ffd1d1]"
            >
              <AlertCircle className="mt-0.5 h-3.5 w-3.5 shrink-0 text-[#ffb3b3]" />
              <span>{formError}</span>
            </div>
          )}

          <div className={`flex flex-wrap items-center gap-2 ${compact ? "pt-0.5" : "pt-1"}`}>
            <button
              type="button"
              disabled={saving || testing}
              onClick={() => void handleSaveCredentials()}
              className="nova-btn nova-btn-primary flex-1 justify-center"
            >
              {saving ? (
                <Loader2 className="h-4 w-4 animate-spin" />
              ) : (
                <Check className="h-4 w-4" />
              )}
              {isConnected && !providerConnected ? `Switch & verify` : "Save & verify"}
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
              Test
            </button>
            {providerConnected && replacingKey && (
              <button
                type="button"
                disabled={saving || testing}
                onClick={() => {
                  setReplacingKey(false);
                  setApiKeyDraft("");
                  setFormError(null);
                }}
                className="nova-btn"
              >
                Cancel
              </button>
            )}
          </div>

          <p className="flex items-center gap-1.5 text-[11px] text-[#9b9895]">
            <ShieldCheck className="h-3.5 w-3.5 shrink-0 text-[#b0d3bb]" />
            Local Rust backend only — never stored in browser storage.
          </p>
        </div>
      )}

      {/* Verification Diagnostics */}
      {displayedVerification && displayedVerification.status !== "unverified" && (
        <div
          role="status"
          className={`mt-3.5 rounded-[9px] border px-3 py-2.5 text-[11.5px] ${
            displayedVerification.status === "verified"
              ? "border-[#3c5945] bg-[#1a271e] text-[#cfe5d6]"
              : "border-[#6e3f43] bg-[#2a1a1c] text-[#ffd1d1]"
          }`}
        >
          <div className="flex items-start justify-between gap-2">
            <div className="flex items-start gap-1.5 font-medium">
              {displayedVerification.status === "verified" ? (
                <CheckCircle2 className="mt-0.5 h-3.5 w-3.5 shrink-0 text-[#b0d3bb]" />
              ) : (
                <AlertCircle className="mt-0.5 h-3.5 w-3.5 shrink-0 text-[#ffb3b3]" />
              )}
              <span>{displayedVerification.message}</span>
            </div>
            {displayedVerification.latency_ms !== null && (
              <span className="shrink-0 font-mono text-[10.5px] opacity-80">
                {displayedVerification.latency_ms}ms
              </span>
            )}
          </div>
        </div>
      )}

      {/* Collapsible Advanced Endpoint & Protocol Details */}
      <div className="mt-4 border-t border-[#303132] pt-3">
        <button
          type="button"
          aria-expanded={advancedOpen}
          onClick={() => setAdvancedOpen((v) => !v)}
          className="flex w-full items-center justify-between gap-2 text-left text-[12px] font-medium text-[#a8a4a0] transition hover:text-[#f3f0ec]"
        >
          <span className="inline-flex items-center gap-1.5">
            <SlidersHorizontal className="h-3.5 w-3.5" />
            Endpoint &amp; protocol
          </span>
          {advancedOpen ? <ChevronUp className="h-3.5 w-3.5" /> : <ChevronDown className="h-3.5 w-3.5" />}
        </button>

        {advancedOpen && (
          <div className="mt-2.5 space-y-2.5 rounded-[9px] border border-[#2e2f30] bg-[#171819] p-3">
            <div className="space-y-0.5 font-mono text-[10.5px] text-[#8d8a88]">
              <div>Protocol: {activeProtocolLabel}</div>
              <div>Auth: {activeAuthLabel}</div>
              <div>Schema: {schema.apiBasePath}</div>
            </div>
            <label className="block">
              <span className="text-[11px] text-[#b5b2af]">Base URL</span>
              <input
                type="url"
                value={baseUrlDraft}
                onChange={(e) => setBaseUrlDraft(e.target.value)}
                className="nova-input mt-1 !py-1.5 font-mono text-[11.5px]"
              />
            </label>
            <label className="block">
              <span className="text-[11px] text-[#b5b2af]">Model ID</span>
              <input
                type="text"
                value={modelDraft}
                onChange={(e) => setModelDraft(e.target.value)}
                className="nova-input mt-1 !py-1.5 font-mono text-[11.5px]"
              />
            </label>
            <div className="flex flex-wrap items-center gap-2 pt-0.5">
              {providerConnected && (
                <button
                  type="button"
                  disabled={saving}
                  onClick={() => void handleActivateModelOnConnectedProvider()}
                  className="nova-btn !min-h-[32px] !px-2.5 !text-[11.5px]"
                >
                  Save override
                </button>
              )}
              <button
                type="button"
                onClick={() => {
                  setBaseUrlDraft(preset.base_url);
                  setModelDraft(targetModelId);
                }}
                className="text-[11px] text-[#a19e9c] hover:text-[#f3f0ec]"
              >
                Reset defaults
              </button>
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
