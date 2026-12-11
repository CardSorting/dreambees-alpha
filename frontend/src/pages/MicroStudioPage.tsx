// [LAYER: UI]
import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Link, useLocation, useNavigate, useParams, useSearchParams } from "react-router-dom";
import {
  ArrowRight,
  ArrowUp,
  Bookmark,
  ChevronRight,
  Database,
  Dices,
  ExternalLink,
  Heart,
  History,
  Image as ImageIcon,
  Keyboard,
  KeyRound,
  Layers,
  Lock,
  MessageSquare,
  MessageSquareText,
  Palette,
  PanelLeft,
  Pencil,
  Pin,
  Plus,
  RefreshCw,
  RotateCcw,
  Search,
  Settings,
  Smile,
  Sparkles,
  Square,
  Trash2,
  Unlock,
  Wand2,
  X,
} from "lucide-react";
import { microApi } from "../api/microClient";
import { byokChannelRouter } from "../byok/router";
import { ByokSettingsPanel } from "../components/ByokSettingsPanel";
import { NovaImageDialog, type LibraryImageEntry } from "../components/NovaImageDialog";
import {
  formatByokKeySource,
  formatByokStatusSummary,
  parseByokStorePath,
  type ByokOverview,
  type CompositionLayerPatch,
  type CompositionLayers,
  type CreativeIntent,
  type HybridExecutionMode,
  type HybridModelInfo,
  type LunaEscalationPolicy,
  type MicroSession,
  type MicroSessionSummary,
  type MoodCollectionItem,
  type StyleCollectionItem,
  type WeightEngineStatus,
} from "../types/micro";

const INTENT_LABELS: Record<CreativeIntent, string> = {
  new_scene: "New Scene",
  refine_composition: "Refinement",
  style_pivot: "Style Pivot",
  variation: "Variation",
  negative_constraint: "Guardrail",
  advisory: "Creative Advice",
};

const STORAGE_KEYS = {
  library: "dreambees_nova_library_v1",
  favorites: "dreambees_nova_favorites_v1",
  prompts: "dreambees_nova_prompts_v1",
  sidebarCompact: "dreambees_nova_sidebar_compact_v1",
  byokHintDismissed: "dreambees_nova_byok_hint_dismissed_v1",
} as const;

const SURPRISE_PROMPTS = [
  "anime cybernetic woman with silver hair and red glasses",
  "neon cyberpunk samurai standing in rain at night",
  "cozy lantern-lit tea house beside a misty autumn river",
  "golden hour mountain lake reflection with dramatic clouds",
  "whimsical blackboard pizza illustration in playful typography",
  "ethereal floating crystal castle above glowing clouds",
  "cinematic noir detective standing under a wet streetlamp",
  "retro synthwave sports car cruising toward a neon horizon",
];

function safeReadJson<T>(key: string, fallback: T): T {
  if (typeof window === "undefined") return fallback;
  try {
    const raw = window.localStorage.getItem(key);
    if (!raw) return fallback;
    return JSON.parse(raw) as T;
  } catch {
    return fallback;
  }
}

function safeWriteJson(key: string, value: unknown): void {
  if (typeof window === "undefined") return;
  try {
    window.localStorage.setItem(key, JSON.stringify(value));
  } catch {
    // Ignore storage quota errors
  }
}

type NovaPage = "create" | "chat" | "library" | "prompts" | "settings";

interface SavedPrompt {
  id: string;
  name: string;
  prompt: string;
  createdAt: string;
}

const DEFAULT_SAVED_PROMPTS: SavedPrompt[] = [
  {
    id: "starter-1",
    name: "Silver-haired cybernetic portrait",
    prompt: "anime cybernetic woman with silver hair and red glasses",
    createdAt: "Starter prompt",
  },
  {
    id: "starter-2",
    name: "Neon cyberpunk samurai",
    prompt: "neon cyberpunk samurai standing in rain at night",
    createdAt: "Starter prompt",
  },
  {
    id: "starter-3",
    name: "Whimsical blackboard pizza",
    prompt: "whimsical blackboard pizza illustration in playful typography",
    createdAt: "Starter prompt",
  },
  {
    id: "starter-4",
    name: "Golden hour mountain sunset",
    prompt: "cinematic mountain sunset landscape glowing golden hour",
    createdAt: "Starter prompt",
  },
];

const COUNT_OPTIONS = [1, 2] as const;

type AspectRatioOption = {
  value: string;
  label: string;
  frameW: number;
  frameH: number;
  cardAspect: string;
};

const ASPECT_RATIO_OPTIONS: AspectRatioOption[] = [
  { value: "auto", label: "Auto", frameW: 16, frameH: 14, cardAspect: "aspect-square" },
  { value: "1:1", label: "1:1", frameW: 14, frameH: 14, cardAspect: "aspect-square" },
  { value: "16:9", label: "16:9", frameW: 18, frameH: 10, cardAspect: "aspect-video" },
  { value: "9:16", label: "9:16", frameW: 10, frameH: 18, cardAspect: "aspect-[9/16]" },
  { value: "4:3", label: "4:3", frameW: 16, frameH: 12, cardAspect: "aspect-[4/3]" },
  { value: "3:4", label: "3:4", frameW: 12, frameH: 16, cardAspect: "aspect-[3/4]" },
];

function AspectRatioIcon({
  value,
  w,
  h,
}: {
  value: string;
  w: number;
  h: number;
}) {
  return (
    <svg
      width="20"
      height="20"
      viewBox="0 0 20 20"
      fill="none"
      aria-hidden="true"
      className="shrink-0"
    >
      <rect
        x={(20 - w) / 2}
        y={(20 - h) / 2}
        width={w}
        height={h}
        rx="2"
        stroke="currentColor"
        strokeWidth="1.6"
        strokeDasharray={value === "auto" ? "2.5 2" : undefined}
      />
    </svg>
  );
}

function NovaMark({ size = 32 }: { size?: number }) {
  return (
    <svg
      xmlns="http://www.w3.org/2000/svg"
      viewBox="0 0 32 32"
      width={size}
      height={size}
      className="shrink-0 rounded-[7px]"
      aria-hidden="true"
    >
      <rect width="32" height="32" rx="7" fill="#edab93" />
      <path d="M6 24V8h3.3L16 18V8h3v16h-3.3L9 14v10Z" fill="#271b16" />
      <path d="m25 6 1 3 3 1-3 1-1 3-1-3-3-1 3-1Z" fill="#271b16" />
    </svg>
  );
}

function SafeArtwork({
  src,
  alt,
  fit = "cover",
  className = "",
}: {
  src: string;
  alt: string;
  fit?: "cover" | "contain";
  className?: string;
}) {
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    setFailed(false);
  }, [src]);

  if (failed || !src) {
    return (
      <div
        className={`flex h-full w-full flex-col items-center justify-center gap-1.5 bg-[#202122] p-4 text-center text-xs text-[#a19e9c] ${className}`}
      >
        <ImageIcon className="h-5 w-5 opacity-55" />
        <span className="max-w-[180px] truncate text-[10px]">Image unavailable</span>
      </div>
    );
  }

  return (
    <img
      src={src}
      alt={alt}
      loading="lazy"
      onError={() => setFailed(true)}
      className={`h-full w-full ${fit === "cover" ? "object-cover" : "object-contain"} ${className}`}
    />
  );
}

const ROUTE_FOR_PAGE: Record<NovaPage, string> = {
  create: "/create",
  chat: "/chat",
  library: "/library",
  prompts: "/prompts",
  settings: "/settings",
};

type SettingsSection = "overview" | "image" | "text";

function pageFromPathname(pathname: string): NovaPage {
  if (pathname.startsWith("/chat")) return "chat";
  if (pathname.startsWith("/library")) return "library";
  if (pathname.startsWith("/prompts")) return "prompts";
  if (pathname.startsWith("/settings")) return "settings";
  return "create";
}

function settingsSectionFromPathname(pathname: string): SettingsSection {
  if (pathname.startsWith("/settings/byok/image")) return "image";
  if (pathname.startsWith("/settings/byok/text")) return "text";
  return "overview";
}

const SETTINGS_SECTION_META: Record<SettingsSection, { title: string; description: string }> = {
  overview: {
    title: "Settings — Dreambees Nova Studio",
    description:
      "Manage BYOK connections for image models and AI text models, plus your local workspace index.",
  },
  image: {
    title: "Image Models BYOK — Settings — Dreambees Nova Studio",
    description:
      "Connect and verify OpenAI-compatible image generation models via /api/micro/byok/image.",
  },
  text: {
    title: "AI Text Models BYOK — Settings — Dreambees Nova Studio",
    description:
      "Connect and verify AI text and reasoning models via /api/micro/byok/text.",
  },
};

const PAGE_METADATA: Record<NovaPage, { title: string; description: string }> = {
  create: {
    title: "Create — Dreambees Nova Studio",
    description: "Prompt for images by style, mood, and aspect ratio in Dreambees Nova Studio.",
  },
  chat: {
    title: "Chat — Dreambees Nova Studio",
    description: "Iteratively prompt and refine visual scenes across multi-turn conversations.",
  },
  library: {
    title: "Library — Dreambees Nova Studio",
    description: "Browse, search, and favorite your curated visual collection.",
  },
  prompts: {
    title: "Prompt sets — Dreambees Nova Studio",
    description: "Save, organize, and rerun your favorite creative image prompts.",
  },
  settings: {
    title: "Settings — Dreambees Nova Studio",
    description: "Manage your local Dreambees Nova Studio workspace and index.",
  },
};

export function MicroStudioPage() {
  const location = useLocation();
  const navigate = useNavigate();
  const { sessionId: routeSessionId } = useParams<{ sessionId?: string }>();
  const [searchParams, setSearchParams] = useSearchParams();
  const page = pageFromPathname(location.pathname);
  const settingsSection = settingsSectionFromPathname(location.pathname);
  const byokStoreRoute = parseByokStorePath(location.pathname);
  const isByokDetailSubpage =
    byokStoreRoute?.view === "provider" || byokStoreRoute?.view === "model";

  const setPage = useCallback(
    (next: NovaPage) => {
      navigate(ROUTE_FOR_PAGE[next]);
    },
    [navigate],
  );
  const [sidebarCompact, setSidebarCompact] = useState<boolean>(() =>
    safeReadJson(STORAGE_KEYS.sidebarCompact, false),
  );
  const [chatHistoryOpen, setChatHistoryOpen] = useState(false);
  const [shortcutsOpen, setShortcutsOpen] = useState(false);

  // Index status
  const [weightsStatus, setWeightsStatus] = useState<WeightEngineStatus | null>(null);
  const [rebuilding, setRebuilding] = useState(false);

  // Create composer state (hydrated from URL query params when present)
  const [createPrompt, setCreatePrompt] = useState<string>(() => searchParams.get("prompt") ?? "");
  const [resultCount, setResultCount] = useState<number>(1);
  const [aspectRatio, setAspectRatio] = useState<string>(() => {
    const r = searchParams.get("ratio");
    return r && ASPECT_RATIO_OPTIONS.some((o) => o.value === r) ? r : "auto";
  });
  const [availableStyles, setAvailableStyles] = useState<StyleCollectionItem[]>([]);
  const [selectedStyle, setSelectedStyle] = useState<StyleCollectionItem | null>(null);
  const [availableMoods, setAvailableMoods] = useState<MoodCollectionItem[]>([]);
  const [selectedMood, setSelectedMood] = useState<MoodCollectionItem | null>(null);
  const [styleMoodOpen, setStyleMoodOpen] = useState(false);
  const [styleMoodTab, setStyleMoodTab] = useState<"style" | "mood">("style");
  const [styleMoodSearch, setStyleMoodSearch] = useState("");
  const [submittingCreate, setSubmittingCreate] = useState(false);
  const [createError, setCreateError] = useState<string | null>(null);
  const [lastActivityNote, setLastActivityNote] = useState<string | null>(null);

  const createPromptRef = useRef<HTMLTextAreaElement | null>(null);
  const createAbortRef = useRef<AbortController | null>(null);
  const chatAbortRef = useRef<AbortController | null>(null);

  // Persisted gallery entries & favorites
  const [libraryItems, setLibraryItems] = useState<LibraryImageEntry[]>(() =>
    safeReadJson<LibraryImageEntry[]>(STORAGE_KEYS.library, []),
  );
  const [favorites, setFavorites] = useState<Set<string>>(
    () => new Set(safeReadJson<string[]>(STORAGE_KEYS.favorites, [])),
  );

  // Library view filters (hydrated from URL query params when present)
  const [libraryTab, setLibraryTab] = useState<"all" | "favorites">(() =>
    searchParams.get("view") === "favorites" ? "favorites" : "all",
  );
  const [librarySearch, setLibrarySearch] = useState<string>(() => searchParams.get("q") ?? "");
  const [libraryOrder, setLibraryOrder] = useState<"newest" | "likeness">("newest");

  // Chat sessions state
  const [sessions, setSessions] = useState<MicroSessionSummary[]>([]);
  const [activeSession, setActiveSession] = useState<MicroSession | null>(null);
  const [chatSearch, setChatSearch] = useState("");
  const [chatPrompt, setChatPrompt] = useState("");
  const [chatRefine, setChatRefine] = useState(true);
  const [hybridMode, setHybridMode] = useState<HybridExecutionMode>("hybrid");
  const [lunaPolicy, setLunaPolicy] = useState<LunaEscalationPolicy>("auto");
  const [hybridQuality, setHybridQuality] = useState<"low" | "medium" | "high">("medium");
  const [hybridModel, setHybridModel] = useState<HybridModelInfo | null>(null);
  const [byokOverview, setByokOverview] = useState<ByokOverview | null>(null);
  const byokDefaultsSyncedRef = useRef(false);
  const [byokHintDismissed, setByokHintDismissed] = useState<boolean>(() =>
    safeReadJson<boolean>(STORAGE_KEYS.byokHintDismissed, false),
  );
  const [editingLayersTurnId, setEditingLayersTurnId] = useState<string | null>(null);
  const [layerDraft, setLayerDraft] = useState<CompositionLayers | null>(null);
  const [submittingChat, setSubmittingChat] = useState(false);
  const [pendingChatPrompt, setPendingChatPrompt] = useState<string | null>(null);
  const [pinnedRef, setPinnedRef] = useState<{ url: string; id: string } | null>(null);
  const [lockedLayers, setLockedLayers] = useState<string[]>([]);
  const [renamingSessionId, setRenamingSessionId] = useState<string | null>(null);
  const [renameDraft, setRenameDraft] = useState("");
  const [chatError, setChatError] = useState<string | null>(null);
  const [lastFailedChatPrompt, setLastFailedChatPrompt] = useState<string | null>(null);
  const chatEndRef = useRef<HTMLDivElement | null>(null);

  // Persisted saved prompt sets
  const [savedPrompts, setSavedPrompts] = useState<SavedPrompt[]>(() =>
    safeReadJson<SavedPrompt[]>(STORAGE_KEYS.prompts, DEFAULT_SAVED_PROMPTS),
  );
  const [promptSearch, setPromptSearch] = useState("");
  const [toast, setToast] = useState<string | null>(null);

  // Shared NOVAV2 Image Details modal
  const [dialogItems, setDialogItems] = useState<LibraryImageEntry[]>([]);
  const [dialogIndex, setDialogIndex] = useState<number | null>(null);

  const showToast = useCallback((message: string) => {
    setToast(message);
    window.setTimeout(() => {
      setToast((current) => (current === message ? null : current));
    }, 3200);
  }, []);

  const refreshWeightsStatus = useCallback(async () => {
    try {
      const status = await microApi.weightsStatus();
      setWeightsStatus(status);
      return status;
    } catch {
      return null;
    }
  }, []);

  const refreshSessions = useCallback(async () => {
    try {
      const data = await microApi.listSessions();
      setSessions(data.sessions);
    } catch {
      // Non-fatal
    }
  }, []);

  const refreshStyles = useCallback(async () => {
    try {
      const data = await microApi.listStyles();
      setAvailableStyles(data.styles);
    } catch {
      // Non-fatal
    }
  }, []);

  const refreshMoods = useCallback(async () => {
    try {
      const data = await microApi.listMoods();
      setAvailableMoods(data.moods);
    } catch {
      // Non-fatal
    }
  }, []);

  const refreshHybridModel = useCallback(async () => {
    try {
      const [info, overview] = await Promise.all([
        microApi.hybridModelInfo(),
        microApi.byokOverview(),
      ]);
      setHybridModel(info);
      setByokOverview(overview);
      if (!byokDefaultsSyncedRef.current) {
        byokDefaultsSyncedRef.current = true;
        setHybridMode(info.default_mode);
        setLunaPolicy(info.default_luna_policy);
      }
    } catch {
      // Non-fatal
    }
  }, []);

  useEffect(() => {
    void refreshWeightsStatus();
    void refreshSessions();
    void refreshStyles();
    void refreshMoods();
    void refreshHybridModel();
  }, [refreshWeightsStatus, refreshSessions, refreshStyles, refreshMoods, refreshHybridModel]);

  useEffect(() => {
    if (weightsStatus?.state === "ready") {
      if (availableStyles.length === 0) void refreshStyles();
      if (availableMoods.length === 0) void refreshMoods();
    }
  }, [
    weightsStatus?.state,
    availableStyles.length,
    availableMoods.length,
    refreshStyles,
    refreshMoods,
  ]);

  // Persist user workspace state safely
  useEffect(() => {
    safeWriteJson(STORAGE_KEYS.library, libraryItems.slice(0, 120));
  }, [libraryItems]);

  useEffect(() => {
    safeWriteJson(STORAGE_KEYS.favorites, Array.from(favorites));
  }, [favorites]);

  useEffect(() => {
    safeWriteJson(STORAGE_KEYS.prompts, savedPrompts);
  }, [savedPrompts]);

  useEffect(() => {
    safeWriteJson(STORAGE_KEYS.sidebarCompact, sidebarCompact);
  }, [sidebarCompact]);

  useEffect(() => {
    safeWriteJson(STORAGE_KEYS.byokHintDismissed, byokHintDismissed);
  }, [byokHintDismissed]);

  // Hydrate style/mood selection from URL query params once collections load
  useEffect(() => {
    const styleParam = searchParams.get("style");
    if (styleParam && !selectedStyle && availableStyles.length > 0) {
      const match = availableStyles.find((s) => s.id === styleParam);
      if (match) setSelectedStyle(match);
    }
  }, [availableStyles, searchParams, selectedStyle]);

  useEffect(() => {
    const moodParam = searchParams.get("mood");
    if (moodParam && !selectedMood && availableMoods.length > 0) {
      const match = availableMoods.find((m) => m.id === moodParam);
      if (match) setSelectedMood(match);
    }
  }, [availableMoods, searchParams, selectedMood]);

  // Sync shareable URL query params for Create (?style=&mood=&ratio=) & Library (?view=&q=)
  useEffect(() => {
    if (page === "create") {
      const next = new URLSearchParams();
      if (selectedStyle) next.set("style", selectedStyle.id);
      if (selectedMood) next.set("mood", selectedMood.id);
      if (aspectRatio !== "auto") next.set("ratio", aspectRatio);
      if (next.toString() !== searchParams.toString()) {
        setSearchParams(next, { replace: true });
      }
    } else if (page === "library") {
      const next = new URLSearchParams();
      if (libraryTab === "favorites") next.set("view", "favorites");
      if (librarySearch.trim()) next.set("q", librarySearch.trim());
      if (next.toString() !== searchParams.toString()) {
        setSearchParams(next, { replace: true });
      }
    }
  }, [
    page,
    selectedStyle,
    selectedMood,
    aspectRatio,
    libraryTab,
    librarySearch,
    searchParams,
    setSearchParams,
  ]);

  // Dynamic per-route document title, meta description, and canonical link
  useEffect(() => {
    const meta =
      page === "settings" ? SETTINGS_SECTION_META[settingsSection] : PAGE_METADATA[page];
    let resolvedTitle =
      page === "chat" && activeSession?.title
        ? `${activeSession.title} — Chat — Dreambees Nova Studio`
        : meta.title;
    if (page === "settings" && byokStoreRoute?.view === "model") {
      const entry = byokChannelRouter.factory.getModelEntry(
        byokStoreRoute.channel,
        byokStoreRoute.providerId,
        byokStoreRoute.modelId,
      );
      if (entry) {
        resolvedTitle = `${entry.model.label} (${entry.preset.name}) — Dreambees Nova Studio`;
      }
    } else if (page === "settings" && byokStoreRoute?.view === "provider") {
      const mod = byokChannelRouter.factory.get(byokStoreRoute.providerId);
      resolvedTitle = `${mod.displayName} — ${
        byokStoreRoute.channel === "image" ? "Image Models Store" : "AI Text Models Store"
      } — Dreambees Nova Studio`;
    }
    document.title = resolvedTitle;

    const descEl = document.querySelector('meta[name="description"]');
    if (descEl) descEl.setAttribute("content", meta.description);

    const ogTitle = document.querySelector('meta[property="og:title"]');
    if (ogTitle) ogTitle.setAttribute("content", resolvedTitle);

    const canonicalEl = document.querySelector('link[rel="canonical"]');
    if (canonicalEl) {
      const url = `${window.location.origin}${location.pathname}${location.search}`;
      canonicalEl.setAttribute("href", url);
    }
  }, [page, settingsSection, activeSession?.title, location.pathname, location.search]);

  // Sync deep-linked /chat/:sessionId URL to active session
  useEffect(() => {
    if (page !== "chat" || !routeSessionId) return;
    if (activeSession?.session_id === routeSessionId) return;
    let cancelled = false;
    void microApi
      .getSession(routeSessionId)
      .then((full) => {
        if (!cancelled) setActiveSession(full);
      })
      .catch(() => {
        if (!cancelled) navigate("/chat", { replace: true });
      });
    return () => {
      cancelled = true;
    };
  }, [page, routeSessionId, activeSession?.session_id, navigate]);

  // Global keyboard shortcuts (Cmd/Ctrl+1..5, Cmd/Ctrl+K, Cmd/Ctrl+/, Escape)
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        setStyleMoodOpen(false);
        setShortcutsOpen(false);
        setEditingLayersTurnId(null);
        setLayerDraft(null);
        setRenamingSessionId(null);
        return;
      }
      const mod = e.metaKey || e.ctrlKey;
      if (!mod) return;
      if (e.key === "1") {
        e.preventDefault();
        setPage("create");
      } else if (e.key === "2") {
        e.preventDefault();
        setPage("chat");
      } else if (e.key === "3") {
        e.preventDefault();
        setPage("library");
      } else if (e.key === "4") {
        e.preventDefault();
        setPage("prompts");
      } else if (e.key === "5" || e.key === ",") {
        e.preventDefault();
        setPage("settings");
      } else if (e.key.toLowerCase() === "k") {
        e.preventDefault();
        setPage("create");
        window.setTimeout(() => createPromptRef.current?.focus(), 0);
      } else if (e.key === "/") {
        e.preventDefault();
        setShortcutsOpen((v) => !v);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [setPage]);

  useEffect(() => {
    if (weightsStatus?.state !== "building" && weightsStatus?.state !== "initializing") {
      return;
    }
    const id = window.setInterval(() => {
      void refreshWeightsStatus();
    }, 1500);
    return () => window.clearInterval(id);
  }, [weightsStatus?.state, refreshWeightsStatus]);

  useEffect(() => {
    chatEndRef.current?.scrollIntoView({ behavior: "smooth" });
  }, [activeSession?.turns.length, pendingChatPrompt]);

  const appendTurnToLibrary = useCallback(
    (
      promptText: string,
      latencyMs: number,
      candidatesScored: number,
      duplicatesCollapsed: number,
      createdAt: string,
      candidates: LibraryImageEntry["candidate"][],
      walkthrough: LibraryImageEntry["walkthrough"],
    ) => {
      const fresh: LibraryImageEntry[] = candidates.map((cand) => ({
        id: `${createdAt}_${cand.image_id}`,
        prompt: promptText,
        latencyMs,
        candidatesScored,
        duplicatesCollapsed,
        createdAt,
        candidate: cand,
        walkthrough,
      }));
      setLibraryItems((prev) => {
        const seen = new Set(fresh.map((f) => f.candidate.image_id));
        const kept = prev.filter((item) => !seen.has(item.candidate.image_id));
        return [...fresh, ...kept];
      });
    },
    [],
  );

  const handleCreateGenerate = async (promptOverride?: string) => {
    const clean = (promptOverride ?? createPrompt).trim();
    if (!clean) return;
    createAbortRef.current?.abort();
    const controller = new AbortController();
    createAbortRef.current = controller;

    setSubmittingCreate(true);
    setCreateError(null);
    try {
      const resp = await microApi.infer(
        {
          prompt: clean,
          limit: resultCount,
          deduplicate: true,
          diversity_lambda: 0.78,
          refine_from_session: false,
          aspect_ratio: aspectRatio === "auto" ? undefined : aspectRatio,
          style: selectedStyle?.id,
          mood: selectedMood?.id,
        },
        controller.signal,
      );
      const turn = resp.turn;
      const allCandidates = [...(turn.hero ? [turn.hero] : []), ...turn.alternatives];
      if (allCandidates.length > 0) {
        appendTurnToLibrary(
          clean,
          turn.latency_ms,
          turn.candidates_scored,
          turn.duplicates_collapsed,
          turn.created_at,
          allCandidates,
          turn.walkthrough,
        );
        setLastActivityNote(
          `Generated ${allCandidates.length} image${allCandidates.length === 1 ? "" : "s"}`,
        );
      } else {
        setCreateError("No matching image found for this prompt.");
      }
      await refreshSessions();
      void refreshWeightsStatus();
    } catch (err) {
      if (err instanceof DOMException && err.name === "AbortError") return;
      setCreateError(err instanceof Error ? err.message : "Image request failed");
    } finally {
      if (createAbortRef.current === controller) {
        setSubmittingCreate(false);
      }
    }
  };

  const handleChatSend = async (
    promptOverride?: string,
    layerPatch?: CompositionLayerPatch,
  ) => {
    const clean = (promptOverride ?? chatPrompt).trim();
    if (!clean) return;
    chatAbortRef.current?.abort();
    const controller = new AbortController();
    chatAbortRef.current = controller;

    setSubmittingChat(true);
    setPendingChatPrompt(clean);
    setChatError(null);
    setLastFailedChatPrompt(null);
    const mergedPatch: CompositionLayerPatch | undefined =
      layerPatch || pinnedRef || lockedLayers.length > 0
        ? {
            ...(layerPatch ?? {}),
            ...(pinnedRef
              ? { reference_image_url: pinnedRef.url, reference_image_id: pinnedRef.id }
              : {}),
            ...(lockedLayers.length > 0 && !layerPatch?.locked_layers
              ? { locked_layers: lockedLayers }
              : {}),
          }
        : undefined;
    try {
      const resp = await microApi.hybridCompose(
        {
          prompt: clean,
          session_id: activeSession?.session_id,
          mode: hybridMode,
          luna_policy: lunaPolicy,
          quality: hybridQuality,
          limit: resultCount,
          refine_from_session: chatRefine,
          use_reference_image: true,
          aspect_ratio: aspectRatio === "auto" ? undefined : aspectRatio,
          style: selectedStyle?.id,
          mood: selectedMood?.id,
          layers: mergedPatch,
        },
        controller.signal,
      );
      const updated = await microApi.getSession(resp.session_id);
      setActiveSession(updated);
      setEditingLayersTurnId(null);
      setLayerDraft(null);
      if (resp.turn.composition?.locked_layers) {
        setLockedLayers(resp.turn.composition.locked_layers);
      }
      navigate(`/chat/${encodeURIComponent(resp.session_id)}`, { replace: true });
      setChatPrompt("");
      const turn = resp.turn;
      const allCandidates = [...(turn.hero ? [turn.hero] : []), ...turn.alternatives];
      if (allCandidates.length > 0) {
        appendTurnToLibrary(
          turn.prompt,
          turn.latency_ms,
          turn.candidates_scored,
          turn.duplicates_collapsed,
          turn.created_at,
          allCandidates,
          turn.walkthrough,
        );
      }
      await refreshSessions();
      void refreshWeightsStatus();
      void refreshHybridModel();
    } catch (err) {
      if (err instanceof DOMException && err.name === "AbortError") return;
      setChatError(err instanceof Error ? err.message : "Request failed");
      setLastFailedChatPrompt(clean);
    } finally {
      if (chatAbortRef.current === controller) {
        setSubmittingChat(false);
        setPendingChatPrompt(null);
      }
    }
  };

  const handleStopChat = () => {
    chatAbortRef.current?.abort();
    setSubmittingChat(false);
    setPendingChatPrompt(null);
  };

  const handleToggleLockLayer = (layerKey: string) => {
    setLockedLayers((prev) =>
      prev.includes(layerKey) ? prev.filter((k) => k !== layerKey) : [...prev, layerKey],
    );
  };

  const handleRevertToTurn = async (turnId: string) => {
    if (!activeSession) return;
    try {
      const updated = await microApi.revertSession(activeSession.session_id, turnId);
      setActiveSession(updated);
      const latestComp = [...updated.turns].reverse().find((t) => t.composition)?.composition;
      setLockedLayers(latestComp?.locked_layers ?? []);
      await refreshSessions();
      showToast("Reverted chat to selected turn");
    } catch {
      showToast("Failed to revert turn");
    }
  };

  const handleRenameSession = async (sessionId: string) => {
    const clean = renameDraft.trim();
    if (!clean) {
      setRenamingSessionId(null);
      return;
    }
    try {
      const updated = await microApi.renameSession(sessionId, clean);
      if (activeSession?.session_id === sessionId) {
        setActiveSession(updated);
      }
      await refreshSessions();
      showToast("Renamed chat");
    } catch {
      showToast("Failed to rename chat");
    } finally {
      setRenamingSessionId(null);
    }
  };

  const handleNewChat = async () => {
    setChatError(null);
    try {
      const created = await microApi.createSession();
      setActiveSession(created);
      navigate(`/chat/${encodeURIComponent(created.session_id)}`);
      await refreshSessions();
    } catch (err) {
      setChatError(err instanceof Error ? err.message : "Failed to create chat");
    }
  };

  const handleSelectSession = async (sessionId: string) => {
    try {
      const full = await microApi.getSession(sessionId);
      setActiveSession(full);
      setChatHistoryOpen(false);
      navigate(`/chat/${encodeURIComponent(sessionId)}`);
    } catch {
      // Non-fatal
    }
  };

  const handleDeleteSession = async (e: React.MouseEvent, sessionId: string) => {
    e.stopPropagation();
    try {
      await microApi.deleteSession(sessionId);
      if (activeSession?.session_id === sessionId) {
        setActiveSession(null);
        navigate("/chat", { replace: true });
      }
      await refreshSessions();
    } catch {
      // Non-fatal
    }
  };

  const handleSavePrompt = () => {
    const clean = createPrompt.trim();
    if (!clean) return;
    const title = clean.length > 42 ? `${clean.slice(0, 42)}…` : clean;
    setSavedPrompts((prev) => [
      {
        id: `saved_${Date.now()}`,
        name: title,
        prompt: clean,
        createdAt: "Saved just now",
      },
      ...prev,
    ]);
    showToast("Saved prompt to Prompt sets");
  };

  const handleToggleFavorite = (imageId: string) => {
    setFavorites((prev) => {
      const next = new Set(prev);
      if (next.has(imageId)) next.delete(imageId);
      else next.add(imageId);
      return next;
    });
  };

  const handleRebuildIndex = async () => {
    setRebuilding(true);
    try {
      const status = await microApi.rebuildWeights({ sync: false });
      setWeightsStatus(status);
      showToast("Refreshing local index…");
    } catch {
      showToast("Failed to refresh index");
    } finally {
      setRebuilding(false);
    }
  };

  const openInspector = (entries: LibraryImageEntry[], index: number) => {
    setDialogItems(entries);
    setDialogIndex(index);
  };

  const filteredLibrary = useMemo(() => {
    const words = librarySearch
      .trim()
      .toLowerCase()
      .split(/\s+/)
      .filter(Boolean);

    const list = libraryItems.filter((item) => {
      if (libraryTab === "favorites" && !favorites.has(item.candidate.image_id)) {
        return false;
      }
      if (words.length > 0) {
        const hay = `${item.prompt} ${item.candidate.canonical_description}`.toLowerCase();
        if (!words.every((w) => hay.includes(w))) return false;
      }
      return true;
    });

    if (libraryOrder === "likeness") {
      return [...list].sort((a, b) => b.candidate.likeness_pct - a.candidate.likeness_pct);
    }
    return list;
  }, [libraryItems, libraryTab, favorites, librarySearch, libraryOrder]);

  const filteredSessions = useMemo(() => {
    const q = chatSearch.trim().toLowerCase();
    if (!q) return sessions;
    return sessions.filter((s) => s.title.toLowerCase().includes(q));
  }, [sessions, chatSearch]);

  const activeComposition = useMemo(() => {
    if (!activeSession || activeSession.turns.length === 0) return null;
    for (let i = activeSession.turns.length - 1; i >= 0; i -= 1) {
      const comp = activeSession.turns[i]?.composition;
      if (comp) return comp;
    }
    return null;
  }, [activeSession]);

  const filteredPrompts = useMemo(() => {
    const q = promptSearch.trim().toLowerCase();
    if (!q) return savedPrompts;
    return savedPrompts.filter(
      (p) => p.name.toLowerCase().includes(q) || p.prompt.toLowerCase().includes(q),
    );
  }, [savedPrompts, promptSearch]);

  const progressPct =
    weightsStatus && weightsStatus.shards_total > 0
      ? Math.round((weightsStatus.shards_processed / weightsStatus.shards_total) * 100)
      : 0;

  const navItems: Array<{ id: NovaPage; label: string; icon: React.ReactNode; badge?: number }> = [
    { id: "create", label: "Create", icon: <Sparkles className="h-[19px] w-[19px]" /> },
    {
      id: "chat",
      label: "Chat",
      icon: <MessageSquare className="h-[19px] w-[19px]" />,
      badge: sessions.length || undefined,
    },
    {
      id: "library",
      label: "Library",
      icon: <Layers className="h-[19px] w-[19px]" />,
      badge: libraryItems.length || undefined,
    },
    { id: "prompts", label: "Prompt sets", icon: <Bookmark className="h-[19px] w-[19px]" /> },
  ];

  return (
    <div
      className={`grid min-h-[100dvh] grid-cols-1 bg-[#171819] text-[#f3f0ec] md:h-[100dvh] md:overflow-hidden ${
        sidebarCompact
          ? "md:grid-cols-[78px_minmax(0,1fr)]"
          : "md:grid-cols-[78px_minmax(0,1fr)] lg:grid-cols-[192px_minmax(0,1fr)]"
      }`}
    >
      {/* NOVAV2 Responsive Sidebar: Mobile top bar -> Tablet 78px icon rail -> Desktop 192px labeled sidebar */}
      <aside
        className="sticky top-0 z-20 flex flex-col border-b border-[#303132] bg-[#121314] md:h-[100dvh] md:overflow-y-auto md:border-r md:border-b-0 md:px-2.5 md:pt-6 md:pb-5 lg:px-4"
        aria-label="Workspace"
      >
        {/* Brand Row (with mobile Settings shortcut) */}
        <div
          className={`flex h-14 items-center justify-between px-4 md:h-auto md:px-0 md:pb-7 ${
            sidebarCompact ? "md:justify-center" : "md:justify-center lg:justify-start lg:px-3"
          }`}
        >
          <Link
            to="/create"
            className="flex items-center gap-2.5 text-left"
          >
            <NovaMark size={30} />
            <span
              className={`text-[17px] font-semibold leading-[1.1] tracking-[-0.025em] text-[#f3f0ec] ${
                sidebarCompact ? "md:hidden" : "md:hidden lg:block"
              }`}
            >
              Dreambees
              <span className="mt-0.5 block text-[11px] font-normal tracking-[0.02em] text-[#b5b2af]">
                Nova Studio
              </span>
            </span>
          </Link>

          <Link
            to="/settings"
            aria-label="Settings"
            className={`relative inline-flex h-10 w-10 items-center justify-center rounded-lg md:hidden ${
              page === "settings" ? "bg-[#292a2b] text-[#edab93]" : "text-[#b5b2af]"
            }`}
          >
            <Settings className="h-5 w-5" />
            {(byokOverview?.image.api_key_configured || byokOverview?.text.api_key_configured) && (
              <span
                aria-hidden="true"
                className={`absolute right-2 top-2 h-2 w-2 rounded-full ${
                  byokOverview.image.verification?.status === "verified" ||
                  byokOverview.text.verification?.status === "verified"
                    ? "bg-[#b0d3bb]"
                    : byokOverview.image.verification?.status === "invalid_key" ||
                        byokOverview.image.verification?.status === "unreachable" ||
                        byokOverview.text.verification?.status === "invalid_key" ||
                        byokOverview.text.verification?.status === "unreachable"
                      ? "bg-[#ffb3b3]"
                      : "bg-[#edab93]"
                }`}
              />
            )}
          </Link>
        </div>

        {/* Main Navigation */}
        <nav
          className="flex flex-row justify-around gap-1 overflow-x-auto px-2 pb-1.5 md:flex-col md:justify-start md:gap-1.5 md:overflow-visible md:px-0 md:pb-0"
          aria-label="Main navigation"
        >
          {navItems.map((item) => {
            const active = page === item.id;
            return (
              <Link
                key={item.id}
                to={ROUTE_FOR_PAGE[item.id]}
                title={item.label}
                aria-label={item.label}
                aria-current={active ? "page" : undefined}
                className={`relative flex min-h-[50px] flex-1 flex-col items-center justify-center gap-1 rounded-lg px-2 py-1.5 text-[11px] font-medium transition md:min-h-[46px] md:flex-none md:flex-row md:gap-3 md:px-3 md:py-2.5 md:text-[14px] ${
                  sidebarCompact ? "md:justify-center" : "md:justify-center lg:justify-start"
                } ${
                  active
                    ? "bg-[#292a2b] text-[#f3f0ec]"
                    : "text-[#b5b2af] hover:bg-[#202122] hover:text-[#f3f0ec]"
                }`}
              >
                <span className={active ? "text-[#edab93]" : "text-current"}>{item.icon}</span>
                <span className={sidebarCompact ? "md:hidden" : "md:hidden lg:inline"}>
                  {item.label}
                </span>
                {item.badge !== undefined && (
                  <span
                    className={`min-w-[18px] rounded-[5px] bg-[#3c3c3d] px-1 py-0.5 text-center font-mono text-[10px] text-[#f3f0ec] ${
                      sidebarCompact
                        ? "absolute top-1 right-1"
                        : "absolute top-1 right-1 lg:static lg:ml-auto lg:min-w-[21px] lg:px-1.5 lg:text-[11px]"
                    }`}
                  >
                    {item.badge}
                  </span>
                )}
              </Link>
            );
          })}
        </nav>

        {/* Sidebar Bottom (tablet/desktop) */}
        <div className="mt-auto hidden flex-col gap-1 md:flex">
          <button
            type="button"
            onClick={() => setShortcutsOpen(true)}
            aria-label="Keyboard shortcuts"
            title="Keyboard shortcuts (⌘/)"
            className={`hidden min-h-[40px] items-center gap-3 rounded-lg px-3 py-2 text-[12px] text-[#a19e9c] transition hover:bg-[#202122] hover:text-[#f3f0ec] lg:flex ${
              sidebarCompact ? "justify-center" : "justify-start"
            }`}
          >
            <Keyboard className="h-4 w-4 shrink-0" />
            <span className={sidebarCompact ? "hidden" : "inline"}>Shortcuts</span>
            {!sidebarCompact && (
              <kbd className="ml-auto font-mono text-[11px] text-[#a19e9c]">?</kbd>
            )}
          </button>
          <button
            type="button"
            onClick={() => setSidebarCompact((c) => !c)}
            aria-label="Toggle compact sidebar"
            title={sidebarCompact ? "Expand sidebar" : "Collapse sidebar"}
            className={`hidden min-h-[40px] items-center gap-3 rounded-lg px-3 py-2 text-[12px] text-[#a19e9c] transition hover:bg-[#202122] hover:text-[#f3f0ec] lg:flex ${
              sidebarCompact ? "justify-center" : "justify-start"
            }`}
          >
            <PanelLeft className="h-4 w-4 shrink-0" />
            <span className={sidebarCompact ? "hidden" : "inline"}>Collapse</span>
          </button>
          <Link
            to="/settings"
            title={
              hybridModel?.api_key_configured
                ? "Settings · BYOK key connected"
                : "Settings · Connect your API key (optional)"
            }
            aria-label="Settings"
            aria-current={page === "settings" ? "page" : undefined}
            className={`flex min-h-[46px] items-center gap-3 rounded-lg px-3 py-2.5 text-[14px] font-medium transition ${
              sidebarCompact ? "justify-center" : "justify-center lg:justify-start"
            } ${
              page === "settings"
                ? "bg-[#292a2b] text-[#f3f0ec]"
                : "text-[#b5b2af] hover:bg-[#202122] hover:text-[#f3f0ec]"
            }`}
          >
            <span className="relative inline-flex shrink-0">
              <Settings
                className={`h-[19px] w-[19px] ${page === "settings" ? "text-[#edab93]" : ""}`}
              />
              {(byokOverview?.image.api_key_configured ||
                byokOverview?.text.api_key_configured) && (
                <span
                  aria-hidden="true"
                  className={`absolute -right-0.5 -top-0.5 h-2 w-2 rounded-full ${
                    byokOverview.image.verification?.status === "verified" ||
                    byokOverview.text.verification?.status === "verified"
                      ? "bg-[#b0d3bb]"
                      : byokOverview.image.verification?.status === "invalid_key" ||
                          byokOverview.image.verification?.status === "unreachable" ||
                          byokOverview.text.verification?.status === "invalid_key" ||
                          byokOverview.text.verification?.status === "unreachable"
                        ? "bg-[#ffb3b3]"
                        : "bg-[#edab93]"
                  }`}
                />
              )}
            </span>
            <span className={sidebarCompact ? "hidden" : "hidden lg:inline"}>Settings</span>
          </Link>
        </div>
      </aside>

      {/* Main Workspace Column */}
      <div className="flex min-h-0 min-w-0 flex-col md:h-[100dvh] md:overflow-hidden">
        {/* Main Scrollable Viewport Area */}
        <main
          className={`min-h-0 flex-1 ${
            page === "chat"
              ? "flex flex-col overflow-hidden px-4 py-4 md:px-6 lg:px-8"
              : "overflow-y-auto px-4 py-5 md:px-6 md:py-6 lg:px-8"
          }`}
        >
          {/* ==================== CREATE VIEW ==================== */}
          {page === "create" && (
            <section aria-labelledby="create-title">
              <div className="grid grid-cols-1 items-start gap-6 lg:grid-cols-[minmax(0,1fr)_clamp(300px,28vw,370px)] lg:gap-8">
                {/* Left Column: Heading + Recent Images */}
                <div className="min-w-0">
                  <div className="mb-6 flex flex-wrap items-center justify-between gap-3">
                    <div>
                      <h1
                        id="create-title"
                        className="text-[26px] font-semibold leading-[1.2] tracking-[-0.035em] text-[#f3f0ec] sm:text-[30px]"
                      >
                        Create
                      </h1>
                      <p className="mt-1.5 text-[13px] text-[#b5b2af]">
                        Give your imagination a place to begin.
                      </p>
                    </div>
                  </div>

                  {/* Compact Activity Strip */}
                  {(submittingCreate || lastActivityNote) && (
                    <div className="mb-5 flex items-center justify-between gap-3 border-b border-[#303132] pb-4 text-[12px] text-[#b5b2af]">
                      <div className="flex min-w-0 items-center gap-2.5">
                        {submittingCreate ? (
                          <>
                            <span className="inline-block h-3.5 w-3.5 animate-spin rounded-full border-2 border-[#3c3c3d] border-t-[#edab93]" />
                            <span className="truncate text-[#f3f0ec]">Generating images…</span>
                          </>
                        ) : (
                          <>
                            <span className="h-2 w-2 rounded-full bg-[#b0d3bb]" />
                            <span className="truncate">{lastActivityNote}</span>
                          </>
                        )}
                      </div>
                      {!submittingCreate && libraryItems.length > 0 && (
                        <button
                          type="button"
                          onClick={() => openInspector(libraryItems, 0)}
                          className="shrink-0 text-[12px] text-[#edab93] hover:underline"
                        >
                          View latest
                        </button>
                      )}
                    </div>
                  )}

                  {/* Recent Images Section */}
                  <div className="mb-4 flex items-center justify-between">
                    <h2 className="text-[16px] font-semibold tracking-[-0.015em] text-[#f3f0ec]">
                      Recent images
                    </h2>
                    <button
                      type="button"
                      onClick={() => setPage("library")}
                      className="inline-flex items-center gap-1.5 text-[12px] text-[#b5b2af] hover:text-[#f3f0ec]"
                    >
                      View library <ArrowRight className="h-3.5 w-3.5" />
                    </button>
                  </div>

                  {libraryItems.length === 0 && !submittingCreate ? (
                    <div className="flex min-h-[320px] flex-col items-center justify-center rounded-[12px] border border-dashed border-[#3c3c3d] p-8 text-center">
                      <Sparkles className="mb-3 h-7 w-7 text-[#edab93]" />
                      <h3 className="text-[17px] font-semibold text-[#f3f0ec]">
                        Your recent images will appear here
                      </h3>
                      <p className="mt-2 max-w-[40ch] text-[13px] leading-relaxed text-[#b5b2af]">
                        Describe any scene on the right — or pick a starter prompt below — to create
                        your first images.
                      </p>
                      <div className="mt-6 grid w-full max-w-xl grid-cols-1 gap-2.5 sm:grid-cols-2">
                        {DEFAULT_SAVED_PROMPTS.map((sp) => (
                          <button
                            key={sp.id}
                            type="button"
                            onClick={() => {
                              setCreatePrompt(sp.prompt);
                              void handleCreateGenerate(sp.prompt);
                            }}
                            className="rounded-lg border border-[#3c3c3d] bg-[#202122] px-3.5 py-3 text-left transition hover:border-[#edab93] hover:bg-[#292a2b]"
                          >
                            <div className="text-[12px] font-semibold text-[#f3f0ec]">
                              {sp.name}
                            </div>
                            <div className="mt-1 truncate text-[11px] text-[#a19e9c]">
                              {sp.prompt}
                            </div>
                          </button>
                        ))}
                      </div>
                    </div>
                  ) : (
                    <div className="nova-fluid-grid">
                      {submittingCreate &&
                        Array.from({ length: Math.min(resultCount, 6) }).map((_, skIdx) => (
                          <div key={`sk_${skIdx}`} className="animate-pulse">
                            <div
                              className={`${
                                ASPECT_RATIO_OPTIONS.find((a) => a.value === aspectRatio)
                                  ?.cardAspect ?? "aspect-square"
                              } w-full rounded-[10px] bg-[#292a2b]`}
                            />
                            <div className="mt-2.5 h-3 w-3/4 rounded bg-[#292a2b]" />
                            <div className="mt-1.5 h-2.5 w-1/3 rounded bg-[#202122]" />
                          </div>
                        ))}
                      {libraryItems.slice(0, 12).map((entry, idx) => {
                        const isFav = favorites.has(entry.candidate.image_id);
                        const activeAspectClass =
                          ASPECT_RATIO_OPTIONS.find((a) => a.value === aspectRatio)?.cardAspect ??
                          "aspect-square";
                        return (
                          <article key={entry.id} className="min-w-0">
                            <button
                              type="button"
                              onClick={() => openInspector(libraryItems, idx)}
                              className={`group relative block ${activeAspectClass} w-full cursor-zoom-in overflow-hidden rounded-[10px] bg-[#202122]`}
                            >
                              <SafeArtwork
                                src={entry.candidate.original_url}
                                alt={entry.prompt}
                                fit="cover"
                                className="transition-transform duration-200 group-hover:scale-[1.025]"
                              />
                              <span className="absolute bottom-2.5 left-2.5 rounded bg-[#151515]/90 px-2 py-1 text-[10px] text-white opacity-0 transition-opacity group-hover:opacity-100">
                                View image
                              </span>
                            </button>
                            <div className="flex items-center justify-between gap-2 py-2">
                              <div className="min-w-0">
                                <h3 className="truncate text-[12px] font-medium text-[#f3f0ec]">
                                  {entry.prompt}
                                </h3>
                                <p className="mt-0.5 truncate font-mono text-[10px] text-[#a19e9c]">
                                  {entry.candidate.likeness_pct.toFixed(1)}% match
                                </p>
                              </div>
                              <button
                                type="button"
                                aria-label="Toggle favorite"
                                aria-pressed={isFav}
                                onClick={() => handleToggleFavorite(entry.candidate.image_id)}
                                className={`inline-flex h-9 w-9 shrink-0 items-center justify-center rounded-lg transition hover:bg-[#292a2b] ${
                                  isFav ? "text-[#edab93]" : "text-[#b5b2af]"
                                }`}
                              >
                                <Heart className={`h-4 w-4 ${isFav ? "fill-[#edab93]" : ""}`} />
                              </button>
                            </div>
                          </article>
                        );
                      })}
                    </div>
                  )}
                </div>

                {/* Right Column: NOVAV2 Viewport-Fitted Sticky Composer (comes first on narrow screens) */}
                <form
                  onSubmit={(e) => {
                    e.preventDefault();
                    void handleCreateGenerate();
                  }}
                  className="order-first flex flex-col rounded-[12px] border border-[#3c3c3d] bg-[#202122] p-5 lg:sticky lg:top-0 lg:order-none lg:max-h-[calc(100dvh-48px)] lg:p-[22px]"
                >
                  <div className="min-h-0 flex-1 overflow-y-auto pr-0.5">
                    <div className="mb-4 flex items-center justify-between gap-2">
                      <h2 className="text-[15px] font-semibold text-[#f3f0ec]">
                        Describe your image
                      </h2>
                      <span className="text-[11px] text-[#a19e9c]">
                        {submittingCreate ? "Generating…" : "Ready to create"}
                      </span>
                    </div>

                    <label
                      htmlFor="create-prompt"
                      className="mb-1.5 block text-[12px] font-medium text-[#f3f0ec]"
                    >
                      Image prompt
                    </label>
                    <textarea
                      ref={createPromptRef}
                      id="create-prompt"
                      rows={5}
                      value={createPrompt}
                      onChange={(e) => setCreatePrompt(e.target.value)}
                      onKeyDown={(e) => {
                        if ((e.metaKey || e.ctrlKey) && e.key === "Enter") {
                          e.preventDefault();
                          void handleCreateGenerate();
                        }
                      }}
                      placeholder="A moonlit garden beyond a crimson doorway, painted in rich gold and ivory…"
                      className="nova-input min-h-[115px] resize-y leading-relaxed lg:min-h-[145px]"
                    />
                    <div className="mt-1.5 mb-4 flex items-center justify-between gap-2 text-[11px] text-[#a19e9c]">
                      <button
                        type="button"
                        onClick={() => {
                          const next =
                            SURPRISE_PROMPTS[Math.floor(Math.random() * SURPRISE_PROMPTS.length)];
                          setCreatePrompt(next);
                        }}
                        className="inline-flex items-center gap-1 text-[#edab93] hover:underline"
                      >
                        <Dices className="h-3.5 w-3.5" /> Surprise me
                      </button>
                      <button
                        type="button"
                        onClick={() => setCreatePrompt("")}
                        className="text-[#b5b2af] hover:text-[#f3f0ec]"
                      >
                        Clear
                      </button>
                    </div>

                    {/* Consolidated Style & Mood Picker */}
                    <div className="mb-4 space-y-3">
                      <div>
                        <span className="mb-1.5 block text-[12px] font-medium text-[#f3f0ec]">
                          Style & Mood
                        </span>
                        <div className="flex items-center gap-2">
                          <button
                            type="button"
                            onClick={() => {
                              if (availableStyles.length === 0) void refreshStyles();
                              if (availableMoods.length === 0) void refreshMoods();
                              setStyleMoodOpen(true);
                            }}
                            className={`nova-btn min-w-0 flex-1 justify-between !px-3 !text-[12px] ${
                              selectedStyle || selectedMood ? "nova-btn-pressed" : ""
                            }`}
                          >
                            <span className="flex min-w-0 items-center gap-2">
                              {selectedStyle ? (
                                <img
                                  src={selectedStyle.preview_url}
                                  alt=""
                                  className="h-6 w-6 shrink-0 rounded object-cover"
                                />
                              ) : selectedMood ? (
                                <span
                                  className="h-3 w-3 shrink-0 rounded-full"
                                  style={{ backgroundColor: selectedMood.accent_hex }}
                                />
                              ) : (
                                <Palette className="h-4 w-4 shrink-0 text-[#edab93]" />
                              )}
                              <span className="truncate">
                                {selectedStyle && selectedMood
                                  ? `${selectedStyle.label} · ${selectedMood.label}`
                                  : selectedStyle
                                    ? selectedStyle.label
                                    : selectedMood
                                      ? selectedMood.label
                                      : "Select style or mood"}
                              </span>
                            </span>
                            <ChevronRight className="h-4 w-4 shrink-0 opacity-70" />
                          </button>
                          {(selectedStyle || selectedMood) && (
                            <button
                              type="button"
                              aria-label="Clear style and mood"
                              onClick={() => {
                                setSelectedStyle(null);
                                setSelectedMood(null);
                              }}
                              className="inline-flex h-[44px] w-[40px] shrink-0 items-center justify-center rounded-lg border border-[#3c3c3d] bg-[#191a1b] text-[#b5b2af] hover:bg-[#292a2b] hover:text-[#f3f0ec]"
                            >
                              <X className="h-4 w-4" />
                            </button>
                          )}
                        </div>
                      </div>

                      {/* Visual Aspect Ratio Icon Selector */}
                      <div>
                        <span className="mb-1.5 block text-[12px] font-medium text-[#f3f0ec]">
                          Aspect ratio
                        </span>
                        <div
                          className="grid grid-cols-6 gap-1.5"
                          role="group"
                          aria-label="Aspect ratio"
                        >
                          {ASPECT_RATIO_OPTIONS.map((opt) => {
                            const active = aspectRatio === opt.value;
                            return (
                              <button
                                key={opt.value}
                                type="button"
                                aria-pressed={active}
                                onClick={() => setAspectRatio(opt.value)}
                                className={`flex flex-col items-center justify-center gap-1 rounded-lg border py-2 text-[10px] font-medium transition ${
                                  active
                                    ? "border-[#edab93] bg-[#312822] text-[#edab93]"
                                    : "border-[#3c3c3d] bg-[#191a1b] text-[#b5b2af] hover:border-[#696361] hover:text-[#f3f0ec]"
                                }`}
                              >
                                <AspectRatioIcon
                                  value={opt.value}
                                  w={opt.frameW}
                                  h={opt.frameH}
                                />
                                <span>{opt.label}</span>
                              </button>
                            );
                          })}
                        </div>
                      </div>

                      <div>
                        <span className="mb-1.5 block text-[12px] font-medium text-[#f3f0ec]">
                          Images
                        </span>
                        <div
                          className="grid grid-cols-2 gap-2"
                          role="group"
                          aria-label="Number of images"
                        >
                          {COUNT_OPTIONS.map((count) => {
                            const active = resultCount === count;
                            return (
                              <button
                                key={count}
                                type="button"
                                aria-pressed={active}
                                onClick={() => setResultCount(count)}
                                className={`flex min-h-[42px] items-center justify-center rounded-lg border font-mono text-[13px] font-semibold transition ${
                                  active
                                    ? "border-[#edab93] bg-[#312822] text-[#edab93]"
                                    : "border-[#3c3c3d] bg-[#191a1b] text-[#b5b2af] hover:border-[#696361] hover:text-[#f3f0ec]"
                                }`}
                              >
                                {count}
                              </button>
                            );
                          })}
                        </div>
                      </div>
                    </div>

                    <button
                      type="button"
                      onClick={handleSavePrompt}
                      disabled={!createPrompt.trim()}
                      className="mb-2 inline-flex min-h-[38px] items-center gap-2 text-[12px] text-[#b5b2af] hover:text-[#f3f0ec] disabled:opacity-40"
                    >
                      <Bookmark className="h-4 w-4" /> Save to prompt sets
                    </button>
                  </div>

                  {/* Always-Visible Pinned Generate Footer */}
                  <div className="mt-2 shrink-0 border-t border-[#303132] pt-3.5">
                    {createError && (
                      <p
                        role="alert"
                        className="mb-3 rounded-lg border border-[#704347] bg-[#3b2628] p-3 text-[12px] text-[#ffb3b3]"
                      >
                        {createError}
                      </p>
                    )}
                    <button
                      type="submit"
                      disabled={submittingCreate || !createPrompt.trim()}
                      className="nova-btn nova-btn-primary w-full justify-between"
                    >
                      <span className="inline-flex items-center gap-2">
                        <Sparkles className="h-4 w-4" />
                        <span>{submittingCreate ? "Generating…" : "Generate image"}</span>
                      </span>
                      <kbd className="font-mono text-[10px] opacity-70">⌘ ↵</kbd>
                    </button>
                  </div>
                </form>
              </div>
            </section>
          )}

          {/* ==================== CHAT VIEW ==================== */}
          {page === "chat" && (
            <section
              aria-labelledby="chat-title"
              className="flex h-full min-h-0 flex-1 flex-col"
            >
              <div className="mb-3 flex items-center justify-between gap-3">
                <div className="flex items-baseline gap-3">
                  <h1
                    id="chat-title"
                    className="text-[26px] font-semibold leading-[1.2] tracking-[-0.035em] text-[#f3f0ec] sm:text-[30px]"
                  >
                    Chat
                  </h1>
                  <span className="hidden text-[12px] text-[#a19e9c] sm:inline">
                    Conversational image prompting
                  </span>
                </div>
                <button
                  type="button"
                  onClick={() => setChatHistoryOpen((o) => !o)}
                  className={`nova-btn !min-h-[38px] !px-3 !text-[12px] lg:hidden ${
                    chatHistoryOpen ? "nova-btn-pressed" : ""
                  }`}
                >
                  <History className="h-3.5 w-3.5" /> History ({sessions.length})
                </button>
              </div>

              <div className="grid min-h-0 flex-1 grid-cols-1 gap-4 lg:grid-cols-[230px_minmax(0,1fr)] lg:gap-5">
                {/* Chat History Sidebar (collapsible on mobile/tablet, pinned on desktop) */}
                <aside
                  className={`${
                    chatHistoryOpen ? "flex max-h-[38dvh]" : "hidden"
                  } min-h-0 flex-col gap-2 border-b border-[#303132] pb-3 lg:flex lg:max-h-none lg:border-r lg:border-b-0 lg:pr-4 lg:pb-0`}
                >
                  <button
                    type="button"
                    onClick={() => void handleNewChat()}
                    className="nova-btn nova-btn-primary w-full"
                  >
                    <Plus className="h-4 w-4" /> New chat
                  </button>
                  <div className="relative">
                    <Search className="pointer-events-none absolute top-2.5 left-3 h-4 w-4 text-[#a19e9c]" />
                    <input
                      type="search"
                      value={chatSearch}
                      onChange={(e) => setChatSearch(e.target.value)}
                      placeholder="Search sessions…"
                      className="nova-input !min-h-[36px] !py-1.5 !pl-9 !text-[12px]"
                    />
                  </div>
                  <div className="flex-1 space-y-1 overflow-y-auto pt-1">
                    {filteredSessions.length === 0 ? (
                      <p className="px-2 py-3 text-[12px] text-[#a19e9c]">No sessions yet.</p>
                    ) : (
                      filteredSessions.map((s) => {
                        const isActive = activeSession?.session_id === s.session_id;
                        const isRenaming = renamingSessionId === s.session_id;
                        return (
                          <div
                            key={s.session_id}
                            role="button"
                            tabIndex={0}
                            onClick={() => {
                              if (!isRenaming) void handleSelectSession(s.session_id);
                            }}
                            onKeyDown={(e) => {
                              if (!isRenaming && (e.key === "Enter" || e.key === " ")) {
                                void handleSelectSession(s.session_id);
                              }
                            }}
                            className={`group flex cursor-pointer items-center justify-between gap-1.5 rounded-lg px-3 py-2 text-[13px] transition ${
                              isActive
                                ? "bg-[#2b2c2d] font-medium text-[#f3f0ec] shadow-[inset_3px_0_0_#edab93]"
                                : "text-[#b5b2af] hover:bg-[#292a2b] hover:text-[#f3f0ec]"
                            }`}
                          >
                            {isRenaming ? (
                              <input
                                type="text"
                                autoFocus
                                value={renameDraft}
                                onClick={(e) => e.stopPropagation()}
                                onChange={(e) => setRenameDraft(e.target.value)}
                                onBlur={() => void handleRenameSession(s.session_id)}
                                onKeyDown={(e) => {
                                  if (e.key === "Enter") {
                                    e.preventDefault();
                                    void handleRenameSession(s.session_id);
                                  } else if (e.key === "Escape") {
                                    setRenamingSessionId(null);
                                  }
                                }}
                                className="w-full rounded bg-[#171819] px-1.5 py-0.5 text-[12.5px] text-[#f3f0ec] outline-none ring-1 ring-[#edab93]"
                              />
                            ) : (
                              <>
                                <span className="truncate">{s.title}</span>
                                <div className="flex shrink-0 items-center gap-0.5 opacity-0 transition group-hover:opacity-100">
                                  <button
                                    type="button"
                                    aria-label="Rename session"
                                    onClick={(e) => {
                                      e.stopPropagation();
                                      setRenamingSessionId(s.session_id);
                                      setRenameDraft(s.title);
                                    }}
                                    className="rounded p-1 hover:text-[#edab93]"
                                  >
                                    <Pencil className="h-3 w-3" />
                                  </button>
                                  <button
                                    type="button"
                                    aria-label="Delete session"
                                    onClick={(e) => void handleDeleteSession(e, s.session_id)}
                                    className="rounded p-1 hover:text-[#ffb3b3]"
                                  >
                                    <Trash2 className="h-3.5 w-3.5" />
                                  </button>
                                </div>
                              </>
                            )}
                          </div>
                        );
                      })
                    )}
                  </div>
                </aside>

                {/* Chat Transcript + Bottom Composer */}
                <div className="flex min-h-0 flex-col">
                  <div className="flex-1 space-y-5 overflow-y-auto pr-1 pb-4">
                    {!activeSession || activeSession.turns.length === 0 ? (
                      <div className="flex h-full flex-col items-center justify-center py-8 text-center">
                        <NovaMark size={52} />
                        <h2 className="mt-4 text-[22px] font-semibold tracking-[-0.02em] text-[#f3f0ec]">
                          What would you like to create?
                        </h2>
                        <p className="mt-2 max-w-md text-[13px] text-[#b5b2af]">
                          Describe an image or refine an idea across turns in your local creative
                          workspace.
                        </p>
                        <div className="mt-6 grid w-full max-w-2xl grid-cols-1 gap-2.5 sm:grid-cols-2">
                          {DEFAULT_SAVED_PROMPTS.map((sp) => (
                            <button
                              key={sp.id}
                              type="button"
                              onClick={() => void handleChatSend(sp.prompt)}
                              className="rounded-[10px] border border-[#3c3c3d] bg-[#202122] p-3.5 text-left transition hover:border-[#edab93] hover:bg-[#292a2b]"
                            >
                              <div className="text-[13px] font-semibold text-[#f3f0ec]">
                                {sp.name}
                              </div>
                              <div className="mt-1 truncate text-[11px] text-[#a19e9c]">
                                {sp.prompt}
                              </div>
                            </button>
                          ))}
                        </div>
                      </div>
                    ) : (
                      activeSession.turns.map((turn) => {
                        const allCands = [...(turn.hero ? [turn.hero] : []), ...turn.alternatives];
                        const turnEntries: LibraryImageEntry[] = allCands.map((cand) => ({
                          id: `${turn.turn_id}_${cand.image_id}`,
                          prompt: turn.prompt,
                          latencyMs: turn.latency_ms,
                          candidatesScored: turn.candidates_scored,
                          duplicatesCollapsed: turn.duplicates_collapsed,
                          createdAt: turn.created_at,
                          candidate: cand,
                          walkthrough: turn.walkthrough,
                        }));

                        return (
                          <div key={turn.turn_id} className="space-y-4">
                            {/* Quiet Rounded User Bubble */}
                            <div className="flex justify-end">
                              <div className="max-w-xl rounded-[14px] border border-[#3c3c3d] bg-[#202122] px-4 py-3 text-[14px] text-[#f3f0ec]">
                                <p className="whitespace-pre-wrap leading-relaxed">{turn.prompt}</p>
                              </div>
                            </div>

                            {/* Assistant Result directly on canvas */}
                            <div className="space-y-3">
                              <div className="flex flex-wrap items-center gap-2 text-[12px] text-[#b5b2af]">
                                <NovaMark size={18} />
                                <span className="font-medium text-[#f3f0ec]">
                                  {turn.execution_backend === "gpt-image-2.6-sunburst"
                                    ? "gpt-image-2.6-sunburst"
                                    : "Dreambees Hybrid ML"}
                                </span>
                                {turn.creative_intent && (
                                  <span className="rounded-md border border-[#3c3c3d] bg-[#252627] px-2 py-0.5 text-[10.5px] font-medium text-[#edab93]">
                                    {INTENT_LABELS[turn.creative_intent] ?? turn.creative_intent}
                                  </span>
                                )}
                                {turn.escalation_reason && (
                                  <span
                                    title={turn.escalation_reason}
                                    className={`rounded-md border px-2 py-0.5 text-[10.5px] font-medium ${
                                      turn.llm_escalated
                                        ? "border-[#705347] bg-[#2f2420] text-[#f5bca8]"
                                        : "border-[#32463a] bg-[#1a241e] text-[#b0d3bb]"
                                    }`}
                                  >
                                    {turn.llm_escalated
                                      ? (turn.llm_model ?? "gpt-6-luna")
                                      : "ML Offloaded"}
                                  </span>
                                )}
                                <span className="font-mono text-[11px] text-[#a19e9c]">
                                  {turn.latency_ms}ms
                                </span>
                                {turn.cost_breakdown && (
                                  <span className="rounded-md border border-[#303132] bg-[#202122] px-2 py-0.5 font-mono text-[10.5px] text-[#b5b2af]">
                                    ${turn.cost_breakdown.total_cost_usd.toFixed(4)}
                                    {turn.cost_breakdown.text_cached_input_tokens > 0 && (
                                      <span className="ml-1.5 text-[#b0d3bb]">
                                        · {Math.round(turn.cost_breakdown.cache_hit_ratio * 100)}% cached
                                      </span>
                                    )}
                                    {!turn.cost_breakdown.executed_remote &&
                                      turn.cost_breakdown.cache_savings_usd > 0 && (
                                        <span className="ml-1.5 text-[#edab93]">
                                          · saved ${turn.cost_breakdown.cache_savings_usd.toFixed(4)}
                                        </span>
                                      )}
                                  </span>
                                )}
                              </div>

                              {/* Turn-by-Turn Composition Diff Chips */}
                              {turn.composition_diff && turn.composition_diff.length > 0 && (
                                <div className="flex flex-wrap items-center gap-1.5">
                                  {turn.composition_diff.map((d) => (
                                    <span
                                      key={`${turn.turn_id}_${d.layer}_${d.summary}`}
                                      className="rounded-md border border-[#303132] bg-[#1c1d1e] px-2 py-0.5 text-[11px] text-[#b5b2af]"
                                    >
                                      <span className="font-medium text-[#f3f0ec]">{d.layer}:</span>{" "}
                                      {d.summary}
                                    </span>
                                  ))}
                                </div>
                              )}

                              {turn.assistant_reply && (
                                <p className="max-w-2xl text-[13.5px] leading-relaxed text-[#d7d3cf]">
                                  {turn.assistant_reply}
                                </p>
                              )}

                              {turn.hero ? (
                                <div className="space-y-3">
                                  <button
                                    type="button"
                                    onClick={() => openInspector(turnEntries, 0)}
                                    className="group relative block w-full max-w-xl cursor-zoom-in overflow-hidden rounded-[12px] border border-[#303132] bg-[#101112]"
                                  >
                                    <SafeArtwork
                                      src={turn.hero.original_url}
                                      alt={turn.prompt}
                                      fit="contain"
                                      className="max-h-[min(46dvh,420px)]"
                                    />
                                  </button>

                                  {turnEntries.length > 1 && (
                                    <div className="flex flex-wrap gap-2">
                                      {turnEntries.map((entry, idx) => (
                                        <button
                                          key={entry.id}
                                          type="button"
                                          onClick={() => openInspector(turnEntries, idx)}
                                          className="relative h-16 w-16 overflow-hidden rounded-lg border border-[#3c3c3d] bg-[#202122] transition hover:border-[#edab93]"
                                        >
                                          <SafeArtwork
                                            src={entry.candidate.original_url}
                                            alt={entry.prompt}
                                            fit="cover"
                                          />
                                        </button>
                                      ))}
                                    </div>
                                  )}
                                </div>
                              ) : (
                                <p className="text-[13px] text-[#a19e9c]">
                                  No matching image found.
                                </p>
                              )}

                              {/* Interactive Composition Layers + Shard-Learned Boosts + One-Click Refinements */}
                              {turn.composition && (
                                <div className="max-w-2xl space-y-2.5 pt-1">
                                  <div className="flex flex-wrap items-center gap-1.5">
                                    <button
                                      type="button"
                                      onClick={() => {
                                        if (editingLayersTurnId === turn.turn_id) {
                                          setEditingLayersTurnId(null);
                                          setLayerDraft(null);
                                        } else {
                                          setEditingLayersTurnId(turn.turn_id);
                                          setLayerDraft({ ...turn.composition! });
                                        }
                                      }}
                                      className={`nova-btn !min-h-[30px] !px-2.5 !text-[11.5px] ${
                                        editingLayersTurnId === turn.turn_id
                                          ? "nova-btn-pressed"
                                          : ""
                                      }`}
                                    >
                                      <Layers className="h-3.5 w-3.5" />
                                      {editingLayersTurnId === turn.turn_id
                                        ? "Close layers"
                                        : "Edit layers"}
                                    </button>
                                    {turn.hero && (
                                      <button
                                        type="button"
                                        onClick={() => {
                                          setPinnedRef({
                                            url: turn.hero!.original_url,
                                            id: turn.hero!.image_id,
                                          });
                                          showToast(
                                            "Pinned reference image ($1.00/1M cached input)",
                                          );
                                        }}
                                        className={`nova-btn !min-h-[30px] !px-2.5 !text-[11.5px] ${
                                          pinnedRef?.id === turn.hero.image_id
                                            ? "nova-btn-pressed"
                                            : ""
                                        }`}
                                      >
                                        <Pin className="h-3.5 w-3.5" />
                                        {pinnedRef?.id === turn.hero.image_id
                                          ? "Pinned ref"
                                          : "Use as ref"}
                                      </button>
                                    )}
                                    <button
                                      type="button"
                                      disabled={submittingChat}
                                      onClick={() => void handleChatSend("/vary")}
                                      className="nova-btn !min-h-[30px] !px-2.5 !text-[11.5px]"
                                    >
                                      <Wand2 className="h-3.5 w-3.5" /> Vary
                                    </button>
                                    {activeSession &&
                                      activeSession.turns[activeSession.turns.length - 1]
                                        ?.turn_id !== turn.turn_id && (
                                        <button
                                          type="button"
                                          onClick={() => void handleRevertToTurn(turn.turn_id)}
                                          className="nova-btn !min-h-[30px] !px-2.5 !text-[11.5px]"
                                        >
                                          <RotateCcw className="h-3.5 w-3.5" /> Revert here
                                        </button>
                                      )}
                                  </div>

                                  {/* Shard-Trained Additive Prompt Boosts */}
                                  {turn.learned_prompt_boosts &&
                                    turn.learned_prompt_boosts.length > 0 && (
                                      <div className="flex flex-wrap items-center gap-1.5">
                                        <span className="text-[10.5px] font-medium uppercase tracking-wider text-[#a19e9c]">
                                          Shard cues:
                                        </span>
                                        {turn.learned_prompt_boosts.map((boost) => (
                                          <button
                                            key={boost}
                                            type="button"
                                            disabled={submittingChat}
                                            onClick={() =>
                                              void handleChatSend(`add ${boost}`)
                                            }
                                            className="rounded-full border border-[#3c3c3d] bg-[#1a1b1c] px-2.5 py-0.5 text-[11px] text-[#edab93] transition hover:border-[#edab93] hover:bg-[#292a2b] disabled:opacity-45"
                                          >
                                            + {boost}
                                          </button>
                                        ))}
                                      </div>
                                    )}

                                  {/* Contextual Next-Step Suggestions */}
                                  {turn.refinement_suggestions &&
                                    turn.refinement_suggestions.length > 0 && (
                                      <div className="flex flex-wrap items-center gap-1.5">
                                        {turn.refinement_suggestions.map((chip) => (
                                          <button
                                            key={chip}
                                            type="button"
                                            disabled={submittingChat}
                                            onClick={() => void handleChatSend(chip)}
                                            className="rounded-lg border border-[#303132] bg-[#202122] px-2.5 py-1 text-[11.5px] text-[#d7d3cf] transition hover:border-[#edab93] hover:text-[#f3f0ec] disabled:opacity-45"
                                          >
                                            {chip}
                                          </button>
                                        ))}
                                      </div>
                                    )}

                                  {editingLayersTurnId === turn.turn_id && layerDraft && (
                                    <div className="rounded-[12px] border border-[#3c3c3d] bg-[#202122] p-3.5">
                                      <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
                                        <label className="block">
                                          <span className="text-[11px] font-medium text-[#a19e9c]">
                                            Subject
                                          </span>
                                          <input
                                            type="text"
                                            value={layerDraft.subject}
                                            onChange={(e) =>
                                              setLayerDraft({
                                                ...layerDraft,
                                                subject: e.target.value,
                                              })
                                            }
                                            className="nova-input mt-1 !min-h-[36px] !text-[12.5px]"
                                          />
                                        </label>
                                        <label className="block">
                                          <span className="text-[11px] font-medium text-[#a19e9c]">
                                            Environment
                                          </span>
                                          <input
                                            type="text"
                                            value={layerDraft.environment}
                                            onChange={(e) =>
                                              setLayerDraft({
                                                ...layerDraft,
                                                environment: e.target.value,
                                              })
                                            }
                                            className="nova-input mt-1 !min-h-[36px] !text-[12.5px]"
                                          />
                                        </label>
                                        <label className="block">
                                          <span className="text-[11px] font-medium text-[#a19e9c]">
                                            Lighting &amp; Mood
                                          </span>
                                          <input
                                            type="text"
                                            value={layerDraft.lighting_mood}
                                            onChange={(e) =>
                                              setLayerDraft({
                                                ...layerDraft,
                                                lighting_mood: e.target.value,
                                              })
                                            }
                                            className="nova-input mt-1 !min-h-[36px] !text-[12.5px]"
                                          />
                                        </label>
                                        <label className="block">
                                          <span className="text-[11px] font-medium text-[#a19e9c]">
                                            Style &amp; Medium
                                          </span>
                                          <input
                                            type="text"
                                            value={layerDraft.style_medium}
                                            onChange={(e) =>
                                              setLayerDraft({
                                                ...layerDraft,
                                                style_medium: e.target.value,
                                              })
                                            }
                                            className="nova-input mt-1 !min-h-[36px] !text-[12.5px]"
                                          />
                                        </label>
                                        <label className="block">
                                          <span className="text-[11px] font-medium text-[#a19e9c]">
                                            Camera &amp; Framing
                                          </span>
                                          <input
                                            type="text"
                                            value={layerDraft.camera_framing}
                                            onChange={(e) =>
                                              setLayerDraft({
                                                ...layerDraft,
                                                camera_framing: e.target.value,
                                              })
                                            }
                                            className="nova-input mt-1 !min-h-[36px] !text-[12.5px]"
                                          />
                                        </label>
                                        <label className="block">
                                          <span className="text-[11px] font-medium text-[#a19e9c]">
                                            Aspect Ratio
                                          </span>
                                          <select
                                            value={layerDraft.aspect_ratio}
                                            onChange={(e) =>
                                              setLayerDraft({
                                                ...layerDraft,
                                                aspect_ratio: e.target.value,
                                              })
                                            }
                                            className="nova-input mt-1 !min-h-[36px] !text-[12.5px]"
                                          >
                                            <option value="1:1">1:1 Square</option>
                                            <option value="16:9">16:9 Wide</option>
                                            <option value="9:16">9:16 Vertical</option>
                                            <option value="4:3">4:3 Classic</option>
                                            <option value="3:4">3:4 Portrait</option>
                                          </select>
                                        </label>
                                      </div>
                                      <div className="mt-3 flex items-center justify-end gap-2">
                                        <button
                                          type="button"
                                          onClick={() => {
                                            setEditingLayersTurnId(null);
                                            setLayerDraft(null);
                                          }}
                                          className="nova-btn !min-h-[34px] !text-[12px]"
                                        >
                                          Cancel
                                        </button>
                                        <button
                                          type="button"
                                          disabled={submittingChat}
                                          onClick={() =>
                                            void handleChatSend(
                                              `Refine composition: ${layerDraft.subject}`,
                                              layerDraft,
                                            )
                                          }
                                          className="nova-btn nova-btn-primary !min-h-[34px] !text-[12px]"
                                        >
                                          <Sparkles className="h-3.5 w-3.5" /> Re-compose
                                        </button>
                                      </div>
                                    </div>
                                  )}
                                </div>
                              )}
                            </div>
                          </div>
                        );
                      })
                    )}
                    {/* Optimistic Pending Turn while Composing */}
                    {pendingChatPrompt && (
                      <div className="space-y-4">
                        <div className="flex justify-end">
                          <div className="max-w-xl rounded-[14px] border border-[#3c3c3d] bg-[#202122] px-4 py-3 text-[14px] text-[#f3f0ec]">
                            <p className="whitespace-pre-wrap leading-relaxed">
                              {pendingChatPrompt}
                            </p>
                          </div>
                        </div>
                        <div className="flex items-center gap-2.5 text-[12.5px] text-[#b5b2af]">
                          <NovaMark size={18} />
                          <span className="animate-pulse">
                            Mining shard visual knowledge &amp; composing…
                          </span>
                        </div>
                      </div>
                    )}
                    <div ref={chatEndRef} />
                  </div>

                  {/* Persistent Bottom Chat Composer */}
                  <div className="border-t border-[#303132] pt-3">
                    {chatError && (
                      <div className="mb-2 flex items-center justify-between gap-2 rounded-lg border border-[#704347] bg-[#3b2628] px-3 py-2 text-[12px] text-[#ffb3b3]">
                        <span>{chatError}</span>
                        <div className="flex shrink-0 items-center gap-1.5">
                          {lastFailedChatPrompt && (
                            <button
                              type="button"
                              onClick={() => void handleChatSend(lastFailedChatPrompt)}
                              className="rounded border border-[#8e565c] bg-[#4b3033] px-2 py-0.5 text-[11px] font-medium text-[#ffdfdf] hover:bg-[#5c3a3e]"
                            >
                              Retry
                            </button>
                          )}
                          <button
                            type="button"
                            onClick={() => {
                              setChatError(null);
                              setLastFailedChatPrompt(null);
                            }}
                            className="rounded p-0.5 hover:bg-[#523336]"
                            aria-label="Dismiss error"
                          >
                            <X className="h-3.5 w-3.5" />
                          </button>
                        </div>
                      </div>
                    )}

                    {/* Active Composition Ribbon (Live Locked Layers + Pinned Ref) */}
                    {(activeComposition || pinnedRef) && (
                      <div className="mb-2 flex flex-wrap items-center gap-1.5 rounded-[10px] border border-[#303132] bg-[#1b1c1d] px-2.5 py-1.5 text-[11px]">
                        <span className="font-medium text-[#a19e9c]">Active scene:</span>
                        {activeComposition &&
                          (
                            [
                              { key: "subject", label: "Subject", val: activeComposition.subject },
                              {
                                key: "style",
                                label: "Style",
                                val: activeComposition.style_medium,
                              },
                              {
                                key: "mood",
                                label: "Mood",
                                val: activeComposition.lighting_mood,
                              },
                            ] as const
                          ).map((item) => {
                            const locked = lockedLayers.includes(item.key);
                            return (
                              <button
                                key={item.key}
                                type="button"
                                title={
                                  locked
                                    ? `Unlock ${item.label} layer`
                                    : `Lock ${item.label} layer across turns`
                                }
                                onClick={() => handleToggleLockLayer(item.key)}
                                className={`inline-flex max-w-[180px] items-center gap-1 rounded-md border px-2 py-0.5 transition ${
                                  locked
                                    ? "border-[#edab93] bg-[#2f2420] text-[#f5bca8]"
                                    : "border-[#303132] bg-[#202122] text-[#d7d3cf] hover:border-[#3c3c3d]"
                                }`}
                              >
                                {locked ? (
                                  <Lock className="h-3 w-3 shrink-0" />
                                ) : (
                                  <Unlock className="h-3 w-3 shrink-0 opacity-50" />
                                )}
                                <span className="truncate">
                                  {item.label}: {item.val}
                                </span>
                              </button>
                            );
                          })}
                        {activeComposition && (
                          <span className="rounded-md border border-[#303132] bg-[#202122] px-2 py-0.5 font-mono text-[#b5b2af]">
                            {activeComposition.aspect_ratio}
                          </span>
                        )}
                        {pinnedRef && (
                          <span className="inline-flex items-center gap-1.5 rounded-md border border-[#edab93] bg-[#2f2420] px-2 py-0.5 text-[#f5bca8]">
                            <img
                              src={pinnedRef.url}
                              alt="Pinned reference"
                              className="h-4 w-4 rounded object-cover"
                            />
                            <span>Ref pinned</span>
                            <button
                              type="button"
                              aria-label="Detach reference"
                              onClick={() => setPinnedRef(null)}
                              className="hover:text-white"
                            >
                              <X className="h-3 w-3" />
                            </button>
                          </span>
                        )}
                      </div>
                    )}
                    {/* Non-blocking Contextual BYOK Onboarding Hint */}
                    {byokOverview &&
                      !byokOverview.image.api_key_configured &&
                      (hybridMode === "sunburst" || !byokHintDismissed) && (
                        <div className="mb-2 flex flex-wrap items-center justify-between gap-2 rounded-[10px] border border-[#3c3c3d] bg-[#1b1c1d] px-3 py-2 text-[12px] text-[#d7d3cf]">
                          <div className="flex min-w-0 items-center gap-2">
                            <KeyRound className="h-3.5 w-3.5 shrink-0 text-[#edab93]" />
                            <span className="min-w-0">
                              {hybridMode === "sunburst"
                                ? "Sunburst mode requires a connected Image BYOK key. Connect yours or switch back to Hybrid ($0.00 local ML)."
                                : "Local ML is active at $0.00. Bring your own keys for Image models or AI Text generation."}
                            </span>
                          </div>
                          <div className="flex shrink-0 flex-wrap items-center gap-1.5">
                            {hybridMode === "sunburst" && (
                              <button
                                type="button"
                                onClick={() => setHybridMode("hybrid")}
                                className="rounded-md border border-[#3c3c3d] bg-[#202122] px-2.5 py-1 text-[11.5px] font-medium text-[#d7d3cf] transition hover:bg-[#292a2b]"
                              >
                                Use Hybrid
                              </button>
                            )}
                            <Link
                              to="/settings/byok/image"
                              className="inline-flex items-center gap-1 rounded-md bg-[#edab93] px-2.5 py-1 text-[11.5px] font-semibold text-[#271b16] transition hover:bg-[#f5bca8]"
                            >
                              Image models
                              <ArrowRight className="h-3 w-3" />
                            </Link>
                            {hybridMode !== "sunburst" && (
                              <>
                                <Link
                                  to="/settings/byok/text"
                                  className="inline-flex items-center gap-1 rounded-md border border-[#3c3c3d] bg-[#202122] px-2.5 py-1 text-[11.5px] font-medium text-[#d7d3cf] transition hover:bg-[#292a2b]"
                                >
                                  Text AI
                                </Link>
                                <button
                                  type="button"
                                  aria-label="Dismiss BYOK setup hint"
                                  onClick={() => setByokHintDismissed(true)}
                                  className="rounded-md p-1 text-[#a19e9c] transition hover:bg-[#292a2b] hover:text-[#f3f0ec]"
                                >
                                  <X className="h-3.5 w-3.5" />
                                </button>
                              </>
                            )}
                          </div>
                        </div>
                      )}
                    <div className="rounded-[12px] border border-[#3c3c3d] bg-[#202122] p-2.5 focus-within:border-[#edab93]">
                      <textarea
                        rows={2}
                        value={chatPrompt}
                        onChange={(e) => setChatPrompt(e.target.value)}
                        onKeyDown={(e) => {
                          if (e.key === "Enter" && !e.shiftKey) {
                            e.preventDefault();
                            void handleChatSend();
                          }
                        }}
                        placeholder="Prompt or refine the visual scene…"
                        className="w-full resize-none bg-transparent px-2 py-1 text-[14px] text-[#f3f0ec] outline-none placeholder:text-[#a19e9c]"
                      />
                      <div className="mt-2 flex flex-wrap items-center justify-between gap-2 border-t border-[#303132] pt-2">
                        <div className="flex flex-wrap items-center gap-1.5">
                          <div
                            className="inline-flex items-center gap-1 rounded-lg border border-[#303132] bg-[#171819] p-0.5"
                            role="group"
                            aria-label="Hybrid execution mode"
                          >
                            {(
                              [
                                { id: "hybrid", label: "Hybrid" },
                                { id: "local_ml", label: "Local ML" },
                                { id: "sunburst", label: "Sunburst" },
                              ] as const
                            ).map((m) => (
                              <button
                                key={m.id}
                                type="button"
                                aria-pressed={hybridMode === m.id}
                                onClick={() => setHybridMode(m.id)}
                                className={`rounded-md px-2 py-1 text-[11px] font-medium transition ${
                                  hybridMode === m.id
                                    ? "bg-[#edab93] text-[#271b16]"
                                    : "text-[#b5b2af] hover:text-[#f3f0ec]"
                                }`}
                              >
                                {m.label}
                              </button>
                            ))}
                          </div>
                          {hybridMode !== "local_ml" && (
                            <select
                              aria-label="Sunburst output quality"
                              value={hybridQuality}
                              onChange={(e) =>
                                setHybridQuality(e.target.value as "low" | "medium" | "high")
                              }
                              className="h-[30px] rounded-lg border border-[#303132] bg-[#171819] px-2 text-[11px] text-[#d7d3cf] outline-none focus:border-[#edab93]"
                            >
                              <option value="low">Low</option>
                              <option value="medium">Medium</option>
                              <option value="high">High</option>
                            </select>
                          )}
                          <button
                            type="button"
                            title="Cycle gpt-6-luna LLM escalation policy (Auto offloads repeatable tasks to ML)"
                            onClick={() =>
                              setLunaPolicy((p) =>
                                p === "auto" ? "always" : p === "always" ? "off" : "auto",
                              )
                            }
                            className={`nova-btn !min-h-[30px] !px-2.5 !text-[11px] ${
                              lunaPolicy !== "off" ? "nova-btn-pressed" : ""
                            }`}
                          >
                            Luna:{" "}
                            {lunaPolicy === "auto"
                              ? "Auto"
                              : lunaPolicy === "always"
                                ? "Always"
                                : "Off"}
                          </button>
                          <button
                            type="button"
                            aria-pressed={chatRefine}
                            onClick={() => setChatRefine((v) => !v)}
                            className={`nova-btn !min-h-[30px] !px-2.5 !text-[11px] ${
                              chatRefine ? "nova-btn-pressed" : ""
                            }`}
                          >
                            Context: {chatRefine ? "On" : "Off"}
                          </button>
                        </div>
                        {submittingChat ? (
                          <button
                            type="button"
                            aria-label="Stop generation"
                            onClick={handleStopChat}
                            className="inline-flex h-9 w-9 items-center justify-center rounded-lg border border-[#704347] bg-[#3b2628] text-[#ffb3b3] transition hover:bg-[#523336]"
                          >
                            <Square className="h-3.5 w-3.5 fill-current" />
                          </button>
                        ) : (
                          <button
                            type="button"
                            aria-label="Send prompt"
                            disabled={!chatPrompt.trim()}
                            onClick={() => void handleChatSend()}
                            className="inline-flex h-9 w-9 items-center justify-center rounded-lg bg-[#edab93] text-[#271b16] transition hover:bg-[#f5bca8] disabled:opacity-45"
                          >
                            <ArrowUp className="h-4 w-4" />
                          </button>
                        )}
                      </div>
                    </div>
                    <div className="mt-1.5 hidden flex-wrap items-center justify-between gap-2 px-1 text-[10.5px] text-[#8d8a88] sm:flex">
                      <span>
                        Commands: <code className="text-[#b5b2af]">/style</code>{" "}
                        <code className="text-[#b5b2af]">/mood</code>{" "}
                        <code className="text-[#b5b2af]">/ratio 16:9</code>{" "}
                        <code className="text-[#b5b2af]">/vary</code>{" "}
                        <code className="text-[#b5b2af]">/lock subject</code>{" "}
                        <code className="text-[#b5b2af]">/luna</code>{" "}
                        <code className="text-[#b5b2af]">/reset</code>
                      </span>
                      <span>Enter to send · Shift+Enter for new line</span>
                    </div>
                  </div>
                </div>
              </div>
            </section>
          )}

          {/* ==================== LIBRARY VIEW ==================== */}
          {page === "library" && (
            <section aria-labelledby="library-title">
              <div className="mb-7 flex flex-wrap items-center justify-between gap-4">
                <h1
                  id="library-title"
                  className="text-[30px] font-semibold leading-[1.2] tracking-[-0.035em] text-[#f3f0ec]"
                >
                  Library
                </h1>
                <button type="button" onClick={() => setPage("create")} className="nova-btn">
                  <Plus className="h-4 w-4" /> Create image
                </button>
              </div>

              {/* Single Compact NOVAV2 Library Toolbar */}
              <div className="mb-6 flex flex-wrap items-center gap-3">
                <div className="flex items-center gap-1.5" role="group" aria-label="Library view">
                  <button
                    type="button"
                    aria-pressed={libraryTab === "all"}
                    onClick={() => setLibraryTab("all")}
                    className={`nova-btn !min-h-[40px] !text-[12px] ${
                      libraryTab === "all" ? "nova-btn-pressed" : ""
                    }`}
                  >
                    All images <span className="font-mono">{libraryItems.length}</span>
                  </button>
                  <button
                    type="button"
                    aria-pressed={libraryTab === "favorites"}
                    onClick={() => setLibraryTab("favorites")}
                    className={`nova-btn !min-h-[40px] !text-[12px] ${
                      libraryTab === "favorites" ? "nova-btn-pressed" : ""
                    }`}
                  >
                    <Heart className="h-3.5 w-3.5" /> Favorites{" "}
                    <span className="font-mono">{favorites.size}</span>
                  </button>
                </div>

                <div className="relative min-w-[200px] flex-1">
                  <Search className="pointer-events-none absolute top-3 left-3.5 h-4 w-4 text-[#a19e9c]" />
                  <input
                    type="search"
                    value={librarySearch}
                    onChange={(e) => setLibrarySearch(e.target.value)}
                    placeholder="Search prompts…"
                    className="nova-input !pl-10"
                  />
                </div>

                <button
                  type="button"
                  onClick={() =>
                    setLibraryOrder((o) => (o === "newest" ? "likeness" : "newest"))
                  }
                  className="nova-btn !min-h-[44px] !text-[12px]"
                >
                  {libraryOrder === "newest" ? "Newest first" : "Best match"}
                </button>
              </div>

              {filteredLibrary.length === 0 ? (
                <div className="flex min-h-[280px] flex-col items-center justify-center rounded-[12px] border border-dashed border-[#3c3c3d] p-8 text-center">
                  <Layers className="mb-3 h-7 w-7 text-[#a19e9c]" />
                  <h2 className="text-[17px] font-semibold text-[#f3f0ec]">No images yet</h2>
                  <p className="mt-1.5 text-[13px] text-[#b5b2af]">
                    Images you create appear here for browsing and favorites.
                  </p>
                </div>
              ) : (
                <div className="nova-library-grid">
                  {filteredLibrary.map((entry, idx) => {
                    const isFav = favorites.has(entry.candidate.image_id);
                    return (
                      <article key={entry.id} className="min-w-0">
                        <button
                          type="button"
                          onClick={() => openInspector(filteredLibrary, idx)}
                          className="group relative block aspect-square w-full cursor-zoom-in overflow-hidden rounded-[10px] bg-[#202122] p-1"
                        >
                          <SafeArtwork
                            src={entry.candidate.original_url}
                            alt={entry.prompt}
                            fit="contain"
                          />
                        </button>
                        <div className="flex items-center justify-between gap-2 py-2">
                          <div className="min-w-0">
                            <h3 className="truncate text-[12px] font-medium text-[#f3f0ec]">
                              {entry.prompt}
                            </h3>
                            <p className="truncate font-mono text-[10px] text-[#a19e9c]">
                              {entry.candidate.likeness_pct.toFixed(1)}% match
                            </p>
                          </div>
                          <button
                            type="button"
                            aria-label="Favorite"
                            onClick={() => handleToggleFavorite(entry.candidate.image_id)}
                            className={`inline-flex h-8 w-8 shrink-0 items-center justify-center rounded-lg hover:bg-[#292a2b] ${
                              isFav ? "text-[#edab93]" : "text-[#b5b2af]"
                            }`}
                          >
                            <Heart className={`h-3.5 w-3.5 ${isFav ? "fill-[#edab93]" : ""}`} />
                          </button>
                        </div>
                      </article>
                    );
                  })}
                </div>
              )}
            </section>
          )}

          {/* ==================== PROMPT SETS VIEW ==================== */}
          {page === "prompts" && (
            <section aria-labelledby="prompts-title" className="max-w-4xl">
              <div className="mb-7 flex flex-wrap items-center justify-between gap-4">
                <div>
                  <h1
                    id="prompts-title"
                    className="text-[30px] font-semibold leading-[1.2] tracking-[-0.035em] text-[#f3f0ec]"
                  >
                    Prompt sets
                  </h1>
                  <p className="mt-2 text-[13px] text-[#b5b2af]">
                    Keep a good idea. Make the next version your own.
                  </p>
                </div>
                <button type="button" onClick={() => setPage("create")} className="nova-btn">
                  <Plus className="h-4 w-4" /> Write a prompt
                </button>
              </div>

              <div className="relative mb-6">
                <Search className="pointer-events-none absolute top-3 left-3.5 h-4 w-4 text-[#a19e9c]" />
                <input
                  type="search"
                  value={promptSearch}
                  onChange={(e) => setPromptSearch(e.target.value)}
                  placeholder="Search saved prompts…"
                  className="nova-input !pl-10"
                />
              </div>

              <div className="divide-y divide-[#303132] border-t border-[#303132]">
                {filteredPrompts.map((item) => (
                  <div
                    key={item.id}
                    className="flex flex-col justify-between gap-4 py-5 sm:flex-row sm:items-center"
                  >
                    <div className="min-w-0">
                      <h2 className="text-[15px] font-semibold text-[#f3f0ec]">{item.name}</h2>
                      <p className="mt-1.5 text-[13px] leading-relaxed text-[#b5b2af]">
                        {item.prompt}
                      </p>
                      <span className="mt-1 block text-[11px] text-[#a19e9c]">
                        {item.createdAt}
                      </span>
                    </div>
                    <div className="flex shrink-0 items-center gap-2">
                      <button
                        type="button"
                        onClick={() => {
                          setCreatePrompt(item.prompt);
                          setPage("create");
                          void handleCreateGenerate(item.prompt);
                        }}
                        className="nova-btn nova-btn-primary !min-h-[38px] !text-[12px]"
                      >
                        Run in Create
                      </button>
                      <button
                        type="button"
                        aria-label="Delete prompt"
                        onClick={() =>
                          setSavedPrompts((prev) => prev.filter((p) => p.id !== item.id))
                        }
                        className="inline-flex h-9 w-9 items-center justify-center rounded-lg text-[#b5b2af] hover:bg-[#292a2b] hover:text-[#ffb3b3]"
                      >
                        <Trash2 className="h-4 w-4" />
                      </button>
                    </div>
                  </div>
                ))}
              </div>
            </section>
          )}

          {/* ==================== SETTINGS VIEW (/settings, /settings/byok/{image|text}[/:providerId[/*]]) ==================== */}
          {page === "settings" && (
            <section
              aria-labelledby={isByokDetailSubpage ? undefined : "settings-title"}
              aria-label={isByokDetailSubpage ? "BYOK Model Store" : undefined}
              className={`${settingsSection === "overview" ? "max-w-[920px]" : "max-w-[1080px]"} pb-12`}
            >
              {!isByokDetailSubpage && (
                <div className="mb-5">
                  <h1
                    id="settings-title"
                    className="text-[30px] font-semibold leading-[1.2] tracking-[-0.03em] text-[#f3f0ec]"
                  >
                    {settingsSection === "image"
                      ? "Image Models Store"
                      : settingsSection === "text"
                        ? "AI Text Models Store"
                        : "Settings"}
                  </h1>
                  <p className="mt-1.5 max-w-[66ch] text-[13.5px] leading-[1.55] text-[#b5b2af]">
                    {settingsSection === "image"
                      ? "Explore curated image models and provider labs, read prompting playbooks and studio experience notes, and connect your own key."
                      : settingsSection === "text"
                        ? "Explore curated AI text and reasoning models for Luna art direction, read studio experience notes, and connect your own key."
                        : "Configure independent BYOK keys for image models and AI text models, and manage your local Dreambees Nova workspace."}
                  </p>
                </div>
              )}

              {/* Dedicated Settings Route Navigation */}
              <nav
                aria-label="Settings sections"
                className="mb-6 flex flex-wrap items-center gap-1.5 border-b border-[#303132] pb-3.5"
              >
                {(
                  [
                    {
                      id: "overview",
                      to: "/settings",
                      label: "Overview",
                      connected: false,
                      verified: false,
                    },
                    {
                      id: "image",
                      to: "/settings/byok/image",
                      label: "Image Models",
                      connected: Boolean(byokOverview?.image.api_key_configured),
                      verified: byokOverview?.image.verification.status === "verified",
                    },
                    {
                      id: "text",
                      to: "/settings/byok/text",
                      label: "AI Text Models",
                      connected: Boolean(byokOverview?.text.api_key_configured),
                      verified: byokOverview?.text.verification.status === "verified",
                    },
                  ] as const
                ).map((item) => {
                  const active = settingsSection === item.id;
                  return (
                    <Link
                      key={item.id}
                      to={item.to}
                      aria-current={active ? "page" : undefined}
                      className={`inline-flex min-h-[38px] items-center gap-2 rounded-[8px] border px-3.5 py-1.5 text-[13px] font-medium transition ${
                        active
                          ? "border-[#edab93] bg-[#2a211d] text-[#f3f0ec]"
                          : "border-transparent text-[#b5b2af] hover:bg-[#202122] hover:text-[#f3f0ec]"
                      }`}
                    >
                      {item.id === "image" && (
                        <ImageIcon
                          className={`h-3.5 w-3.5 ${active ? "text-[#edab93]" : "text-[#a19e9c]"}`}
                        />
                      )}
                      {item.id === "text" && (
                        <MessageSquareText
                          className={`h-3.5 w-3.5 ${active ? "text-[#edab93]" : "text-[#a19e9c]"}`}
                        />
                      )}
                      <span>{item.label}</span>
                      {item.connected && (
                        <span
                          aria-hidden="true"
                          className={`h-1.5 w-1.5 rounded-full ${
                            item.verified ? "bg-[#b0d3bb]" : "bg-[#edab93]"
                          }`}
                        />
                      )}
                    </Link>
                  );
                })}
              </nav>

              {/* Dedicated Image Models BYOK Route */}
              {settingsSection === "image" && (
                <ByokSettingsPanel
                  channel="image"
                  channelInfo={byokOverview?.image ?? null}
                  onChannelInfoChange={(updated) => {
                    setByokOverview((prev) =>
                      prev
                        ? {
                            ...prev,
                            image: updated,
                            capabilities: {
                              ...prev.capabilities,
                              image_generation_ready: updated.api_key_configured,
                            },
                          }
                        : prev,
                    );
                    void refreshHybridModel();
                  }}
                  onToast={showToast}
                />
              )}

              {/* Dedicated AI Text Models BYOK Route */}
              {settingsSection === "text" && (
                <ByokSettingsPanel
                  channel="text"
                  channelInfo={byokOverview?.text ?? null}
                  onChannelInfoChange={(updated) => {
                    setByokOverview((prev) =>
                      prev
                        ? {
                            ...prev,
                            text: updated,
                            capabilities: {
                              ...prev.capabilities,
                              luna_director_ready: updated.api_key_configured,
                              semantic_vision_ready: updated.api_key_configured,
                            },
                          }
                        : prev,
                    );
                    void refreshHybridModel();
                  }}
                  onToast={showToast}
                />
              )}

              {/* Settings Overview Route (/settings) */}
              {settingsSection === "overview" && (
                <>
                  <section aria-labelledby="byok-directory-heading" className="py-2">
                    <div className="mb-4">
                      <h2
                        id="byok-directory-heading"
                        className="flex items-center gap-2 text-[17px] font-semibold tracking-[-0.02em] text-[#f3f0ec]"
                      >
                        <KeyRound className="h-4 w-4 text-[#edab93]" />
                        Bring Your Own Key (BYOK)
                      </h2>
                      <p className="mt-1 max-w-[64ch] text-[13px] leading-[1.55] text-[#b5b2af]">
                        Image generation and AI text models use separate URL schemas and independent
                        keys, so you can pair any image provider with any text AI provider.
                      </p>
                    </div>

                    <div className="divide-y divide-[#303132] rounded-[12px] border border-[#3c3c3d] bg-[#202122]">
                      {(
                        [
                          {
                            channel: "image" as const,
                            title: "Image Models BYOK",
                            subtitle:
                              "12 providers: OpenAI Sunburst / GPT Image 2, Google Nano Banana 3, BFL FLUX 3, fal.ai, Replicate, Ideogram v3, Stability AI, xAI, Together, OpenRouter, or LiteLLM.",
                            route: "/settings/byok/image",
                            apiSchema: "/api/micro/byok/image",
                            browseLabel: "Image model directory",
                            browseUrl:
                              byokOverview?.image.presets.find(
                                (p) => p.id === byokOverview.image.provider_id,
                              )?.models_url ??
                              "https://platform.openai.com/docs/guides/image-generation",
                            info: byokOverview?.image ?? null,
                          },
                          {
                            channel: "text" as const,
                            title: "AI Text Models BYOK",
                            subtitle:
                              "14 providers: OpenAI GPT-6, Anthropic Claude 5.5, Google Gemini 4, DeepSeek V4, Mistral 4, Cohere Command A, Cerebras, Fireworks AI, OpenRouter, Groq, xAI, Together, or Ollama.",
                            route: "/settings/byok/text",
                            apiSchema: "/api/micro/byok/text",
                            browseLabel: "Text model directory",
                            browseUrl:
                              byokOverview?.text.presets.find(
                                (p) => p.id === byokOverview.text.provider_id,
                              )?.models_url ?? "https://platform.openai.com/docs/models",
                            info: byokOverview?.text ?? null,
                          },
                        ] as const
                      ).map((row) => {
                        const status = formatByokStatusSummary(
                          Boolean(row.info?.api_key_configured),
                          row.info?.verification.status,
                        );
                        const pillClass =
                          status.tone === "success"
                            ? "border-[#3c5945] bg-[#1b2b20] text-[#b0d3bb]"
                            : status.tone === "danger"
                              ? "border-[#6e3f43] bg-[#2c1b1d] text-[#ffb3b3]"
                              : status.tone === "accent"
                                ? "border-[#5d4338] bg-[#2a201b] text-[#edab93]"
                                : "border-[#3c3c3d] bg-[#171819] text-[#b5b2af]";

                        return (
                          <div
                            key={row.channel}
                            className="flex flex-col justify-between gap-4 p-5 sm:flex-row sm:items-center"
                          >
                            <div className="min-w-0 space-y-1.5">
                              <div className="flex flex-wrap items-center gap-2">
                                {row.channel === "image" ? (
                                  <ImageIcon className="h-4 w-4 text-[#edab93]" />
                                ) : (
                                  <MessageSquareText className="h-4 w-4 text-[#edab93]" />
                                )}
                                <h3 className="text-[15px] font-semibold text-[#f3f0ec]">
                                  {row.title}
                                </h3>
                                <span
                                  className={`inline-flex items-center gap-1.5 rounded-full border px-2.5 py-0.5 text-[11px] font-medium ${pillClass}`}
                                >
                                  {status.label}
                                </span>
                              </div>
                              <p className="max-w-[58ch] text-[12.5px] leading-[1.5] text-[#b5b2af]">
                                {row.subtitle}
                              </p>
                              <div className="flex flex-wrap items-center gap-1.5 pt-1">
                                {(row.info?.presets ?? byokChannelRouter.fallbackPresets(row.channel))
                                  .slice(0, 7)
                                  .map((preset) => {
                                    const guide = byokChannelRouter.factory.getGuide(
                                      preset.id,
                                      row.channel,
                                    );
                                    return (
                                      <span
                                        key={preset.id}
                                        title={`${preset.name} — ${guide.bestFor}`}
                                        style={{
                                          backgroundColor: guide.accent.bg,
                                          borderColor: guide.accent.border,
                                          color: guide.accent.text,
                                        }}
                                        className="inline-flex h-6 items-center gap-1 rounded-[6px] border px-1.5 font-mono text-[10px] font-semibold"
                                      >
                                        {guide.monogram}
                                      </span>
                                    );
                                  })}
                                <span className="pl-1 text-[11px] text-[#8d8a88]">
                                  +
                                  {Math.max(
                                    0,
                                    (
                                      row.info?.presets ??
                                      byokChannelRouter.fallbackPresets(row.channel)
                                    ).length - 7,
                                  )}{" "}
                                  more
                                </span>
                              </div>
                              <div className="flex flex-wrap items-center gap-x-3 gap-y-1 pt-0.5 text-[11.5px] text-[#a19e9c]">
                                <code className="rounded-[5px] border border-[#303132] bg-[#171819] px-1.5 py-0.5 font-mono text-[11px] text-[#d7d3cf]">
                                  {row.apiSchema}
                                </code>
                                {row.info?.api_key_configured ? (
                                  <>
                                    <span className="font-mono text-[#edab93]">
                                      {row.info.key_hint}
                                    </span>
                                    <span>{formatByokKeySource(row.info.key_source)}</span>
                                    <span className="font-mono text-[#d7d3cf]">
                                      {row.info.model}
                                    </span>
                                  </>
                                ) : (
                                  <span>Not connected · Local ML fallback active</span>
                                )}
                              </div>
                            </div>

                            <div className="flex shrink-0 flex-wrap items-center gap-2">
                              <a
                                href={row.browseUrl}
                                target="_blank"
                                rel="noopener noreferrer"
                                className="nova-btn !min-h-[38px] !px-3 !text-[12px]"
                              >
                                {row.browseLabel}
                                <ExternalLink className="h-3.5 w-3.5" />
                              </a>
                              <Link
                                to={row.route}
                                className={`nova-btn !min-h-[38px] !px-3.5 !text-[12px] ${
                                  row.info?.api_key_configured ? "" : "nova-btn-primary"
                                }`}
                              >
                                {row.info?.api_key_configured ? "Manage" : "Configure"}
                                <ArrowRight className="h-3.5 w-3.5" />
                              </Link>
                            </div>
                          </div>
                        );
                      })}
                    </div>
                  </section>

                  {/* Local Workspace Index Section */}
                  <section className="mt-7 border-t border-[#303132] py-7">
                    <div className="flex flex-wrap items-start justify-between gap-4">
                      <div className="max-w-[60ch]">
                        <h2 className="flex items-center gap-2 text-[17px] font-semibold tracking-[-0.02em] text-[#f3f0ec]">
                          <Database className="h-4 w-4 text-[#edab93]" />
                          Local Workspace Index
                        </h2>
                        <p className="mt-1 text-[13px] leading-[1.55] text-[#b5b2af]">
                          Powers instant zero-cost Traditional ML retrieval and creative grounding
                          from your local sharded corpus.
                        </p>
                      </div>
                      <span className="rounded-full border border-[#3c3c3d] bg-[#202122] px-2.5 py-1 font-mono text-[11px] uppercase text-[#f3f0ec]">
                        {weightsStatus?.state ?? "loading"}
                      </span>
                    </div>

                    {weightsStatus && (
                      <div className="mt-4 grid grid-cols-2 gap-3 sm:grid-cols-4">
                        <div>
                          <div className="text-[11px] text-[#a19e9c]">Indexed assets</div>
                          <div className="mt-0.5 font-mono text-[14px] font-semibold tabular-nums text-[#f3f0ec]">
                            {weightsStatus.stats.total_docs.toLocaleString()}
                          </div>
                        </div>
                        <div>
                          <div className="text-[11px] text-[#a19e9c]">Shards loaded</div>
                          <div className="mt-0.5 font-mono text-[14px] font-semibold tabular-nums text-[#f3f0ec]">
                            {weightsStatus.stats.total_shards_loaded.toLocaleString()}
                          </div>
                        </div>
                        <div>
                          <div className="text-[11px] text-[#a19e9c]">Vocabulary terms</div>
                          <div className="mt-0.5 font-mono text-[14px] font-semibold tabular-nums text-[#f3f0ec]">
                            {weightsStatus.stats.vocab_size.toLocaleString()}
                          </div>
                        </div>
                        <div>
                          <div className="text-[11px] text-[#a19e9c]">Weight cache</div>
                          <div className="mt-0.5 text-[13px] font-medium text-[#f3f0ec]">
                            {weightsStatus.cache_available ? "Warm on disk" : "In memory"}
                          </div>
                        </div>
                      </div>
                    )}

                    <div className="mt-4">
                      <button
                        type="button"
                        onClick={() => void handleRebuildIndex()}
                        disabled={rebuilding || weightsStatus?.state === "building"}
                        className="nova-btn"
                      >
                        <RefreshCw
                          className={`h-4 w-4 ${
                            rebuilding || weightsStatus?.state === "building" ? "animate-spin" : ""
                          }`}
                        />
                        {weightsStatus?.state === "building"
                          ? `Indexing (${progressPct}%)…`
                          : "Refresh index"}
                      </button>
                    </div>
                  </section>
                </>
              )}
            </section>
          )}
        </main>
      </div>

      {/* Shared NOVAV2 Image Details Modal */}
      <NovaImageDialog
        items={dialogItems}
        activeIndex={dialogIndex}
        favorites={favorites}
        onClose={() => setDialogIndex(null)}
        onNavigate={(next) => setDialogIndex(next)}
        onToggleFavorite={handleToggleFavorite}
        onReusePrompt={(reused) => {
          setCreatePrompt(reused);
          setPage("create");
        }}
        onMoreLikeThis={(promptWithThemes) => {
          setCreatePrompt(promptWithThemes);
          setPage("create");
          void handleCreateGenerate(promptWithThemes);
        }}
      />

      {/* Unified Style & Mood Collection Picker Modal */}
      {styleMoodOpen && (
        <div
          className="fixed inset-0 z-50 flex items-center justify-center bg-[#08090b]/85 p-3 backdrop-blur-[3px] sm:p-6"
          role="dialog"
          aria-modal="true"
          aria-label="Select style and mood"
          onClick={() => setStyleMoodOpen(false)}
        >
          <div
            className="flex max-h-[88dvh] w-full max-w-[840px] flex-col overflow-hidden rounded-[14px] border border-[#3c3c3d] bg-[#171819] text-[#f3f0ec] shadow-[0_24px_80px_rgba(0,0,0,0.65)]"
            onClick={(e) => e.stopPropagation()}
          >
            {/* Header + Segmented Tabs + Quick Search */}
            <div className="flex flex-wrap items-center justify-between gap-3 border-b border-[#303132] px-5 py-3.5">
              <div className="flex items-center gap-2" role="tablist" aria-label="Filter category">
                <button
                  type="button"
                  role="tab"
                  aria-selected={styleMoodTab === "style"}
                  onClick={() => {
                    setStyleMoodTab("style");
                    setStyleMoodSearch("");
                  }}
                  className={`nova-btn !min-h-[38px] !px-3.5 !text-[12px] ${
                    styleMoodTab === "style" ? "nova-btn-pressed" : ""
                  }`}
                >
                  <Palette className="h-3.5 w-3.5" /> Style
                  {selectedStyle && (
                    <span className="h-1.5 w-1.5 rounded-full bg-[#edab93]" />
                  )}
                </button>
                <button
                  type="button"
                  role="tab"
                  aria-selected={styleMoodTab === "mood"}
                  onClick={() => {
                    if (availableMoods.length === 0) void refreshMoods();
                    setStyleMoodTab("mood");
                    setStyleMoodSearch("");
                  }}
                  className={`nova-btn !min-h-[38px] !px-3.5 !text-[12px] ${
                    styleMoodTab === "mood" ? "nova-btn-pressed" : ""
                  }`}
                >
                  <Smile className="h-3.5 w-3.5" /> Mood / Vibe
                  {selectedMood && (
                    <span
                      className="h-2 w-2 rounded-full"
                      style={{ backgroundColor: selectedMood.accent_hex }}
                    />
                  )}
                </button>
              </div>

              <div className="flex min-w-0 flex-1 items-center justify-end gap-2">
                <div className="relative max-w-[220px] flex-1">
                  <Search className="pointer-events-none absolute top-2.5 left-3 h-3.5 w-3.5 text-[#a19e9c]" />
                  <input
                    type="search"
                    value={styleMoodSearch}
                    onChange={(e) => setStyleMoodSearch(e.target.value)}
                    placeholder={
                      styleMoodTab === "style" ? "Filter styles…" : "Filter moods…"
                    }
                    className="nova-input !min-h-[36px] !py-1.5 !pl-8 !text-[12px]"
                  />
                </div>
                <button
                  type="button"
                  onClick={() => setStyleMoodOpen(false)}
                  className="nova-btn nova-btn-primary !min-h-[36px] !px-3.5 !text-[12px]"
                >
                  Done
                </button>
                <button
                  type="button"
                  aria-label="Close style and mood picker"
                  onClick={() => setStyleMoodOpen(false)}
                  className="inline-flex h-9 w-9 items-center justify-center rounded-lg text-[#b5b2af] hover:bg-[#292a2b] hover:text-[#f3f0ec]"
                >
                  <X className="h-4 w-4" />
                </button>
              </div>
            </div>

            {/* Active Selection Summary Strip */}
            {(selectedStyle || selectedMood) && (
              <div className="flex flex-wrap items-center gap-2 border-b border-[#303132] bg-[#121314] px-5 py-2 text-[11px]">
                <span className="text-[#a19e9c]">Active:</span>
                {selectedStyle && (
                  <span className="inline-flex items-center gap-1.5 rounded-md border border-[#3c3c3d] bg-[#202122] px-2 py-0.5 text-[#f3f0ec]">
                    {selectedStyle.label}
                    <button
                      type="button"
                      aria-label="Remove style"
                      onClick={() => setSelectedStyle(null)}
                      className="text-[#a19e9c] hover:text-[#f3f0ec]"
                    >
                      <X className="h-3 w-3" />
                    </button>
                  </span>
                )}
                {selectedMood && (
                  <span className="inline-flex items-center gap-1.5 rounded-md border border-[#3c3c3d] bg-[#202122] px-2 py-0.5 text-[#f3f0ec]">
                    <span
                      className="h-2 w-2 rounded-full"
                      style={{ backgroundColor: selectedMood.accent_hex }}
                    />
                    {selectedMood.label}
                    <button
                      type="button"
                      aria-label="Remove mood"
                      onClick={() => setSelectedMood(null)}
                      className="text-[#a19e9c] hover:text-[#f3f0ec]"
                    >
                      <X className="h-3 w-3" />
                    </button>
                  </span>
                )}
              </div>
            )}

            <div className="flex-1 overflow-y-auto p-5">
              {styleMoodTab === "style" ? (
                availableStyles.length === 0 ? (
                  <div className="flex min-h-[200px] flex-col items-center justify-center text-center text-[13px] text-[#b5b2af]">
                    <Palette className="mb-2 h-6 w-6 text-[#edab93]" />
                    <p>Loading visual styles…</p>
                  </div>
                ) : (
                  <div className="grid grid-cols-2 gap-3.5 sm:grid-cols-3 md:grid-cols-4">
                    <button
                      type="button"
                      onClick={() => setSelectedStyle(null)}
                      className={`group flex flex-col overflow-hidden rounded-[10px] border text-left transition ${
                        selectedStyle === null
                          ? "border-[#edab93] ring-1 ring-[#edab93]"
                          : "border-[#3c3c3d] hover:border-[#696361]"
                      } bg-[#202122]`}
                    >
                      <div className="flex aspect-[4/3] w-full items-center justify-center bg-[#191a1b]">
                        <Sparkles className="h-6 w-6 text-[#edab93]" />
                      </div>
                      <div className="px-3 py-2.5">
                        <div className="text-[12px] font-semibold text-[#f3f0ec]">Any style</div>
                        <div className="text-[10px] text-[#a19e9c]">Match prompt directly</div>
                      </div>
                    </button>

                    {availableStyles
                      .filter((style) =>
                        style.label
                          .toLowerCase()
                          .includes(styleMoodSearch.trim().toLowerCase()),
                      )
                      .map((style) => {
                      const active = selectedStyle?.id === style.id;
                      return (
                        <button
                          key={style.id}
                          type="button"
                          onClick={() => setSelectedStyle(active ? null : style)}
                          className={`group flex flex-col overflow-hidden rounded-[10px] border text-left transition ${
                            active
                              ? "border-[#edab93] ring-1 ring-[#edab93]"
                              : "border-[#3c3c3d] hover:border-[#696361]"
                          } bg-[#202122]`}
                        >
                          <div className="aspect-[4/3] w-full overflow-hidden bg-[#101112]">
                            <SafeArtwork
                              src={style.preview_url}
                              alt={style.label}
                              fit="cover"
                              className="transition-transform duration-200 group-hover:scale-105"
                            />
                          </div>
                          <div className="px-3 py-2.5">
                            <div className="truncate text-[12px] font-semibold text-[#f3f0ec]">
                              {style.label}
                            </div>
                          </div>
                        </button>
                      );
                    })}
                  </div>
                )
              ) : availableMoods.length === 0 ? (
                <div className="flex min-h-[200px] flex-col items-center justify-center text-center text-[13px] text-[#b5b2af]">
                  <Smile className="mb-2 h-6 w-6 text-[#edab93]" />
                  <p>Loading moods & vibes…</p>
                </div>
              ) : (
                <div className="grid grid-cols-2 gap-3.5 sm:grid-cols-3 md:grid-cols-4">
                  <button
                    type="button"
                    onClick={() => setSelectedMood(null)}
                    className={`group flex flex-col overflow-hidden rounded-[10px] border text-left transition ${
                      selectedMood === null
                        ? "border-[#edab93] ring-1 ring-[#edab93]"
                        : "border-[#3c3c3d] hover:border-[#696361]"
                    } bg-[#202122]`}
                  >
                    <div className="flex aspect-[4/3] w-full items-center justify-center bg-[#191a1b]">
                      <Sparkles className="h-6 w-6 text-[#edab93]" />
                    </div>
                    <div className="px-3 py-2.5">
                      <div className="text-[12px] font-semibold text-[#f3f0ec]">Any mood</div>
                      <div className="text-[10px] text-[#a19e9c]">Natural tone</div>
                    </div>
                  </button>

                  {availableMoods
                    .filter((mood) =>
                      `${mood.label} ${mood.tagline}`
                        .toLowerCase()
                        .includes(styleMoodSearch.trim().toLowerCase()),
                    )
                    .map((mood) => {
                    const active = selectedMood?.id === mood.id;
                    return (
                      <button
                        key={mood.id}
                        type="button"
                        onClick={() => setSelectedMood(active ? null : mood)}
                        className={`group flex flex-col overflow-hidden rounded-[10px] border text-left transition ${
                          active
                            ? "border-[#edab93] ring-1 ring-[#edab93]"
                            : "border-[#3c3c3d] hover:border-[#696361]"
                        } bg-[#202122]`}
                      >
                        <div className="relative aspect-[4/3] w-full overflow-hidden bg-[#101112]">
                          <SafeArtwork
                            src={mood.preview_url}
                            alt={mood.label}
                            fit="cover"
                            className="transition-transform duration-200 group-hover:scale-105"
                          />
                          <span
                            className="absolute top-2 left-2 h-2.5 w-2.5 rounded-full ring-2 ring-black/60"
                            style={{ backgroundColor: mood.accent_hex }}
                          />
                        </div>
                        <div className="px-3 py-2.5">
                          <div className="truncate text-[12px] font-semibold text-[#f3f0ec]">
                            {mood.label}
                          </div>
                          <div className="truncate text-[10px] text-[#a19e9c]">{mood.tagline}</div>
                        </div>
                      </button>
                    );
                  })}
                </div>
              )}
            </div>
          </div>
        </div>
      )}

      {/* NOVAV2 Keyboard Shortcuts Modal */}
      {shortcutsOpen && (
        <div
          className="fixed inset-0 z-50 flex items-center justify-center bg-[#08090b]/85 p-4 backdrop-blur-[3px]"
          role="dialog"
          aria-modal="true"
          aria-label="Keyboard shortcuts"
          onClick={() => setShortcutsOpen(false)}
        >
          <div
            className="w-full max-w-[540px] rounded-[14px] border border-[#3c3c3d] bg-[#171819] p-6 text-[#f3f0ec] shadow-[0_24px_80px_rgba(0,0,0,0.65)]"
            onClick={(e) => e.stopPropagation()}
          >
            <div className="mb-3 flex items-center justify-between">
              <h2 className="text-[19px] font-semibold">Keyboard shortcuts</h2>
              <button
                type="button"
                aria-label="Close shortcuts"
                onClick={() => setShortcutsOpen(false)}
                className="inline-flex h-9 w-9 items-center justify-center rounded-lg text-[#b5b2af] hover:bg-[#292a2b] hover:text-[#f3f0ec]"
              >
                <X className="h-4 w-4" />
              </button>
            </div>
            <p className="mb-4 text-[13px] text-[#b5b2af]">
              Move around Dreambees Nova without leaving the keyboard.
            </p>
            <dl className="divide-y divide-[#303132] text-[13px]">
              {[
                ["Create / Chat / Library / Prompts / Settings", "⌘ 1 – 5"],
                ["Focus prompt composer", "⌘ K"],
                ["Generate image", "⌘ Enter"],
                ["Show keyboard shortcuts", "⌘ /"],
                ["Browse images in viewer", "← / →"],
                ["Fit / 100% zoom in viewer", "0 / 1"],
                ["Close active dialog", "Esc"],
              ].map(([label, keys]) => (
                <div key={label} className="flex items-center justify-between py-2.5">
                  <dt className="text-[#b5b2af]">{label}</dt>
                  <dd className="font-mono text-[12px] text-[#f3f0ec]">{keys}</dd>
                </div>
              ))}
            </dl>
          </div>
        </div>
      )}

      {/* NOVAV2 Toast */}
      {toast && (
        <div
          role="status"
          className="fixed bottom-6 left-1/2 z-50 flex -translate-x-1/2 items-center gap-3 rounded-[9px] bg-[#f3f0ec] px-4 py-2.5 text-[13px] font-medium text-[#171819] shadow-[0_24px_80px_rgba(0,0,0,0.65)]"
        >
          <span>{toast}</span>
          <button
            type="button"
            aria-label="Dismiss"
            onClick={() => setToast(null)}
            className="rounded p-0.5 hover:bg-black/10"
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </div>
      )}
    </div>
  );
}
