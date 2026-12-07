// [LAYER: UI]
import { useEffect, useState } from "react";
import {
  Check,
  ChevronLeft,
  ChevronRight,
  Copy,
  Download,
  Heart,
  Image as ImageIcon,
  Minus,
  Plus,
  RefreshCw,
  Sparkles,
  X,
} from "lucide-react";
import {
  formatConceptLabel,
  type MicroTraceStep,
  type WeightedInferenceCandidate,
} from "../types/micro";

export interface LibraryImageEntry {
  id: string;
  prompt: string;
  latencyMs: number;
  candidatesScored: number;
  duplicatesCollapsed: number;
  createdAt: string;
  candidate: WeightedInferenceCandidate;
  walkthrough: MicroTraceStep[];
}

interface NovaImageDialogProps {
  items: LibraryImageEntry[];
  activeIndex: number | null;
  favorites: Set<string>;
  onClose: () => void;
  onNavigate: (nextIndex: number) => void;
  onToggleFavorite: (imageId: string) => void;
  onReusePrompt: (prompt: string) => void;
  onMoreLikeThis?: (prompt: string) => void;
}

export function NovaImageDialog({
  items,
  activeIndex,
  favorites,
  onClose,
  onNavigate,
  onToggleFavorite,
  onReusePrompt,
  onMoreLikeThis,
}: NovaImageDialogProps) {
  const [zoomMode, setZoomMode] = useState<"fit" | "actual" | "custom">("fit");
  const [zoomScale, setZoomScale] = useState(1);
  const [copied, setCopied] = useState(false);
  const [imgFailed, setImgFailed] = useState(false);

  const item = activeIndex !== null ? items[activeIndex] ?? null : null;

  useEffect(() => {
    setZoomMode("fit");
    setZoomScale(1);
    setCopied(false);
    setImgFailed(false);
  }, [activeIndex]);

  useEffect(() => {
    if (activeIndex === null) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
      if (e.key === "ArrowLeft" && activeIndex > 0) onNavigate(activeIndex - 1);
      if (e.key === "ArrowRight" && activeIndex < items.length - 1) onNavigate(activeIndex + 1);
      if (e.key === "0") {
        setZoomMode("fit");
        setZoomScale(1);
      }
      if (e.key === "1") {
        setZoomMode("actual");
        setZoomScale(1);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [activeIndex, items.length, onClose, onNavigate]);

  if (activeIndex === null || !item) return null;

  const { candidate } = item;
  const isFav = favorites.has(candidate.image_id);

  const handleCopyPrompt = async () => {
    try {
      await navigator.clipboard.writeText(item.prompt);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1800);
    } catch {
      // Clipboard unavailable
    }
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-[#08090b]/85 p-0 backdrop-blur-[3px] sm:p-4 md:p-6"
      role="dialog"
      aria-modal="true"
      aria-label="Image details"
      onClick={onClose}
    >
      <div
        className="flex h-[100dvh] w-full flex-col overflow-hidden bg-[#171819] text-[#f3f0ec] shadow-[0_24px_80px_rgba(0,0,0,0.65)] sm:h-auto sm:max-h-[92dvh] sm:w-[min(1240px,95vw)] sm:rounded-[14px] sm:border sm:border-[#3c3c3d]"
        onClick={(e) => e.stopPropagation()}
      >
        {/* NOVAV2 Dialog Topbar */}
        <div className="flex flex-wrap items-center justify-between gap-3 border-b border-[#303132] px-4 py-2">
          <span className="text-[13px] font-medium text-[#b5b2af]">
            Image {activeIndex + 1} of {items.length}
          </span>

          <div className="flex items-center gap-1.5">
            <div className="flex items-center gap-1" role="group" aria-label="Image zoom">
              <button
                type="button"
                aria-pressed={zoomMode === "fit"}
                onClick={() => {
                  setZoomMode("fit");
                  setZoomScale(1);
                }}
                className={`nova-btn !min-h-[36px] !px-3 !text-xs ${
                  zoomMode === "fit" ? "nova-btn-pressed" : ""
                }`}
              >
                Fit
              </button>
              <button
                type="button"
                aria-pressed={zoomMode === "actual"}
                onClick={() => {
                  setZoomMode("actual");
                  setZoomScale(1.35);
                }}
                className={`nova-btn !min-h-[36px] !px-3 !text-xs ${
                  zoomMode === "actual" ? "nova-btn-pressed" : ""
                }`}
              >
                100%
              </button>
              <button
                type="button"
                aria-label="Zoom out"
                onClick={() => {
                  setZoomMode("custom");
                  setZoomScale((s) => Math.max(0.5, Number((s - 0.25).toFixed(2))));
                }}
                className="inline-flex h-9 w-9 items-center justify-center rounded-lg text-[#b5b2af] hover:bg-[#292a2b] hover:text-[#f3f0ec]"
              >
                <Minus className="h-4 w-4" />
              </button>
              <span className="min-w-[40px] text-center font-mono text-xs text-[#a19e9c]">
                {zoomMode === "fit" ? "Fit" : `${Math.round(zoomScale * 100)}%`}
              </span>
              <button
                type="button"
                aria-label="Zoom in"
                onClick={() => {
                  setZoomMode("custom");
                  setZoomScale((s) => Math.min(2.5, Number((s + 0.25).toFixed(2))));
                }}
                className="inline-flex h-9 w-9 items-center justify-center rounded-lg text-[#b5b2af] hover:bg-[#292a2b] hover:text-[#f3f0ec]"
              >
                <Plus className="h-4 w-4" />
              </button>
            </div>

            <span className="mx-1 h-5 w-px bg-[#3c3c3d]" aria-hidden="true" />

            <button
              type="button"
              aria-label="Previous image"
              disabled={activeIndex <= 0}
              onClick={() => onNavigate(activeIndex - 1)}
              className="inline-flex h-9 w-9 items-center justify-center rounded-lg text-[#b5b2af] hover:bg-[#292a2b] hover:text-[#f3f0ec] disabled:opacity-35"
            >
              <ChevronLeft className="h-4 w-4" />
            </button>
            <button
              type="button"
              aria-label="Next image"
              disabled={activeIndex >= items.length - 1}
              onClick={() => onNavigate(activeIndex + 1)}
              className="inline-flex h-9 w-9 items-center justify-center rounded-lg text-[#b5b2af] hover:bg-[#292a2b] hover:text-[#f3f0ec] disabled:opacity-35"
            >
              <ChevronRight className="h-4 w-4" />
            </button>
            <button
              type="button"
              aria-label="Close image"
              onClick={onClose}
              className="inline-flex h-9 w-9 items-center justify-center rounded-lg text-[#b5b2af] hover:bg-[#292a2b] hover:text-[#f3f0ec]"
            >
              <X className="h-4 w-4" />
            </button>
          </div>
        </div>

        {/* NOVAV2 Split Detail Layout */}
        <div className="grid min-h-0 flex-1 grid-cols-1 overflow-y-auto lg:grid-cols-[minmax(0,1fr)_clamp(300px,28vw,360px)] lg:overflow-hidden">
          {/* Left Artwork Canvas */}
          <div className="flex min-h-[42dvh] items-center justify-center overflow-auto bg-[#101112] p-3 sm:p-5 lg:min-h-0">
            {imgFailed ? (
              <div className="flex flex-col items-center gap-2 text-center text-[#a19e9c]">
                <ImageIcon className="h-8 w-8 opacity-50" />
                <span className="text-xs">Image unavailable</span>
              </div>
            ) : (
              <img
                src={candidate.original_url}
                alt={item.prompt}
                onError={() => setImgFailed(true)}
                style={
                  zoomMode === "fit"
                    ? undefined
                    : { transform: `scale(${zoomScale})`, transformOrigin: "center center" }
                }
                className="max-h-[55dvh] w-auto object-contain transition-transform duration-150 lg:max-h-[78dvh]"
              />
            )}
          </div>

          {/* Right Clean Creative Details */}
          <div className="flex flex-col gap-4 border-t border-[#303132] p-5 sm:p-6 lg:overflow-y-auto lg:border-t-0 lg:border-l">
            <div>
              <h2 className="text-[19px] font-semibold leading-snug text-[#f3f0ec]">
                Image details
              </h2>
              <p className="mt-3 text-[13px] leading-relaxed text-[#b5b2af]">{item.prompt}</p>
              <button
                type="button"
                onClick={() => void handleCopyPrompt()}
                className="mt-2.5 inline-flex items-center gap-1.5 text-xs text-[#b5b2af] hover:text-[#f3f0ec]"
              >
                {copied ? (
                  <>
                    <Check className="h-3.5 w-3.5 text-[#b0d3bb]" /> Copied prompt
                  </>
                ) : (
                  <>
                    <Copy className="h-3.5 w-3.5" /> Copy prompt
                  </>
                )}
              </button>
            </div>

            {candidate.breakdown.matched_concepts.length > 0 && (
              <div className="border-t border-[#303132] pt-4">
                <div className="mb-2 text-[11px] font-medium uppercase tracking-wider text-[#a19e9c]">
                  Visual themes
                </div>
                <div className="flex flex-wrap gap-1.5">
                  {candidate.breakdown.matched_concepts.map((c) => (
                    <span
                      key={c}
                      className="rounded-md border border-[#3c3c3d] bg-[#202122] px-2 py-0.5 text-[11px] text-[#edab93]"
                    >
                      {formatConceptLabel(c)}
                    </span>
                  ))}
                </div>
              </div>
            )}

            <dl className="grid grid-cols-[90px_minmax(0,1fr)] gap-y-2 border-t border-[#303132] pt-4 text-[12px]">
              <dt className="text-[#a19e9c]">Match</dt>
              <dd className="font-mono text-[#f3f0ec]">{candidate.likeness_pct.toFixed(1)}%</dd>
              <dt className="text-[#a19e9c]">Render time</dt>
              <dd className="font-mono text-[#f3f0ec]">{item.latencyMs} ms</dd>
            </dl>

            {/* NOVAV2 Action Buttons */}
            <div className="mt-auto flex flex-wrap gap-2 pt-2">
              {onMoreLikeThis && (
                <button
                  type="button"
                  onClick={() => {
                    const themes = candidate.breakdown.matched_concepts
                      .slice(0, 4)
                      .map(formatConceptLabel)
                      .join(", ");
                    onMoreLikeThis(themes ? `${item.prompt}, ${themes}` : item.prompt);
                    onClose();
                  }}
                  className="nova-btn nova-btn-primary w-full !text-xs"
                >
                  <Sparkles className="h-3.5 w-3.5" /> More like this
                </button>
              )}
              <button
                type="button"
                onClick={() => {
                  onReusePrompt(item.prompt);
                  onClose();
                }}
                className="nova-btn flex-1 !text-xs"
              >
                <RefreshCw className="h-3.5 w-3.5" /> Reuse prompt
              </button>
              <button
                type="button"
                aria-pressed={isFav}
                onClick={() => onToggleFavorite(candidate.image_id)}
                className={`nova-btn flex-1 !text-xs ${isFav ? "nova-btn-pressed" : ""}`}
              >
                <Heart className={`h-3.5 w-3.5 ${isFav ? "fill-[#edab93]" : ""}`} />
                {isFav ? "Favorited" : "Favorite"}
              </button>
              <a
                href={candidate.original_url}
                download={`dreambees-image-${activeIndex + 1}.jpg`}
                target="_blank"
                rel="noreferrer"
                className="nova-btn w-full !text-xs"
              >
                <Download className="h-3.5 w-3.5" /> Save image
              </a>
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
