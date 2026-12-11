// [LAYER: UI]
import { useMemo, useState } from "react";
import { Link } from "react-router-dom";
import {
  AlertTriangle,
  ArrowLeft,
  ArrowUpRight,
  BookOpen,
  Check,
  CheckCircle2,
  ChevronRight,
  Copy,
  Lightbulb,
  Loader2,
  MessageSquarePlus,
  Sparkles,
  Star,
  Trash2,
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

interface ByokModelDetailPageProps {
  channel: ByokChannel;
  providerId: string;
  modelId: string;
  presets: ByokProviderPreset[];
  channelInfo: ByokChannelInfo | null;
  experiences: ByokModelExperienceSummary[];
  onChannelInfoChange: (info: ByokChannelInfo) => void;
  onExperiencesChanged: () => Promise<void> | void;
  onToast: (message: string) => void;
}

function formatShortDate(iso: string): string {
  const parsed = new Date(iso);
  if (Number.isNaN(parsed.getTime())) return iso;
  return parsed.toLocaleDateString(undefined, {
    month: "short",
    day: "numeric",
    year: "numeric",
  });
}

export function ByokModelDetailPage({
  channel,
  providerId,
  modelId,
  presets,
  channelInfo,
  experiences,
  onChannelInfoChange,
  onExperiencesChanged,
  onToast,
}: ByokModelDetailPageProps) {
  const isImage = channel === "image";
  const factory = byokChannelRouter.factory;

  const entry = useMemo(
    () => factory.getModelEntry(channel, providerId, modelId, presets),
    [factory, channel, providerId, modelId, presets],
  );

  const [copiedSlug, setCopiedSlug] = useState(false);
  const [composerOpen, setComposerOpen] = useState(false);
  const [ratingDraft, setRatingDraft] = useState<number>(5);
  const [authorDraft, setAuthorDraft] = useState("");
  const [headlineDraft, setHeadlineDraft] = useState("");
  const [notesDraft, setNotesDraft] = useState("");
  const [tipDraft, setTipDraft] = useState("");
  const [selectedTags, setSelectedTags] = useState<string[]>([]);
  const [submittingReview, setSubmittingReview] = useState(false);
  const [reviewError, setReviewError] = useState<string | null>(null);
  const [deletingReviewId, setDeletingReviewId] = useState<string | null>(null);

  if (!entry) {
    return (
      <div className="rounded-[14px] border border-[#3c3c3d] bg-[#1e1f20] p-8 text-center">
        <h2 className="text-[17px] font-semibold text-[#f3f0ec]">Model page not found</h2>
        <p className="mt-1.5 text-[13px] text-[#b5b2af]">
          Provider <code className="font-mono text-[#edab93]">{providerId}</code> is not registered
          for the {isImage ? "Image Models" : "AI Text Models"} store.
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

  const { preset, guide, model, dossier } = entry;
  const isConnectedProvider = Boolean(
    channelInfo?.api_key_configured && channelInfo.provider_id === preset.id,
  );
  const isModelActive = Boolean(
    isConnectedProvider && channelInfo?.model.toLowerCase() === model.id.toLowerCase(),
  );

  const experienceSummary = useMemo(
    () =>
      experiences.find(
        (s) =>
          s.provider_id === preset.id &&
          s.model_id.toLowerCase() === model.id.toLowerCase(),
      ) ?? null,
    [experiences, preset.id, model.id],
  );

  const siblingModels = useMemo(
    () =>
      factory
        .listCatalogModels(channel, [preset])
        .filter((item) => item.model.id.toLowerCase() !== model.id.toLowerCase()),
    [factory, channel, preset, model.id],
  );

  const handleCopySlug = async () => {
    try {
      await navigator.clipboard.writeText(model.id);
      setCopiedSlug(true);
      onToast(`Copied model ID ${model.id}`);
      window.setTimeout(() => setCopiedSlug(false), 1800);
    } catch {
      onToast(model.id);
    }
  };

  const toggleTag = (tag: string) => {
    setSelectedTags((prev) =>
      prev.includes(tag)
        ? prev.filter((t) => t !== tag)
        : prev.length >= 6
          ? prev
          : [...prev, tag],
    );
  };

  const handlePublishReview = async (e: React.FormEvent) => {
    e.preventDefault();
    setReviewError(null);
    if (headlineDraft.trim().length < 3) {
      setReviewError("Add a short headline (at least 3 characters).");
      return;
    }
    if (notesDraft.trim().length < 8) {
      setReviewError("Share at least a brief sentence about your experience.");
      return;
    }
    setSubmittingReview(true);
    try {
      await byokChannelRouter.createModelExperience({
        channel,
        provider_id: preset.id,
        model_id: model.id,
        author: authorDraft.trim() || undefined,
        rating: ratingDraft,
        headline: headlineDraft.trim(),
        experience_notes: notesDraft.trim(),
        prompt_tip: tipDraft.trim() || undefined,
        best_for_tags: selectedTags,
      });
      setHeadlineDraft("");
      setNotesDraft("");
      setTipDraft("");
      setSelectedTags([]);
      setRatingDraft(5);
      setComposerOpen(false);
      await onExperiencesChanged();
      onToast(`Published experience note for ${model.label}`);
    } catch (err) {
      setReviewError(err instanceof Error ? err.message : "Failed to save experience note");
    } finally {
      setSubmittingReview(false);
    }
  };

  const handleDeleteReview = async (reviewId: string) => {
    setDeletingReviewId(reviewId);
    try {
      await byokChannelRouter.deleteModelExperience(reviewId);
      await onExperiencesChanged();
      onToast("Removed experience note");
    } catch (err) {
      onToast(err instanceof Error ? err.message : "Failed to remove note");
    } finally {
      setDeletingReviewId(null);
    }
  };

  const reviewCount = experienceSummary?.review_count ?? 0;

  return (
    <div className="space-y-6 pb-12">
      {/* Breadcrumb Navigation */}
      <nav aria-label="Breadcrumb" className="flex flex-wrap items-center gap-1.5 text-[12px] text-[#9b9895]">
        <Link
          to={buildByokStorePath(channel)}
          className="inline-flex items-center gap-1 text-[#b5b2af] transition hover:text-[#f3f0ec]"
        >
          <ArrowLeft className="h-3.5 w-3.5" />
          {isImage ? "Image Models Store" : "AI Text Models Store"}
        </Link>
        <ChevronRight className="h-3.5 w-3.5 text-[#666360]" />
        <Link
          to={entry.providerPath}
          className="text-[#b5b2af] transition hover:text-[#f3f0ec]"
        >
          {preset.name}
        </Link>
        <ChevronRight className="h-3.5 w-3.5 text-[#666360]" />
        <span className="font-medium text-[#f3f0ec]">{model.label}</span>
      </nav>

      {/* Model App Store Hero */}
      <header className="rounded-[16px] border border-[#3c3c3d] bg-[#1f2021] p-5 sm:p-6">
        <div className="flex flex-wrap items-start justify-between gap-4">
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
                <h2 className="text-[22px] font-semibold tracking-[-0.025em] text-[#f3f0ec]">
                  {model.label}
                </h2>
                <span className="rounded-[6px] bg-[#2a2b2d] px-2 py-0.5 text-[11px] font-medium text-[#d7d3cf]">
                  {model.role}
                </span>
                {isModelActive && (
                  <span className="inline-flex items-center gap-1 rounded-full border border-[#3c5945] bg-[#1a291f] px-2.5 py-0.5 text-[11px] font-medium text-[#b0d3bb]">
                    <CheckCircle2 className="h-3 w-3" />
                    Active in Studio
                  </span>
                )}
              </div>

              <div className="mt-1 flex flex-wrap items-center gap-2 text-[12.5px] text-[#b5b2af]">
                <span>
                  by{" "}
                  <Link
                    to={entry.providerPath}
                    className="font-medium text-[#edab93] underline-offset-4 hover:underline"
                  >
                    {preset.name}
                  </Link>
                </span>
                <span className="text-[#5a5856]">·</span>
                <button
                  type="button"
                  onClick={() => void handleCopySlug()}
                  title="Copy exact API model ID"
                  className="inline-flex items-center gap-1.5 rounded-[6px] border border-[#303132] bg-[#161718] px-2 py-0.5 font-mono text-[11.5px] text-[#c7c3be] transition hover:border-[#4f4d4a] hover:text-[#f3f0ec]"
                >
                  <span>{model.id}</span>
                  {copiedSlug ? (
                    <Check className="h-3 w-3 text-[#b0d3bb]" />
                  ) : (
                    <Copy className="h-3 w-3 text-[#8d8a88]" />
                  )}
                </button>
              </div>

              <p className="mt-2.5 max-w-[60ch] text-[13.5px] leading-[1.55] text-[#d7d3cf]">
                {model.summary}
              </p>
            </div>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            <a
              href="#byok-connect-card"
              className="nova-btn nova-btn-primary !min-h-[38px] !px-4 !text-[12.5px]"
            >
              {isModelActive
                ? "Manage connection"
                : isConnectedProvider
                  ? "Activate model"
                  : `Connect ${preset.name.split(" ")[0]}`}
            </a>
            <button
              type="button"
              onClick={() => {
                setComposerOpen(true);
                document.getElementById("experience-reviews")?.scrollIntoView({ behavior: "smooth" });
              }}
              className="nova-btn !min-h-[38px] !px-3.5 !text-[12.5px]"
            >
              <MessageSquarePlus className="h-3.5 w-3.5 text-[#edab93]" />
              Add experience note
            </button>
          </div>
        </div>

        {/* 4-Column App Store Spec Strip */}
        <div className="mt-5 grid grid-cols-2 gap-4 border-t border-[#2f3032] pt-4 sm:grid-cols-4">
          <div>
            <div className="text-[10.5px] font-semibold uppercase tracking-[0.06em] text-[#8d8a88]">
              Speed
            </div>
            <div className="mt-1 text-[14px] font-semibold text-[#f3f0ec]">{dossier.speed}</div>
          </div>
          <div>
            <div className="text-[10.5px] font-semibold uppercase tracking-[0.06em] text-[#8d8a88]">
              Cost Profile
            </div>
            <div className="mt-1 text-[14px] font-semibold text-[#f3f0ec]">
              {dossier.costTier}{" "}
              <span className="text-[11.5px] font-normal text-[#9b9895]">
                · {guide.billingHint}
              </span>
            </div>
          </div>
          <div>
            <div className="text-[10.5px] font-semibold uppercase tracking-[0.06em] text-[#8d8a88]">
              Profile
            </div>
            <div className="mt-1 truncate text-[12.5px] font-medium text-[#d7d3cf]">
              {dossier.outputProfile}
            </div>
          </div>
          <div>
            <div className="text-[10.5px] font-semibold uppercase tracking-[0.06em] text-[#8d8a88]">
              Studio Experience
            </div>
            <div className="mt-1 flex items-center gap-1.5 text-[14px] font-semibold text-[#f3f0ec]">
              {experienceSummary ? (
                <>
                  <Star className="h-3.5 w-3.5 fill-[#f2cc92] text-[#f2cc92]" />
                  <span>{experienceSummary.average_rating.toFixed(1)}</span>
                  <span className="text-[11.5px] font-normal text-[#9b9895]">
                    ({reviewCount} {reviewCount === 1 ? "note" : "notes"})
                  </span>
                </>
              ) : (
                <span className="text-[12.5px] font-normal text-[#9b9895]">No notes yet</span>
              )}
            </div>
          </div>
        </div>
      </header>

      {/* Main Two-Column Detail Body */}
      <div className="grid grid-cols-1 gap-6 lg:grid-cols-[minmax(0,1.45fr)_350px] lg:items-start">
        <div className="space-y-6">
          {/* Capabilities & Honest Trade-offs */}
          <section
            aria-labelledby="model-overview-heading"
            className="rounded-[14px] border border-[#303132] bg-[#1b1c1d] p-5"
          >
            <h3 id="model-overview-heading" className="text-[15px] font-semibold text-[#f3f0ec]">
              Where {model.label} shines
            </h3>
            <ul className="mt-3 space-y-2.5 text-[13px] text-[#d7d3cf]">
              {dossier.shinesAt.map((point, idx) => (
                <li key={idx} className="flex items-start gap-2.5">
                  <CheckCircle2 className="mt-0.5 h-4 w-4 shrink-0 text-[#b0d3bb]" />
                  <span className="leading-[1.5]">{point}</span>
                </li>
              ))}
            </ul>

            <div className="mt-4 flex items-start gap-2.5 rounded-[10px] border border-[#4a3e2c] bg-[#221d16] px-3.5 py-3 text-[12.5px] text-[#e6cfab]">
              <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0 text-[#f2cc92]" />
              <div>
                <span className="font-semibold text-[#f5ddb6]">Keep in mind: </span>
                {dossier.watchOutFor}
              </div>
            </div>

            <div className="mt-4 border-t border-[#2b2c2d] pt-3.5 text-[12.5px] leading-[1.55] text-[#a8a4a0]">
              <span className="font-semibold text-[#d7d3cf]">How Dreambees routes it: </span>
              {guide.howItWorks}
            </div>
          </section>

          {/* Prompting Playbook & Clickable Starter Prompts */}
          <section
            aria-labelledby="model-playbook-heading"
            className="rounded-[14px] border border-[#303132] bg-[#1b1c1d] p-5"
          >
            <h3
              id="model-playbook-heading"
              className="flex items-center gap-2 text-[15px] font-semibold text-[#f3f0ec]"
            >
              <Lightbulb className="h-4 w-4 text-[#edab93]" />
              Prompting playbook &amp; starter prompts
            </h3>

            <ol className="mt-3 space-y-2 text-[12.5px] text-[#c7c3be]">
              {dossier.promptTips.map((tip, idx) => (
                <li key={idx} className="flex items-start gap-2.5">
                  <span className="mt-0.5 flex h-4.5 w-4.5 shrink-0 items-center justify-center rounded-full bg-[#2a211d] font-mono text-[10px] font-semibold text-[#edab93]">
                    {idx + 1}
                  </span>
                  <span className="leading-[1.5]">{tip}</span>
                </li>
              ))}
            </ol>

            <div className="mt-4 grid grid-cols-1 gap-3 sm:grid-cols-2">
              {dossier.samplePrompts.map((sample) => {
                const targetHref =
                  sample.target === "create"
                    ? `/create?prompt=${encodeURIComponent(sample.prompt)}`
                    : `/chat`;
                return (
                  <div
                    key={sample.title}
                    className="flex flex-col justify-between rounded-[11px] border border-[#2f3032] bg-[#151617] p-3.5"
                  >
                    <div>
                      <div className="flex items-center justify-between gap-2">
                        <span className="text-[12.5px] font-semibold text-[#f3f0ec]">
                          {sample.title}
                        </span>
                        <Sparkles className="h-3.5 w-3.5 text-[#edab93]" />
                      </div>
                      <p className="mt-1.5 text-[12px] leading-[1.5] text-[#a8a4a0]">
                        “{sample.prompt}”
                      </p>
                    </div>
                    <div className="mt-3 flex items-center justify-between border-t border-[#262728] pt-2.5">
                      <Link
                        to={targetHref}
                        className="inline-flex items-center gap-1 text-[11.5px] font-medium text-[#edab93] underline-offset-4 hover:underline"
                      >
                        {sample.target === "create" ? "Try in Create" : "Open in Chat"}
                        <ArrowUpRight className="h-3.5 w-3.5" />
                      </Link>
                      <button
                        type="button"
                        onClick={async () => {
                          try {
                            await navigator.clipboard.writeText(sample.prompt);
                            onToast("Copied starter prompt");
                          } catch {
                            onToast("Ready to paste");
                          }
                        }}
                        className="text-[11px] text-[#8d8a88] hover:text-[#f3f0ec]"
                      >
                        Copy
                      </button>
                    </div>
                  </div>
                );
              })}
            </div>
          </section>

          {/* Studio Experience Overviews & Field Notes (Backend-Persisted Reviews) */}
          <section
            id="experience-reviews"
            aria-labelledby="experience-reviews-heading"
            className="rounded-[14px] border border-[#303132] bg-[#1b1c1d] p-5"
          >
            <div className="flex flex-wrap items-center justify-between gap-3">
              <div>
                <h3
                  id="experience-reviews-heading"
                  className="text-[15.5px] font-semibold text-[#f3f0ec]"
                >
                  Experience overviews &amp; studio field notes
                </h3>
                <p className="mt-0.5 text-[12.5px] text-[#9b9895]">
                  Record real-world impressions, ratings, and prompting tricks for {model.label}.
                </p>
              </div>
              <button
                type="button"
                onClick={() => setComposerOpen((v) => !v)}
                className="nova-btn !min-h-[34px] !px-3 !text-[12px]"
              >
                <MessageSquarePlus className="h-3.5 w-3.5 text-[#edab93]" />
                {composerOpen ? "Close composer" : "Write overview"}
              </button>
            </div>

            {/* Rating Breakdown + Top Experience Tags */}
            {experienceSummary && reviewCount > 0 && (
              <div className="mt-4 grid grid-cols-1 gap-4 rounded-[11px] border border-[#2c2d2e] bg-[#151617] p-4 sm:grid-cols-[140px_minmax(0,1fr)]">
                <div className="flex flex-col items-center justify-center border-b border-[#28292a] pb-3 sm:border-r sm:border-b-0 sm:pr-4 sm:pb-0">
                  <div className="font-mono text-[30px] font-semibold leading-none text-[#f3f0ec]">
                    {experienceSummary.average_rating.toFixed(1)}
                  </div>
                  <div className="mt-1.5 flex items-center gap-0.5">
                    {[1, 2, 3, 4, 5].map((n) => (
                      <Star
                        key={n}
                        className={`h-3.5 w-3.5 ${
                          n <= Math.round(experienceSummary.average_rating)
                            ? "fill-[#f2cc92] text-[#f2cc92]"
                            : "text-[#4a4846]"
                        }`}
                      />
                    ))}
                  </div>
                  <div className="mt-1 text-[11px] text-[#8d8a88]">
                    {reviewCount} {reviewCount === 1 ? "overview" : "overviews"}
                  </div>
                </div>

                <div className="space-y-2.5">
                  <div className="space-y-1">
                    {[5, 4, 3, 2, 1].map((star) => {
                      const count = experienceSummary.rating_distribution[star - 1] ?? 0;
                      const pct = reviewCount > 0 ? Math.round((count / reviewCount) * 100) : 0;
                      return (
                        <div key={star} className="flex items-center gap-2 text-[11px]">
                          <span className="w-6 shrink-0 font-mono text-[#a19e9c]">{star}★</span>
                          <div className="h-1.5 flex-1 overflow-hidden rounded-full bg-[#262728]">
                            <div
                              className="h-full rounded-full bg-[#edab93]"
                              style={{ width: `${pct}%` }}
                            />
                          </div>
                          <span className="w-6 shrink-0 text-right font-mono text-[#8d8a88]">
                            {count}
                          </span>
                        </div>
                      );
                    })}
                  </div>

                  {experienceSummary.top_tags.length > 0 && (
                    <div className="flex flex-wrap items-center gap-1.5 pt-1">
                      {experienceSummary.top_tags.map((item) => (
                        <span
                          key={item.tag}
                          className="rounded-full border border-[#343536] bg-[#1e1f20] px-2.5 py-0.5 text-[11px] text-[#d7d3cf]"
                        >
                          {item.tag}{" "}
                          <span className="font-mono text-[#8d8a88]">{item.count}</span>
                        </span>
                      ))}
                    </div>
                  )}
                </div>
              </div>
            )}

            {/* Interactive Experience Review Composer */}
            {composerOpen && (
              <form
                onSubmit={(e) => void handlePublishReview(e)}
                className="mt-4 space-y-3.5 rounded-[12px] border border-[#453a35] bg-[#181717] p-4"
              >
                <div className="flex flex-wrap items-center justify-between gap-3">
                  <div>
                    <span className="block text-[12px] font-semibold text-[#f3f0ec]">
                      Overall experience rating
                    </span>
                    <div className="mt-1.5 flex items-center gap-1" role="radiogroup" aria-label="Star rating">
                      {[1, 2, 3, 4, 5].map((star) => (
                        <button
                          key={star}
                          type="button"
                          role="radio"
                          aria-checked={ratingDraft === star}
                          aria-label={`${star} ${star === 1 ? "star" : "stars"}`}
                          onClick={() => setRatingDraft(star)}
                          className="rounded-md p-1 transition hover:bg-[#2a2320]"
                        >
                          <Star
                            className={`h-5 w-5 ${
                              star <= ratingDraft
                                ? "fill-[#f2cc92] text-[#f2cc92]"
                                : "text-[#54524f]"
                            }`}
                          />
                        </button>
                      ))}
                      <span className="ml-1.5 font-mono text-[12px] text-[#c7c3be]">
                        {ratingDraft} / 5
                      </span>
                    </div>
                  </div>

                  <label className="block w-full sm:w-[200px]">
                    <span className="text-[11.5px] font-medium text-[#b5b2af]">
                      Your name (optional)
                    </span>
                    <input
                      type="text"
                      value={authorDraft}
                      onChange={(e) => setAuthorDraft(e.target.value)}
                      placeholder="Studio Creator"
                      maxLength={48}
                      className="nova-input mt-1 !py-1.5 text-[12px]"
                    />
                  </label>
                </div>

                <label className="block">
                  <span className="text-[11.5px] font-medium text-[#b5b2af]">Headline</span>
                  <input
                    type="text"
                    required
                    value={headlineDraft}
                    onChange={(e) => setHeadlineDraft(e.target.value)}
                    placeholder={`e.g. Crisp lighting and fast turnaround with ${model.label}`}
                    maxLength={140}
                    className="nova-input mt-1 !py-2 text-[12.5px]"
                  />
                </label>

                <label className="block">
                  <span className="text-[11.5px] font-medium text-[#b5b2af]">
                    Hands-on experience notes
                  </span>
                  <textarea
                    required
                    rows={3}
                    value={notesDraft}
                    onChange={(e) => setNotesDraft(e.target.value)}
                    placeholder="What worked well? How did quality, speed, consistency, or cost feel in real studio sessions?"
                    maxLength={2000}
                    className="nova-input mt-1 text-[12.5px] leading-relaxed"
                  />
                </label>

                <label className="block">
                  <span className="text-[11.5px] font-medium text-[#b5b2af]">
                    Prompting tip for next time (optional)
                  </span>
                  <input
                    type="text"
                    value={tipDraft}
                    onChange={(e) => setTipDraft(e.target.value)}
                    placeholder="e.g. Put poster titles in double quotes and specify 85mm lens"
                    maxLength={400}
                    className="nova-input mt-1 !py-1.5 text-[12px]"
                  />
                </label>

                <div>
                  <span className="block text-[11.5px] font-medium text-[#b5b2af]">
                    Tag strengths (up to 6)
                  </span>
                  <div className="mt-1.5 flex flex-wrap gap-1.5">
                    {dossier.suggestedTags.map((tag) => {
                      const active = selectedTags.includes(tag);
                      return (
                        <button
                          key={tag}
                          type="button"
                          aria-pressed={active}
                          onClick={() => toggleTag(tag)}
                          className={`rounded-full border px-2.5 py-0.5 text-[11px] font-medium transition ${
                            active
                              ? "border-[#edab93] bg-[#2d221e] text-[#f5c0ac]"
                              : "border-[#343536] bg-[#161718] text-[#a8a4a0] hover:text-[#f3f0ec]"
                          }`}
                        >
                          {tag}
                        </button>
                      );
                    })}
                  </div>
                </div>

                {reviewError && (
                  <p role="alert" className="text-[12px] text-[#ffb3b3]">
                    {reviewError}
                  </p>
                )}

                <div className="flex flex-wrap items-center gap-2 pt-1">
                  <button
                    type="submit"
                    disabled={submittingReview}
                    className="nova-btn nova-btn-primary !min-h-[36px] !px-4 !text-[12px]"
                  >
                    {submittingReview ? (
                      <Loader2 className="h-3.5 w-3.5 animate-spin" />
                    ) : (
                      <Check className="h-3.5 w-3.5" />
                    )}
                    Publish experience note
                  </button>
                  <button
                    type="button"
                    onClick={() => setComposerOpen(false)}
                    className="nova-btn !min-h-[36px] !px-3 !text-[12px]"
                  >
                    Cancel
                  </button>
                </div>
              </form>
            )}

            {/* Published Experience Reviews Feed */}
            {experienceSummary && experienceSummary.reviews.length > 0 ? (
              <div className="mt-4 space-y-3">
                {experienceSummary.reviews.map((rev) => (
                  <article
                    key={rev.review_id}
                    className="rounded-[11px] border border-[#2c2d2e] bg-[#151617] p-4"
                  >
                    <div className="flex flex-wrap items-start justify-between gap-2">
                      <div>
                        <div className="flex flex-wrap items-center gap-2">
                          <div className="flex items-center gap-0.5" aria-label={`${rev.rating} out of 5 stars`}>
                            {[1, 2, 3, 4, 5].map((n) => (
                              <Star
                                key={n}
                                className={`h-3.5 w-3.5 ${
                                  n <= rev.rating
                                    ? "fill-[#f2cc92] text-[#f2cc92]"
                                    : "text-[#42403e]"
                                }`}
                              />
                            ))}
                          </div>
                          <h4 className="text-[13.5px] font-semibold text-[#f3f0ec]">
                            {rev.headline}
                          </h4>
                        </div>
                        <p className="mt-0.5 text-[11px] text-[#8d8a88]">
                          {rev.author} · {formatShortDate(rev.created_at)}
                        </p>
                      </div>

                      <button
                        type="button"
                        aria-label="Delete experience note"
                        disabled={deletingReviewId === rev.review_id}
                        onClick={() => void handleDeleteReview(rev.review_id)}
                        className="inline-flex h-7 w-7 items-center justify-center rounded-md text-[#7f7c79] transition hover:bg-[#2a1d1f] hover:text-[#ffb3b3]"
                      >
                        {deletingReviewId === rev.review_id ? (
                          <Loader2 className="h-3.5 w-3.5 animate-spin" />
                        ) : (
                          <Trash2 className="h-3.5 w-3.5" />
                        )}
                      </button>
                    </div>

                    <p className="mt-2.5 text-[12.5px] leading-[1.6] text-[#d7d3cf]">
                      {rev.experience_notes}
                    </p>

                    {rev.prompt_tip && (
                      <div className="mt-2.5 flex items-start gap-2 rounded-[8px] border border-[#2e2a26] bg-[#1c1a18] px-3 py-2 text-[12px] text-[#e0c8b8]">
                        <Lightbulb className="mt-0.5 h-3.5 w-3.5 shrink-0 text-[#edab93]" />
                        <span>
                          <strong className="font-semibold text-[#f5c0ac]">Tip: </strong>
                          {rev.prompt_tip}
                        </span>
                      </div>
                    )}

                    {rev.best_for_tags.length > 0 && (
                      <div className="mt-2.5 flex flex-wrap gap-1.5">
                        {rev.best_for_tags.map((tag) => (
                          <span
                            key={tag}
                            className="rounded-full border border-[#303132] bg-[#1e1f20] px-2 py-0.5 text-[10.5px] text-[#b5b2af]"
                          >
                            {tag}
                          </span>
                        ))}
                      </div>
                    )}
                  </article>
                ))}
              </div>
            ) : !composerOpen ? (
              <div className="mt-4 rounded-[11px] border border-dashed border-[#343536] bg-[#151617] px-4 py-6 text-center">
                <p className="text-[12.5px] text-[#b5b2af]">
                  No studio experience notes for {model.label} yet.
                </p>
                <p className="mt-1 text-[11.5px] text-[#8d8a88]">
                  After trying {model.label}, log what worked, how it felt, and your best prompt tricks.
                </p>
                <button
                  type="button"
                  onClick={() => setComposerOpen(true)}
                  className="nova-btn mt-3.5 !min-h-[34px] !px-3.5 !text-[12px]"
                >
                  <MessageSquarePlus className="h-3.5 w-3.5 text-[#edab93]" />
                  Be the first to write an overview
                </button>
              </div>
            ) : null}
          </section>

          {/* 3-Step Provider Setup Reference */}
          <section
            aria-label="Provider setup steps"
            className="rounded-[14px] border border-[#303132] bg-[#1b1c1d] p-5"
          >
            <h3 className="flex items-center gap-2 text-[14px] font-semibold text-[#f3f0ec]">
              <BookOpen className="h-4 w-4 text-[#edab93]" />
              Quick setup for {preset.name}
            </h3>
            <ol className="mt-3 space-y-2 text-[12.5px] text-[#c7c3be]">
              {guide.setupSteps.map((step, idx) => (
                <li key={idx} className="flex items-start gap-2.5">
                  <span className="mt-0.5 flex h-5 w-5 shrink-0 items-center justify-center rounded-full bg-[#2a211d] font-mono text-[10.5px] font-semibold text-[#edab93]">
                    {idx + 1}
                  </span>
                  <span className="leading-[1.5]">{step}</span>
                </li>
              ))}
            </ol>
          </section>
        </div>

        {/* Right Rail: Connect / Activate + Sibling Models */}
        <div className="space-y-4">
          <ByokConnectCard
            channel={channel}
            preset={preset}
            targetModelId={model.id}
            targetModelLabel={model.label}
            channelInfo={channelInfo}
            onChannelInfoChange={onChannelInfoChange}
            onToast={onToast}
            compact
          />

          {siblingModels.length > 0 && (
            <div className="rounded-[14px] border border-[#303132] bg-[#1b1c1d] p-4">
              <div className="flex items-center justify-between gap-2">
                <h3 className="text-[13px] font-semibold text-[#f3f0ec]">
                  More from {preset.name}
                </h3>
                <Link
                  to={entry.providerPath}
                  className="text-[11px] font-medium text-[#edab93] hover:underline"
                >
                  All
                </Link>
              </div>
              <div className="mt-2.5 space-y-1.5">
                {siblingModels.map((sib) => (
                  <Link
                    key={sib.path}
                    to={sib.path}
                    className="group flex items-center justify-between gap-2 rounded-[9px] border border-[#2c2d2e] bg-[#151617] px-3 py-2.5 transition hover:border-[#4b4a48] hover:bg-[#1e1f20]"
                  >
                    <div className="min-w-0">
                      <div className="truncate text-[12.5px] font-semibold text-[#f3f0ec] group-hover:text-[#edab93]">
                        {sib.model.label}
                      </div>
                      <div className="truncate text-[11px] text-[#9b9895]">
                        {sib.model.role} · {sib.dossier.speed} · {sib.dossier.costTier}
                      </div>
                    </div>
                    <ChevronRight className="h-3.5 w-3.5 shrink-0 text-[#7f7c79] group-hover:text-[#edab93]" />
                  </Link>
                ))}
              </div>
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
