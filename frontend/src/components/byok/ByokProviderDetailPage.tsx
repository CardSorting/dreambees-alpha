// [LAYER: UI]
import { useMemo } from "react";
import { Link } from "react-router-dom";
import {
  ArrowLeft,
  BookOpen,
  CheckCircle2,
  ChevronRight,
  ExternalLink,
  Star,
} from "lucide-react";
import { byokChannelRouter } from "../../byok/router";
import {
  buildByokStorePath,
  type ByokChannel,
  type ByokChannelInfo,
  type ByokModelExperienceSummary,
  type ByokProviderPreset,
} from "../../types/micro";
import { ByokConnectCard } from "./ByokConnectCard";

interface ByokProviderDetailPageProps {
  channel: ByokChannel;
  providerId: string;
  presets: ByokProviderPreset[];
  channelInfo: ByokChannelInfo | null;
  experiences: ByokModelExperienceSummary[];
  onChannelInfoChange: (info: ByokChannelInfo) => void;
  onToast: (message: string) => void;
}

export function ByokProviderDetailPage({
  channel,
  providerId,
  presets,
  channelInfo,
  experiences,
  onChannelInfoChange,
  onToast,
}: ByokProviderDetailPageProps) {
  const isImage = channel === "image";
  const factory = byokChannelRouter.factory;

  const preset = useMemo(
    () => presets.find((p) => p.id === providerId.toLowerCase()) ?? null,
    [presets, providerId],
  );

  if (!preset) {
    return (
      <div className="rounded-[14px] border border-[#3c3c3d] bg-[#1e1f20] p-8 text-center">
        <h2 className="text-[17px] font-semibold text-[#f3f0ec]">Provider not found</h2>
        <p className="mt-1.5 text-[13px] text-[#b5b2af]">
          We couldn&apos;t find provider <code className="font-mono text-[#edab93]">{providerId}</code> in
          the {isImage ? "Image Models" : "AI Text Models"} store.
        </p>
        <Link
          to={buildByokStorePath(channel)}
          className="nova-btn nova-btn-primary mt-5 inline-flex"
        >
          <ArrowLeft className="h-4 w-4" />
          Back to {isImage ? "Image Models Store" : "AI Text Models Store"}
        </Link>
      </div>
    );
  }

  const guide = factory.getGuide(preset.id, channel);
  const tierMeta = factory.tierMeta(guide.tier);
  const models = factory
    .listCatalogModels(channel, [preset])
    .filter((entry) => entry.preset.id === preset.id);

  const isConnected = Boolean(channelInfo?.api_key_configured && channelInfo.provider_id === preset.id);
  const defaultTargetModel =
    isConnected && channelInfo?.model ? channelInfo.model : preset.default_model;
  const defaultTargetLabel =
    models.find((m) => m.model.id.toLowerCase() === defaultTargetModel.toLowerCase())?.model.label ??
    defaultTargetModel;

  const expByModel = new Map<string, ByokModelExperienceSummary>();
  for (const item of experiences) {
    if (item.provider_id === preset.id) {
      expByModel.set(item.model_id.toLowerCase(), item);
    }
  }

  return (
    <div className="space-y-6 pb-10">
      {/* Breadcrumb */}
      <nav aria-label="Breadcrumb" className="flex flex-wrap items-center gap-1.5 text-[12px] text-[#9b9895]">
        <Link
          to={buildByokStorePath(channel)}
          className="inline-flex items-center gap-1 text-[#b5b2af] transition hover:text-[#f3f0ec]"
        >
          <ArrowLeft className="h-3.5 w-3.5" />
          {isImage ? "Image Models Store" : "AI Text Models Store"}
        </Link>
        <ChevronRight className="h-3.5 w-3.5 text-[#666360]" />
        <span className="font-medium text-[#f3f0ec]">{preset.name}</span>
      </nav>

      {/* Provider Storefront Header */}
      <header className="flex flex-wrap items-start justify-between gap-4 rounded-[16px] border border-[#3c3c3d] bg-[#1f2021] p-5">
        <div className="flex items-start gap-4">
          <span
            aria-hidden="true"
            style={{
              backgroundColor: guide.accent.bg,
              borderColor: guide.accent.border,
              color: guide.accent.text,
            }}
            className="flex h-14 w-14 shrink-0 items-center justify-center rounded-[14px] border font-mono text-[17px] font-semibold"
          >
            {guide.monogram}
          </span>
          <div className="min-w-0">
            <div className="flex flex-wrap items-center gap-2">
              <h2 className="text-[21px] font-semibold tracking-[-0.025em] text-[#f3f0ec]">
                {preset.name}
              </h2>
              {isConnected && (
                <span className="inline-flex items-center gap-1 rounded-full border border-[#3c5945] bg-[#1a291f] px-2.5 py-0.5 text-[11px] font-medium text-[#b0d3bb]">
                  <CheckCircle2 className="h-3 w-3" />
                  Connected
                </span>
              )}
            </div>
            <p className="mt-1 max-w-[58ch] text-[13.5px] leading-[1.5] text-[#c7c3be]">
              {guide.bestFor}
            </p>
            <div className="mt-2.5 flex flex-wrap items-center gap-1.5 text-[11px]">
              <span className="rounded-[6px] border border-[#303132] bg-[#161718] px-2 py-0.5 text-[#b5b2af]">
                {tierMeta.title}
              </span>
              <span className="rounded-[6px] border border-[#303132] bg-[#161718] px-2 py-0.5 text-[#b5b2af]">
                {guide.billingHint}
              </span>
              <span className="rounded-[6px] border border-[#303132] bg-[#161718] px-2 py-0.5 font-mono text-[10.5px] text-[#a19e9c]">
                {factory.formatWireProtocol(preset.wire_protocol)} ·{" "}
                {factory.formatAuthScheme(preset.auth_scheme)}
              </span>
            </div>
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          {preset.docs_url && (
            <a
              href={preset.docs_url}
              target="_blank"
              rel="noopener noreferrer"
              className="nova-btn !min-h-[36px] !border-[#5d4338] !bg-[#28201d] !px-3 !text-[12px] !text-[#f5c0ac] hover:!bg-[#332723]"
            >
              {factory.docsLinkLabel(preset)}
              <ExternalLink className="h-3.5 w-3.5" />
            </a>
          )}
          {preset.models_url && (
            <a
              href={preset.models_url}
              target="_blank"
              rel="noopener noreferrer"
              className="nova-btn !min-h-[36px] !px-3 !text-[12px]"
            >
              Official catalog
              <ExternalLink className="h-3.5 w-3.5" />
            </a>
          )}
        </div>
      </header>

      {/* Main Two-Column Storefront Body */}
      <div className="grid grid-cols-1 gap-6 lg:grid-cols-[minmax(0,1.45fr)_350px] lg:items-start">
        <div className="space-y-6">
          {/* Curated Models from this Provider */}
          <section aria-labelledby="provider-models-heading" className="space-y-3">
            <div className="flex items-baseline justify-between gap-2">
              <div>
                <h3
                  id="provider-models-heading"
                  className="text-[15.5px] font-semibold text-[#f3f0ec]"
                >
                  Models from {preset.name}
                </h3>
                <p className="text-[12.5px] text-[#9b9895]">
                  Open any model for its full prompting playbook, capabilities, and studio experience reviews.
                </p>
              </div>
              <span className="font-mono text-[11px] text-[#8d8a88]">
                {models.length} {models.length === 1 ? "model" : "models"}
              </span>
            </div>

            <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
              {models.map((entry) => {
                const exp = expByModel.get(entry.model.id.toLowerCase());
                const activeNow =
                  isConnected &&
                  channelInfo?.model.toLowerCase() === entry.model.id.toLowerCase();

                return (
                  <Link
                    key={entry.path}
                    to={entry.path}
                    className={`group flex flex-col justify-between rounded-[14px] border p-4 transition ${
                      activeNow
                        ? "border-[#3c5945] bg-[#19231c] hover:border-[#5b8569]"
                        : "border-[#303132] bg-[#1d1e1f] hover:border-[#575450] hover:bg-[#232426]"
                    }`}
                  >
                    <div>
                      <div className="flex items-start justify-between gap-2">
                        <h4 className="text-[14.5px] font-semibold text-[#f3f0ec] group-hover:text-[#edab93]">
                          {entry.model.label}
                        </h4>
                        {activeNow ? (
                          <span className="inline-flex shrink-0 items-center gap-1 rounded-full border border-[#3c5945] bg-[#152018] px-2 py-0.5 text-[10px] font-medium text-[#b0d3bb]">
                            Active
                          </span>
                        ) : (
                          <span className="shrink-0 rounded-[6px] bg-[#28292b] px-2 py-0.5 text-[10px] font-medium text-[#c7c3be]">
                            {entry.model.role}
                          </span>
                        )}
                      </div>

                      <code className="mt-1 block truncate font-mono text-[11px] text-[#8d8a88]">
                        {entry.model.id}
                      </code>

                      <p className="mt-2.5 text-[12.5px] leading-[1.5] text-[#b5b2af]">
                        {entry.model.summary}
                      </p>
                    </div>

                    <div className="mt-4 flex items-center justify-between border-t border-[#2b2c2d] pt-3 text-[11px]">
                      <div className="flex items-center gap-2 text-[#9b9895]">
                        <span>{entry.dossier.speed}</span>
                        <span>·</span>
                        <span className="font-mono text-[#c7c3be]">{entry.dossier.costTier}</span>
                        {exp ? (
                          <>
                            <span>·</span>
                            <span className="inline-flex items-center gap-0.5 font-medium text-[#f2cc92]">
                              <Star className="h-3 w-3 fill-[#f2cc92] text-[#f2cc92]" />
                              {exp.average_rating.toFixed(1)} ({exp.review_count})
                            </span>
                          </>
                        ) : null}
                      </div>

                      <span className="inline-flex items-center gap-0.5 font-medium text-[#d7d3cf] group-hover:text-[#edab93]">
                        Open page
                        <ChevronRight className="h-3.5 w-3.5" />
                      </span>
                    </div>
                  </Link>
                );
              })}
            </div>
          </section>

          {/* How this Provider Works + 3-Step Onboarding Guide */}
          <section
            aria-labelledby="provider-guide-heading"
            className="rounded-[14px] border border-[#303132] bg-[#1b1c1d] p-5"
          >
            <h3
              id="provider-guide-heading"
              className="flex items-center gap-2 text-[14.5px] font-semibold text-[#f3f0ec]"
            >
              <BookOpen className="h-4 w-4 text-[#edab93]" />
              How {preset.name} works in Dreambees
            </h3>
            <p className="mt-2 text-[13px] leading-[1.6] text-[#b5b2af]">{guide.howItWorks}</p>

            <ol className="mt-4 space-y-2.5 text-[12.5px]">
              {guide.setupSteps.map((step, idx) => (
                <li key={idx} className="flex items-start gap-3">
                  <span className="mt-0.5 flex h-5 w-5 shrink-0 items-center justify-center rounded-full bg-[#2a211d] font-mono text-[10.5px] font-semibold text-[#edab93]">
                    {idx + 1}
                  </span>
                  <span className="leading-[1.5] text-[#d7d3cf]">{step}</span>
                </li>
              ))}
            </ol>
          </section>
        </div>

        {/* Right Rail: Credentials & Router Health */}
        <div>
          <ByokConnectCard
            channel={channel}
            preset={preset}
            targetModelId={defaultTargetModel}
            targetModelLabel={defaultTargetLabel}
            channelInfo={channelInfo}
            onChannelInfoChange={onChannelInfoChange}
            onToast={onToast}
            compact
          />
        </div>
      </div>
    </div>
  );
}
