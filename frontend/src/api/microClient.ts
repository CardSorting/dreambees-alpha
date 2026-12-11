// [LAYER: UI]
import { emitCacheInvalidation } from "../lib/cache-bus.ts";
import { fetchSwr, invalidateSwrPrefix } from "../lib/swr-cache.ts";
import {
  getByokChannelSchema,
  type ByokChannel,
  type ByokChannelConfigUpdate,
  type ByokChannelInfo,
  type ByokChannelVerifyRequest,
  type ByokModelExperienceReview,
  type ByokModelExperienceSummary,
  type ByokOverview,
  type ByokProviderHealth,
  type ByokVerificationState,
  type CreateByokModelExperienceRequest,
  type HybridComposeRequest,
  type HybridComposeResponse,
  type HybridConfigUpdate,
  type HybridModelInfo,
  type HybridVerifyRequest,
  type MicroSession,
  type MicroSessionSummary,
  type MoodCollectionItem,
  type PseudoInferenceRequest,
  type PseudoInferenceResponse,
  type RegisteredProviderSummary,
  type StyleCollectionItem,
  type WeightEngineStatus,
} from "../types/micro.ts";

const DEFAULT_MICRO_TIMEOUT_MS = 25_000;
const INFER_TIMEOUT_MS = 90_000;
const MICRO_META_FRESH_MS = 120_000;
const MICRO_STALE_MS = 10 * 60 * 1000;

interface MicroFetchOpts extends RequestInit {
  timeoutMs?: number;
}

const MICRO_TRANSIENT_STATUSES = new Set([502, 503, 504]);
const MAX_MICRO_ETAGS = 128;
interface MicroInflightGet {
  promise: Promise<unknown>;
  controller: AbortController;
}
let microHttpEpoch = 0;
const microInflightGets = new Map<string, MicroInflightGet>();
const microEtagCache = new Map<string, { etag: string; data: unknown }>();

function setMicroEtag(path: string, etag: string, data: unknown): void {
  if (microEtagCache.has(path)) {
    microEtagCache.delete(path);
  } else if (microEtagCache.size >= MAX_MICRO_ETAGS) {
    const oldest = microEtagCache.keys().next().value;
    if (oldest !== undefined) microEtagCache.delete(oldest);
  }
  microEtagCache.set(path, { etag, data });
}

function evictMicroHttpCachesForMutation(): void {
  microHttpEpoch += 1;
  microEtagCache.clear();
  for (const [k, entry] of microInflightGets.entries()) {
    entry.controller.abort(new DOMException("Mutated", "AbortError"));
    microInflightGets.delete(k);
  }
}

export function clearMicroHttpCaches(): void {
  microHttpEpoch += 1;
  for (const entry of microInflightGets.values()) {
    entry.controller.abort(new DOMException("Cache cleared", "AbortError"));
  }
  microInflightGets.clear();
  microEtagCache.clear();
}

export async function microFetch<T>(path: string, init: MicroFetchOpts = {}): Promise<T> {
  const { timeoutMs = DEFAULT_MICRO_TIMEOUT_MS, signal: externalSignal, ...rest } = init;
  const method = (rest.method ?? "GET").toUpperCase();
  const isGet = method === "GET" && !rest.body;
  const capturedEpoch = microHttpEpoch;
  const dedupeKey = `${capturedEpoch}::${path}`;

  if (isGet && !externalSignal) {
    const existing = microInflightGets.get(dedupeKey);
    if (existing && !existing.controller.signal.aborted) {
      return existing.promise as Promise<T>;
    }
  }

  const headers = new Headers(rest.headers);
  if (!headers.has("Content-Type") && rest.body) {
    headers.set("Content-Type", "application/json");
  }
  const cachedEtag = isGet ? microEtagCache.get(path) : undefined;
  if (cachedEtag && !headers.has("If-None-Match")) {
    headers.set("If-None-Match", cachedEtag.etag);
  }

  const controller = new AbortController();
  const run = async (): Promise<T> => {
    const timer =
      timeoutMs > 0
        ? globalThis.setTimeout(
            () => controller.abort(new DOMException("Timeout", "TimeoutError")),
            timeoutMs,
          )
        : undefined;
    const onExternalAbort = () =>
      controller.abort(externalSignal?.reason ?? new DOMException("Aborted", "AbortError"));
    if (externalSignal) {
      if (externalSignal.aborted) {
        onExternalAbort();
      } else {
        externalSignal.addEventListener("abort", onExternalAbort, { once: true });
      }
    }
    try {
      let res = await fetch(path, { ...rest, headers, signal: controller.signal });
      if (isGet && MICRO_TRANSIENT_STATUSES.has(res.status) && !controller.signal.aborted) {
        await new Promise((r) => globalThis.setTimeout(r, 150));
        if (!controller.signal.aborted) {
          res = await fetch(path, { ...rest, headers, signal: controller.signal });
        }
      }
      if (res.status === 304 && cachedEtag) {
        return cachedEtag.data as T;
      }
      if (res.status === 204) {
        if (!isGet) evictMicroHttpCachesForMutation();
        return undefined as T;
      }
      const text = await res.text();
      let data: unknown = null;
      if (text) {
        try {
          data = JSON.parse(text);
        } catch {
          data = { message: text };
        }
      }
      if (!res.ok) {
        const msg =
          (data as { message?: string; error?: string } | null)?.message ||
          `Request failed (${res.status})`;
        throw new Error(msg);
      }
      if (isGet) {
        if (capturedEpoch === microHttpEpoch) {
          const respEtag = res.headers.get("ETag")?.trim();
          if (respEtag) setMicroEtag(path, respEtag, data);
        }
      } else {
        evictMicroHttpCachesForMutation();
      }
      return data as T;
    } finally {
      if (timer !== undefined) globalThis.clearTimeout(timer);
      if (externalSignal) {
        externalSignal.removeEventListener("abort", onExternalAbort);
      }
    }
  };

  if (isGet && !externalSignal) {
    const entry: MicroInflightGet = {
      controller,
      promise: Promise.resolve(),
    };
    entry.promise = run().finally(() => {
      if (microInflightGets.get(dedupeKey) === entry) {
        microInflightGets.delete(dedupeKey);
      }
    });
    microInflightGets.set(dedupeKey, entry);
    return entry.promise as Promise<T>;
  }
  return run();
}

function isBrowser(): boolean {
  return typeof window !== "undefined";
}

function invalidateMicroSessions(): void {
  invalidateSwrPrefix("micro:sessions");
  emitCacheInvalidation("micro", "sessions");
}

function invalidateMicroByok(): void {
  invalidateSwrPrefix("micro:byok");
  invalidateSwrPrefix("micro:hybrid");
  emitCacheInvalidation("micro", "byok");
}

export const microApi = {
  infer: (req: PseudoInferenceRequest, signal?: AbortSignal) =>
    microFetch<PseudoInferenceResponse>("/api/micro/infer", {
      method: "POST",
      timeoutMs: INFER_TIMEOUT_MS,
      body: JSON.stringify(req),
      signal,
    }),

  listSessions: (forceRefresh = false) => {
    const run = () => microFetch<{ sessions: MicroSessionSummary[] }>("/api/micro/sessions");
    if (!isBrowser()) return run();
    return fetchSwr("micro:sessions:list", run, {
      freshTtlMs: 30_000,
      staleTtlMs: MICRO_STALE_MS,
      forceRefresh,
      persistSession: true,
    });
  },

  createSession: async (title?: string) => {
    const session = await microFetch<MicroSession>("/api/micro/sessions", {
      method: "POST",
      body: JSON.stringify({ title }),
    });
    invalidateMicroSessions();
    return session;
  },

  getSession: (sessionId: string) =>
    microFetch<MicroSession>(`/api/micro/sessions/${encodeURIComponent(sessionId)}`),

  deleteSession: async (sessionId: string) => {
    await microFetch<void>(`/api/micro/sessions/${encodeURIComponent(sessionId)}`, {
      method: "DELETE",
    });
    invalidateMicroSessions();
  },

  renameSession: async (sessionId: string, title: string) => {
    const session = await microFetch<MicroSession>(
      `/api/micro/sessions/${encodeURIComponent(sessionId)}`,
      {
        method: "PATCH",
        body: JSON.stringify({ title }),
      },
    );
    invalidateMicroSessions();
    return session;
  },

  revertSession: async (sessionId: string, turnId: string) => {
    const session = await microFetch<MicroSession>(
      `/api/micro/sessions/${encodeURIComponent(sessionId)}/revert`,
      {
        method: "POST",
        body: JSON.stringify({ turn_id: turnId }),
      },
    );
    invalidateMicroSessions();
    return session;
  },

  weightsStatus: (forceRefresh = false) => {
    const run = () => microFetch<WeightEngineStatus>("/api/micro/weights/status");
    if (!isBrowser()) return run();
    return fetchSwr("micro:weights:status", run, {
      freshTtlMs: 60_000,
      staleTtlMs: MICRO_STALE_MS,
      forceRefresh,
      persistSession: true,
    });
  },

  listStyles: (forceRefresh = false) => {
    const run = () => microFetch<{ styles: StyleCollectionItem[] }>("/api/micro/styles");
    if (!isBrowser()) return run();
    return fetchSwr("micro:styles", run, {
      freshTtlMs: MICRO_META_FRESH_MS,
      staleTtlMs: MICRO_STALE_MS,
      forceRefresh,
      persistSession: true,
    });
  },

  listMoods: (forceRefresh = false) => {
    const run = () => microFetch<{ moods: MoodCollectionItem[] }>("/api/micro/moods");
    if (!isBrowser()) return run();
    return fetchSwr("micro:moods", run, {
      freshTtlMs: MICRO_META_FRESH_MS,
      staleTtlMs: MICRO_STALE_MS,
      forceRefresh,
      persistSession: true,
    });
  },

  rebuildWeights: async (opts?: { max_shards?: number; sync?: boolean }) => {
    const res = await microFetch<WeightEngineStatus>("/api/micro/weights/rebuild", {
      method: "POST",
      timeoutMs: INFER_TIMEOUT_MS,
      body: JSON.stringify(opts ?? {}),
    });
    invalidateSwrPrefix("micro:weights:");
    return res;
  },

  hybridCompose: (req: HybridComposeRequest, signal?: AbortSignal) =>
    microFetch<HybridComposeResponse>("/api/micro/hybrid/compose", {
      method: "POST",
      timeoutMs: INFER_TIMEOUT_MS,
      body: JSON.stringify(req),
      signal,
    }),

  hybridModelInfo: (forceRefresh = false) => {
    const run = () => microFetch<HybridModelInfo>("/api/micro/hybrid/model");
    if (!isBrowser()) return run();
    return fetchSwr("micro:hybrid:model", run, {
      freshTtlMs: MICRO_META_FRESH_MS,
      staleTtlMs: MICRO_STALE_MS,
      forceRefresh,
      persistSession: true,
    });
  },

  updateHybridConfig: async (update: HybridConfigUpdate) => {
    const res = await microFetch<HybridModelInfo>("/api/micro/hybrid/config", {
      method: "POST",
      body: JSON.stringify(update),
    });
    invalidateMicroByok();
    return res;
  },

  verifyHybridConnection: (req: HybridVerifyRequest = {}) =>
    microFetch<ByokVerificationState>("/api/micro/hybrid/verify", {
      method: "POST",
      body: JSON.stringify(req),
    }),

  byokOverview: (forceRefresh = false) => {
    const run = () => microFetch<ByokOverview>("/api/micro/byok");
    if (!isBrowser()) return run();
    return fetchSwr("micro:byok:overview", run, {
      freshTtlMs: MICRO_META_FRESH_MS,
      staleTtlMs: MICRO_STALE_MS,
      forceRefresh,
      persistSession: true,
    });
  },

  byokProviders: (channel?: ByokChannel, forceRefresh = false) => {
    const path = channel
      ? `/api/micro/byok/providers?channel=${encodeURIComponent(channel)}`
      : "/api/micro/byok/providers";
    const run = () => microFetch<{ providers: RegisteredProviderSummary[] }>(path);
    if (!isBrowser()) return run();
    return fetchSwr(`micro:byok:providers:${channel ?? "all"}`, run, {
      freshTtlMs: MICRO_META_FRESH_MS,
      staleTtlMs: MICRO_STALE_MS,
      forceRefresh,
      persistSession: true,
    });
  },

  byokChannelInfo: (channel: ByokChannel, forceRefresh = false) => {
    const run = () => microFetch<ByokChannelInfo>(getByokChannelSchema(channel).apiBasePath);
    if (!isBrowser()) return run();
    return fetchSwr(`micro:byok:channel:${channel}`, run, {
      freshTtlMs: MICRO_META_FRESH_MS,
      staleTtlMs: MICRO_STALE_MS,
      forceRefresh,
      persistSession: true,
    });
  },

  updateByokChannelConfig: async (channel: ByokChannel, update: ByokChannelConfigUpdate) => {
    const res = await microFetch<ByokChannelInfo>(getByokChannelSchema(channel).configPath, {
      method: "POST",
      body: JSON.stringify(update),
    });
    invalidateMicroByok();
    return res;
  },

  verifyByokChannelConnection: (channel: ByokChannel, req: ByokChannelVerifyRequest = {}) =>
    microFetch<ByokVerificationState>(getByokChannelSchema(channel).verifyPath, {
      method: "POST",
      body: JSON.stringify(req),
    }),

  byokRouterHealth: () =>
    microFetch<{ providers: ByokProviderHealth[] }>("/api/micro/byok/router/health"),

  resetByokRouterCircuit: async (providerId?: string) => {
    const res = await microFetch<{ providers: ByokProviderHealth[] }>(
      "/api/micro/byok/router/reset",
      {
        method: "POST",
        body: JSON.stringify(providerId ? { provider_id: providerId } : {}),
      },
    );
    invalidateMicroByok();
    return res;
  },

  listByokModelExperiences: (
    opts?: {
      channel?: ByokChannel;
      provider_id?: string;
      model_id?: string;
    },
    forceRefresh = false,
  ) => {
    const params = new URLSearchParams();
    if (opts?.channel) params.set("channel", opts.channel);
    if (opts?.provider_id) params.set("provider_id", opts.provider_id);
    if (opts?.model_id) params.set("model_id", opts.model_id);
    const qs = params.toString();
    const run = () =>
      microFetch<{ models: ByokModelExperienceSummary[] }>(
        qs ? `/api/micro/byok/experiences?${qs}` : "/api/micro/byok/experiences",
      );
    if (!isBrowser()) return run();
    return fetchSwr(`micro:byok:experiences:${qs || "all"}`, run, {
      freshTtlMs: MICRO_META_FRESH_MS,
      staleTtlMs: MICRO_STALE_MS,
      forceRefresh,
      persistSession: true,
    });
  },

  createByokModelExperience: async (req: CreateByokModelExperienceRequest) => {
    const res = await microFetch<ByokModelExperienceReview>("/api/micro/byok/experiences", {
      method: "POST",
      body: JSON.stringify(req),
    });
    invalidateSwrPrefix("micro:byok:experiences:");
    return res;
  },

  deleteByokModelExperience: async (reviewId: string) => {
    await microFetch<void>(`/api/micro/byok/experiences/${encodeURIComponent(reviewId)}`, {
      method: "DELETE",
    });
    invalidateSwrPrefix("micro:byok:experiences:");
  },
};
