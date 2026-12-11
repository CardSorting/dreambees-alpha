// [LAYER: UI]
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
} from "../types/micro";

async function microFetch<T>(path: string, init: RequestInit = {}): Promise<T> {
  const headers = new Headers(init.headers);
  if (!headers.has("Content-Type") && init.body) {
    headers.set("Content-Type", "application/json");
  }
  const res = await fetch(path, { ...init, headers });
  if (res.status === 204) {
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
  return data as T;
}

export const microApi = {
  infer: (req: PseudoInferenceRequest, signal?: AbortSignal) =>
    microFetch<PseudoInferenceResponse>("/api/micro/infer", {
      method: "POST",
      body: JSON.stringify(req),
      signal,
    }),

  listSessions: () =>
    microFetch<{ sessions: MicroSessionSummary[] }>("/api/micro/sessions"),

  createSession: (title?: string) =>
    microFetch<MicroSession>("/api/micro/sessions", {
      method: "POST",
      body: JSON.stringify({ title }),
    }),

  getSession: (sessionId: string) =>
    microFetch<MicroSession>(`/api/micro/sessions/${encodeURIComponent(sessionId)}`),

  deleteSession: (sessionId: string) =>
    microFetch<void>(`/api/micro/sessions/${encodeURIComponent(sessionId)}`, {
      method: "DELETE",
    }),

  renameSession: (sessionId: string, title: string) =>
    microFetch<MicroSession>(`/api/micro/sessions/${encodeURIComponent(sessionId)}`, {
      method: "PATCH",
      body: JSON.stringify({ title }),
    }),

  revertSession: (sessionId: string, turnId: string) =>
    microFetch<MicroSession>(
      `/api/micro/sessions/${encodeURIComponent(sessionId)}/revert`,
      {
        method: "POST",
        body: JSON.stringify({ turn_id: turnId }),
      },
    ),

  weightsStatus: () =>
    microFetch<WeightEngineStatus>("/api/micro/weights/status"),

  listStyles: () =>
    microFetch<{ styles: StyleCollectionItem[] }>("/api/micro/styles"),

  listMoods: () =>
    microFetch<{ moods: MoodCollectionItem[] }>("/api/micro/moods"),

  rebuildWeights: (opts?: { max_shards?: number; sync?: boolean }) =>
    microFetch<WeightEngineStatus>("/api/micro/weights/rebuild", {
      method: "POST",
      body: JSON.stringify(opts ?? {}),
    }),

  hybridCompose: (req: HybridComposeRequest, signal?: AbortSignal) =>
    microFetch<HybridComposeResponse>("/api/micro/hybrid/compose", {
      method: "POST",
      body: JSON.stringify(req),
      signal,
    }),

  hybridModelInfo: () =>
    microFetch<HybridModelInfo>("/api/micro/hybrid/model"),

  updateHybridConfig: (update: HybridConfigUpdate) =>
    microFetch<HybridModelInfo>("/api/micro/hybrid/config", {
      method: "POST",
      body: JSON.stringify(update),
    }),

  verifyHybridConnection: (req: HybridVerifyRequest = {}) =>
    microFetch<ByokVerificationState>("/api/micro/hybrid/verify", {
      method: "POST",
      body: JSON.stringify(req),
    }),

  byokOverview: () => microFetch<ByokOverview>("/api/micro/byok"),

  byokProviders: (channel?: ByokChannel) =>
    microFetch<{ providers: RegisteredProviderSummary[] }>(
      channel
        ? `/api/micro/byok/providers?channel=${encodeURIComponent(channel)}`
        : "/api/micro/byok/providers",
    ),

  byokChannelInfo: (channel: ByokChannel) =>
    microFetch<ByokChannelInfo>(getByokChannelSchema(channel).apiBasePath),

  updateByokChannelConfig: (channel: ByokChannel, update: ByokChannelConfigUpdate) =>
    microFetch<ByokChannelInfo>(getByokChannelSchema(channel).configPath, {
      method: "POST",
      body: JSON.stringify(update),
    }),

  verifyByokChannelConnection: (channel: ByokChannel, req: ByokChannelVerifyRequest = {}) =>
    microFetch<ByokVerificationState>(getByokChannelSchema(channel).verifyPath, {
      method: "POST",
      body: JSON.stringify(req),
    }),

  byokRouterHealth: () =>
    microFetch<{ providers: ByokProviderHealth[] }>("/api/micro/byok/router/health"),

  resetByokRouterCircuit: (providerId?: string) =>
    microFetch<{ providers: ByokProviderHealth[] }>("/api/micro/byok/router/reset", {
      method: "POST",
      body: JSON.stringify(providerId ? { provider_id: providerId } : {}),
    }),

  listByokModelExperiences: (opts?: {
    channel?: ByokChannel;
    provider_id?: string;
    model_id?: string;
  }) => {
    const params = new URLSearchParams();
    if (opts?.channel) params.set("channel", opts.channel);
    if (opts?.provider_id) params.set("provider_id", opts.provider_id);
    if (opts?.model_id) params.set("model_id", opts.model_id);
    const qs = params.toString();
    return microFetch<{ models: ByokModelExperienceSummary[] }>(
      qs ? `/api/micro/byok/experiences?${qs}` : "/api/micro/byok/experiences",
    );
  },

  createByokModelExperience: (req: CreateByokModelExperienceRequest) =>
    microFetch<ByokModelExperienceReview>("/api/micro/byok/experiences", {
      method: "POST",
      body: JSON.stringify(req),
    }),

  deleteByokModelExperience: (reviewId: string) =>
    microFetch<void>(`/api/micro/byok/experiences/${encodeURIComponent(reviewId)}`, {
      method: "DELETE",
    }),
};
