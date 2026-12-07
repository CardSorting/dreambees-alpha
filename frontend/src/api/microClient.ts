// [LAYER: UI]
import type {
  MicroSession,
  MicroSessionSummary,
  MoodCollectionItem,
  PseudoInferenceRequest,
  PseudoInferenceResponse,
  StyleCollectionItem,
  WeightEngineStatus,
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
};
