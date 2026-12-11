// [LAYER: UI]
import { useMemo, useState } from "react";
import { Link } from "react-router-dom";
import {
  ArrowRight,
  CheckCircle2,
  ChevronRight,
  Compass,
  Image as ImageIcon,
  Layers,
  MessageSquareText,
  Search,
  Sparkles,
  Star,
} from "lucide-react";
import type { ByokCollectionId } from "../../byok/modelExperiences";
import { byokChannelRouter } from "../../byok/router";
import {
  buildByokStorePath,
  formatByokStatusSummary,
  type ByokChannel,
  type ByokChannelInfo,
  type ByokModelExperienceSummary,
  type ByokProviderPreset,
} from "../../types/micro";

interface ByokStoreCatalogViewProps {
  channel: ByokChannel;
  channelInfo: ByokChannelInfo | null;
  presets: ByokProviderPreset[];
  experiences: ByokModelExperienceSummary[];
}

function experienceKey(providerId: string, modelId: string): string {
  return `${providerId.toLowerCase()}::${modelId.toLowerCase()}`;
}

export function ByokStoreCatalogView({
  channel,
  channelInfo,
  presets,
  experiences,
}: ByokStoreCatalogViewProps) {
  const isImage = channel === "image";
  const factory = byokChannelRouter.factory;
  const schema = byokChannelRouter.schema(channel);

  const [browseMode, setBrowseMode] = useState<"models" | "providers">("models");
  const [collection, setCollection] = useState<ByokCollectionId>("all");
  const [query, setQuery] = useState("");

  const collections = useMemo(() => factory.curatedCollections(channel), [factory, channel]);

  const experienceMap = useMemo(() => {
    const map = new Map<string, ByokModelExperienceSummary>();
    for (const item of experiences) {
      map.set(experienceKey(item.provider_id, item.model_id), item);
    }
    return map;
  }, [experiences]);

  const allModels = useMemo(
    () => factory.listCatalogModels(channel, presets),
    [factory, channel, presets],
  );

  const filteredModels = useMemo(
    () => factory.listCatalogModels(channel, presets, query, collection),
    [factory, channel, presets, query, collection],
  );

  const providerGroups = useMemo(
    () => factory.groupPresetsByTier(presets, channel, query, "all"),
    [factory, presets, channel, query],
  );

  const spotlightModels = useMemo(
    () => factory.featuredModels(channel, presets).slice(0, 3),
    [factory, channel, presets],
  );
  const primarySpotlight = spotlightModels[0] ?? allModels[0] ?? null;

  const isConnected = Boolean(channelInfo?.api_key_configured);
  const statusSummary = formatByokStatusSummary(isConnected, channelInfo?.verification?.status);
  const activeModelPath =
    channelInfo?.provider_id && channelInfo?.model
      ? buildByokStorePath(channel, channelInfo.provider_id, channelInfo.model)
      : null;
  const activeProviderPreset = channelInfo
    ? presets.find((p) => p.id === channelInfo.provider_id) ?? null
    : null;
  const activeGuide = channelInfo
    ? factory.getGuide(channelInfo.provider_id || "openai", channel)
    : null;

  const statusPillClass =
    statusSummary.tone === "success"
      ? "border-[#3c5945] bg-[#1b2b20] text-[#b0d3bb]"
      : statusSummary.tone === "danger"
        ? "border-[#6e3f43] bg-[#2c1b1d] text-[#ffb3b3]"
        : statusSummary.tone === "accent"
          ? "border-[#5d4338] bg-[#2a201b] text-[#edab93]"
          : "border-[#3c3c3d] bg-[#202122] text-[#b5b2af]";

  const totalExperienceNotes = useMemo(
    () => experiences.reduce((acc, item) => acc + item.review_count, 0),
    [experiences],
  );

  const showSpotlight = browseMode === "models" && collection === "all" && !query.trim() && primarySpotlight;

  return (
    <div className="space-y-6 pb-8">
      {/* Active Studio Connection Strip */}
      <div className="flex flex-wrap items-center justify-between gap-3 rounded-[12px] border border-[#303132] bg-[#1b1c1d] px-4 py-3">
        <div className="flex min-w-0 items-center gap-3">
          {activeGuide ? (
            <span
              aria-hidden="true"
              style={{
                backgroundColor: activeGuide.accent.bg,
                borderColor: activeGuide.accent.border,
                color: activeGuide.accent.text,
              }}
              className="flex h-9 w-9 shrink-0 items-center justify-center rounded-[9px] border font-mono text-[11.5px] font-semibold"
            >
              {activeGuide.monogram}
            </span>
          ) : null}
          <div className="min-w-0">
            <div className="flex flex-wrap items-center gap-2">
              <span className="text-[13px] font-semibold text-[#f3f0ec]">
                {isConnected
                  ? `${activeProviderPreset?.name ?? channelInfo?.provider_id} · ${channelInfo?.model}`
                  : isImage
                    ? "Local Traditional ML active ($0.00)"
                    : "Local ML planning active ($0.00)"}
              </span>
              <span
                className={`inline-flex items-center gap-1 rounded-full border px-2 py-0.5 text-[10.5px] font-medium ${statusPillClass}`}
              >
                {statusSummary.label}
              </span>
            </div>
            <p className="mt-0.5 text-[11.5px] text-[#9b9895]">
              {isConnected
                ? `Active on ${schema.apiBasePath} · ${channelInfo?.key_hint ?? "Key configured"}`
                : `Browse ${allModels.length} curated models across ${presets.length} providers — open any model page to learn & connect.`}
            </p>
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          {isConnected && activeModelPath ? (
            <Link to={activeModelPath} className="nova-btn !min-h-[34px] !px-3 !text-[12px]">
              Manage active model
              <ArrowRight className="h-3.5 w-3.5" />
            </Link>
          ) : (
            <code className="rounded-[6px] border border-[#303132] bg-[#141516] px-2 py-1 font-mono text-[11px] text-[#a19e9c]">
              {schema.apiBasePath}
            </code>
          )}
        </div>
      </div>

      {/* Editorial Spotlight Shelf (App Store Feature Banner + 2 Quick Picks) */}
      {showSpotlight && (
        <section aria-label="Featured models" className="grid grid-cols-1 gap-3 lg:grid-cols-[minmax(0,1.45fr)_minmax(0,1fr)]">
          {/* Primary Featured Pick */}
          <Link
            to={primarySpotlight.path}
            className="group relative flex flex-col justify-between rounded-[16px] border border-[#5d4338]/80 bg-gradient-to-br from-[#28201d] via-[#201d1c] to-[#191a1b] p-5 transition hover:border-[#edab93]"
          >
            <div>
              <div className="flex flex-wrap items-center justify-between gap-2">
                <span className="inline-flex items-center gap-1.5 rounded-full border border-[#5d4338] bg-[#332621] px-2.5 py-0.5 text-[10.5px] font-semibold uppercase tracking-[0.06em] text-[#f5c0ac]">
                  <Sparkles className="h-3 w-3" />
                  Editor&apos;s Pick · {isImage ? "Image Studio" : "Creative Director"}
                </span>
                <span className="font-mono text-[11px] text-[#a8a4a0]">
                  {primarySpotlight.dossier.speed} · {primarySpotlight.dossier.costTier}
                </span>
              </div>

              <div className="mt-4 flex items-start gap-3.5">
                <span
                  aria-hidden="true"
                  style={{
                    backgroundColor: primarySpotlight.guide.accent.bg,
                    borderColor: primarySpotlight.guide.accent.border,
                    color: primarySpotlight.guide.accent.text,
                  }}
                  className="flex h-12 w-12 shrink-0 items-center justify-center rounded-[12px] border font-mono text-[15px] font-semibold"
                >
                  {primarySpotlight.guide.monogram}
                </span>
                <div className="min-w-0">
                  <h2 className="text-[20px] font-semibold tracking-[-0.025em] text-[#f3f0ec] group-hover:text-[#f8ccb9]">
                    {primarySpotlight.model.label}
                  </h2>
                  <p className="text-[12.5px] text-[#b5b2af]">
                    {primarySpotlight.preset.name} ·{" "}
                    <code className="font-mono text-[11.5px] text-[#9b9895]">
                      {primarySpotlight.model.id}
                    </code>
                  </p>
                </div>
              </div>

              <p className="mt-3 max-w-[54ch] text-[13px] leading-[1.55] text-[#d7d3cf]">
                {primarySpotlight.dossier.shinesAt[0]}.
              </p>
            </div>

            <div className="mt-5 flex flex-wrap items-center justify-between gap-3 border-t border-[#3b302b] pt-3.5">
              <div className="flex flex-wrap items-center gap-1.5">
                {primarySpotlight.dossier.suggestedTags.slice(0, 3).map((tag) => (
                  <span
                    key={tag}
                    className="rounded-[6px] border border-[#3e3430] bg-[#1a1817] px-2 py-0.5 text-[11px] text-[#c7c3be]"
                  >
                    {tag}
                  </span>
                ))}
              </div>
              <span className="inline-flex items-center gap-1 text-[12.5px] font-semibold text-[#edab93] transition group-hover:translate-x-0.5">
                Inspect model &amp; reviews
                <ArrowRight className="h-3.5 w-3.5" />
              </span>
            </div>
          </Link>

          {/* Secondary Curated Picks */}
          <div className="grid grid-cols-1 gap-3">
            {spotlightModels.slice(1, 3).map((entry) => {
              const exp = experienceMap.get(experienceKey(entry.preset.id, entry.model.id));
              return (
                <Link
                  key={entry.path}
                  to={entry.path}
                  className="group flex flex-col justify-between rounded-[14px] border border-[#323335] bg-[#1e1f20] p-4 transition hover:border-[#595652] hover:bg-[#232426]"
                >
                  <div className="flex items-start gap-3">
                    <span
                      aria-hidden="true"
                      style={{
                        backgroundColor: entry.guide.accent.bg,
                        borderColor: entry.guide.accent.border,
                        color: entry.guide.accent.text,
                      }}
                      className="flex h-9 w-9 shrink-0 items-center justify-center rounded-[9px] border font-mono text-[11.5px] font-semibold"
                    >
                      {entry.guide.monogram}
                    </span>
                    <div className="min-w-0 flex-1">
                      <div className="flex items-center justify-between gap-2">
                        <h3 className="truncate text-[14px] font-semibold text-[#f3f0ec] group-hover:text-[#edab93]">
                          {entry.model.label}
                        </h3>
                        <span className="shrink-0 rounded-[5px] bg-[#292a2b] px-1.5 py-0.5 text-[10px] font-medium text-[#c7c3be]">
                          {entry.model.role}
                        </span>
                      </div>
                      <p className="text-[11.5px] text-[#9b9895]">{entry.preset.name}</p>
                      <p className="mt-1.5 line-clamp-2 text-[12px] leading-[1.45] text-[#b5b2af]">
                        {entry.model.summary}
                      </p>
                    </div>
                  </div>
                  <div className="mt-3 flex items-center justify-between text-[11px] text-[#9b9895]">
                    <span>
                      {entry.dossier.speed} · {entry.dossier.costTier}
                      {exp ? ` · ★ ${exp.average_rating.toFixed(1)} (${exp.review_count})` : ""}
                    </span>
                    <span className="inline-flex items-center gap-0.5 font-medium text-[#d7d3cf] group-hover:text-[#edab93]">
                      Open
                      <ChevronRight className="h-3.5 w-3.5" />
                    </span>
                  </div>
                </Link>
              );
            })}
          </div>
        </section>
      )}

      {/* App Store Discovery Bar: Search + Models/Providers Toggle + Collections */}
      <div className="space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div className="relative min-w-[240px] flex-1 max-w-[440px]">
            <Search className="pointer-events-none absolute left-3 top-1/2 h-4 w-4 -translate-y-1/2 text-[#8d8a88]" />
            <input
              type="search"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder={
                isImage
                  ? "Search models, labs, or styles (e.g. typography, FLUX, local)…"
                  : "Search models, labs, or goals (e.g. Claude, reasoning, sub-second)…"
              }
              aria-label="Search BYOK store"
              className="nova-input !py-2 !pl-9 !text-[12.5px]"
            />
          </div>

          <div className="flex flex-wrap items-center gap-2.5">
            <span className="hidden text-[11.5px] text-[#8d8a88] sm:inline">
              {allModels.length} models · {presets.length} labs
              {totalExperienceNotes > 0 ? ` · ${totalExperienceNotes} studio notes` : ""}
            </span>

            <div
              role="group"
              aria-label="Browse view"
              className="inline-flex rounded-[9px] border border-[#303132] bg-[#161718] p-0.5"
            >
              <button
                type="button"
                aria-pressed={browseMode === "models"}
                onClick={() => setBrowseMode("models")}
                className={`inline-flex items-center gap-1.5 rounded-[7px] px-3 py-1.5 text-[12px] font-medium transition ${
                  browseMode === "models"
                    ? "bg-[#292a2b] text-[#f3f0ec]"
                    : "text-[#a19e9c] hover:text-[#f3f0ec]"
                }`}
              >
                <Compass className="h-3.5 w-3.5" />
                Models
              </button>
              <button
                type="button"
                aria-pressed={browseMode === "providers"}
                onClick={() => setBrowseMode("providers")}
                className={`inline-flex items-center gap-1.5 rounded-[7px] px-3 py-1.5 text-[12px] font-medium transition ${
                  browseMode === "providers"
                    ? "bg-[#292a2b] text-[#f3f0ec]"
                    : "text-[#a19e9c] hover:text-[#f3f0ec]"
                }`}
              >
                <Layers className="h-3.5 w-3.5" />
                Providers ({presets.length})
              </button>
            </div>
          </div>
        </div>

        {/* Curated Collection Pills (Models View) */}
        {browseMode === "models" && (
          <div
            role="group"
            aria-label="Curated model collections"
            className="flex flex-wrap items-center gap-1.5"
          >
            {collections.map((col) => {
              const active = collection === col.id;
              return (
                <button
                  key={col.id}
                  type="button"
                  aria-pressed={active}
                  onClick={() => setCollection(col.id)}
                  className={`rounded-full border px-3 py-1 text-[11.5px] font-medium transition ${
                    active
                      ? "border-[#edab93] bg-[#2a211d] text-[#f5c0ac]"
                      : "border-[#303132] bg-[#1a1b1c] text-[#b5b2af] hover:border-[#4b4a48] hover:text-[#f3f0ec]"
                  }`}
                >
                  {col.label}
                </button>
              );
            })}
          </div>
        )}
      </div>

      {/* MODELS CATALOG GRID */}
      {browseMode === "models" && (
        <section aria-label="Curated model catalog">
          {filteredModels.length === 0 ? (
            <div className="rounded-[12px] border border-dashed border-[#3c3c3d] bg-[#1a1b1c] p-8 text-center">
              <p className="text-[13px] text-[#b5b2af]">
                No models match “{query.trim()}” in this collection.
              </p>
              <button
                type="button"
                onClick={() => {
                  setQuery("");
                  setCollection("all");
                }}
                className="mt-2.5 text-[12.5px] font-medium text-[#edab93] underline-offset-4 hover:underline"
              >
                Reset filters
              </button>
            </div>
          ) : (
            <div className="grid grid-cols-1 gap-3 md:grid-cols-2 lg:grid-cols-3">
              {filteredModels.map((entry) => {
                const exp = experienceMap.get(experienceKey(entry.preset.id, entry.model.id));
                const isActiveModel =
                  isConnected &&
                  channelInfo?.provider_id === entry.preset.id &&
                  channelInfo?.model.toLowerCase() === entry.model.id.toLowerCase();

                return (
                  <Link
                    key={entry.path}
                    to={entry.path}
                    className={`group flex flex-col justify-between rounded-[14px] border p-4 transition ${
                      isActiveModel
                        ? "border-[#3c5945] bg-[#19231c] hover:border-[#5b8569]"
                        : "border-[#303132] bg-[#1e1f20] hover:border-[#575450] hover:bg-[#232426]"
                    }`}
                  >
                    <div>
                      <div className="flex items-start justify-between gap-2.5">
                        <div className="flex min-w-0 items-center gap-2.5">
                          <span
                            aria-hidden="true"
                            style={{
                              backgroundColor: entry.guide.accent.bg,
                              borderColor: entry.guide.accent.border,
                              color: entry.guide.accent.text,
                            }}
                            className="flex h-9 w-9 shrink-0 items-center justify-center rounded-[9px] border font-mono text-[11px] font-semibold"
                          >
                            {entry.guide.monogram}
                          </span>
                          <div className="min-w-0">
                            <h3 className="truncate text-[14px] font-semibold text-[#f3f0ec] group-hover:text-[#edab93]">
                              {entry.model.label}
                            </h3>
                            <p className="truncate text-[11.5px] text-[#9b9895]">
                              {entry.preset.name}
                            </p>
                          </div>
                        </div>

                        {isActiveModel ? (
                          <span className="inline-flex shrink-0 items-center gap-1 rounded-full border border-[#3c5945] bg-[#152018] px-2 py-0.5 text-[10px] font-medium text-[#b0d3bb]">
                            <CheckCircle2 className="h-3 w-3" />
                            Active
                          </span>
                        ) : (
                          <span className="shrink-0 rounded-[6px] bg-[#28292b] px-2 py-0.5 text-[10px] font-medium text-[#c7c3be]">
                            {entry.model.role}
                          </span>
                        )}
                      </div>

                      <p className="mt-3 line-clamp-2 text-[12px] leading-[1.5] text-[#b5b2af]">
                        {entry.model.summary}
                      </p>
                    </div>

                    <div className="mt-4 flex items-center justify-between gap-2 border-t border-[#2b2c2d] pt-3 text-[11px]">
                      <div className="flex items-center gap-2 text-[#9b9895]">
                        <span>{entry.dossier.speed}</span>
                        <span>·</span>
                        <span className="font-mono text-[#c7c3be]">{entry.dossier.costTier}</span>
                        {exp ? (
                          <>
                            <span>·</span>
                            <span className="inline-flex items-center gap-0.5 font-medium text-[#f2cc92]">
                              <Star className="h-3 w-3 fill-[#f2cc92] text-[#f2cc92]" />
                              {exp.average_rating.toFixed(1)}
                              <span className="text-[#8d8a88]">({exp.review_count})</span>
                            </span>
                          </>
                        ) : null}
                      </div>

                      <span className="inline-flex items-center gap-0.5 font-medium text-[#d7d3cf] transition group-hover:text-[#edab93]">
                        Details
                        <ChevronRight className="h-3.5 w-3.5" />
                      </span>
                    </div>
                  </Link>
                );
              })}
            </div>
          )}
        </section>
      )}

      {/* PROVIDERS DIRECTORY SHELVES (Dedicated Storefronts per Lab) */}
      {browseMode === "providers" && (
        <div className="space-y-6">
          {providerGroups.length === 0 ? (
            <div className="rounded-[12px] border border-dashed border-[#3c3c3d] bg-[#1a1b1c] p-8 text-center">
              <p className="text-[13px] text-[#b5b2af]">
                No providers match “{query.trim()}”.
              </p>
              <button
                type="button"
                onClick={() => setQuery("")}
                className="mt-2 text-[12.5px] font-medium text-[#edab93] hover:underline"
              >
                Show all providers
              </button>
            </div>
          ) : (
            providerGroups.map((group) => (
              <section key={group.tier} aria-label={group.title} className="space-y-2.5">
                <div className="flex flex-wrap items-baseline justify-between gap-2">
                  <div>
                    <h2 className="text-[14.5px] font-semibold text-[#f3f0ec]">{group.title}</h2>
                    <p className="text-[12px] text-[#9b9895]">{group.subtitle}</p>
                  </div>
                  <span className="font-mono text-[11px] text-[#7f7c79]">
                    {group.presets.length} {group.presets.length === 1 ? "provider" : "providers"}
                  </span>
                </div>

                <div className="grid grid-cols-1 gap-3 md:grid-cols-2 lg:grid-cols-3">
                  {group.presets.map((preset) => {
                    const guide = factory.getGuide(preset.id, channel);
                    const connected = isConnected && channelInfo?.provider_id === preset.id;
                    return (
                      <Link
                        key={preset.id}
                        to={buildByokStorePath(channel, preset.id)}
                        className={`group flex flex-col justify-between rounded-[14px] border p-4 transition ${
                          connected
                            ? "border-[#3c5945] bg-[#19231c] hover:border-[#5b8569]"
                            : "border-[#303132] bg-[#1e1f20] hover:border-[#575450] hover:bg-[#232426]"
                        }`}
                      >
                        <div>
                          <div className="flex items-start justify-between gap-2.5">
                            <div className="flex min-w-0 items-center gap-2.5">
                              <span
                                aria-hidden="true"
                                style={{
                                  backgroundColor: guide.accent.bg,
                                  borderColor: guide.accent.border,
                                  color: guide.accent.text,
                                }}
                                className="flex h-9 w-9 shrink-0 items-center justify-center rounded-[9px] border font-mono text-[11.5px] font-semibold"
                              >
                                {guide.monogram}
                              </span>
                              <div className="min-w-0">
                                <h3 className="truncate text-[14px] font-semibold text-[#f3f0ec] group-hover:text-[#edab93]">
                                  {preset.name}
                                </h3>
                                <p className="text-[11px] text-[#8d8a88]">{guide.billingHint}</p>
                              </div>
                            </div>
                            {connected ? (
                              <span className="inline-flex shrink-0 items-center gap-1 rounded-full border border-[#3c5945] bg-[#152018] px-2 py-0.5 text-[10px] font-medium text-[#b0d3bb]">
                                Active
                              </span>
                            ) : (
                              <span className="shrink-0 font-mono text-[10.5px] text-[#9b9895]">
                                {guide.models.length}{" "}
                                {guide.models.length === 1 ? "model" : "models"}
                              </span>
                            )}
                          </div>
                          <p className="mt-2.5 text-[12px] leading-[1.45] text-[#b5b2af]">
                            {guide.bestFor}
                          </p>
                        </div>

                        <div className="mt-3.5 flex items-center justify-between border-t border-[#2b2c2d] pt-2.5 text-[11px] text-[#9b9895]">
                          <span className="truncate font-mono">
                            {guide.models.map((m) => m.label).slice(0, 2).join(" · ")}
                          </span>
                          <span className="inline-flex shrink-0 items-center gap-0.5 font-medium text-[#d7d3cf] group-hover:text-[#edab93]">
                            Open lab
                            <ChevronRight className="h-3.5 w-3.5" />
                          </span>
                        </div>
                      </Link>
                    );
                  })}
                </div>
              </section>
            ))
          )}
        </div>
      )}

      {/* Subtle Footer Strip: Switch Between Image & Text Stores */}
      <div className="flex flex-wrap items-center justify-between gap-3 border-t border-[#2c2d2e] pt-4 text-[12px] text-[#9b9895]">
        <span>
          Looking for {isImage ? "AI text & Luna creative direction" : "image generation"} models?
        </span>
        <Link
          to={isImage ? "/settings/byok/text" : "/settings/byok/image"}
          className="inline-flex items-center gap-1.5 font-medium text-[#edab93] underline-offset-4 hover:underline"
        >
          {isImage ? (
            <MessageSquareText className="h-3.5 w-3.5" />
          ) : (
            <ImageIcon className="h-3.5 w-3.5" />
          )}
          Browse {isImage ? "AI Text Models Store" : "Image Models Store"}
          <ArrowRight className="h-3.5 w-3.5" />
        </Link>
      </div>
    </div>
  );
}
