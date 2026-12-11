// [LAYER: UI]
import { lazy, type ComponentType, type LazyExoticComponent } from "react";

const CHUNK_RELOAD_KEY = "dreambees_alpha_chunk_reload_at";
const CHUNK_RELOAD_COOLDOWN_MS = 15_000;

export function isDynamicImportError(err: unknown): boolean {
  const msg =
    err instanceof Error
      ? `${err.name}: ${err.message}`
      : typeof err === "string"
        ? err
        : String(err ?? "");
  return (
    /Failed to fetch dynamically imported module/i.test(msg) ||
    /Importing a module script failed/i.test(msg) ||
    /error loading dynamically imported module/i.test(msg) ||
    /ChunkLoadError/i.test(msg)
  );
}

export function attemptStaleChunkReload(nowMs = Date.now()): boolean {
  if (typeof window === "undefined") return false;
  try {
    const raw = window.sessionStorage.getItem(CHUNK_RELOAD_KEY);
    const prev = raw ? Number(raw) : 0;
    if (Number.isFinite(prev) && prev > 0 && nowMs - prev < CHUNK_RELOAD_COOLDOWN_MS) {
      return false;
    }
    window.sessionStorage.setItem(CHUNK_RELOAD_KEY, String(nowMs));
    window.location.reload();
    return true;
  } catch {
    return false;
  }
}

export function lazyWithRetry<T extends ComponentType<Record<string, never>>>(
  factory: () => Promise<{ default: T }>,
): LazyExoticComponent<T> {
  return lazy(async () => {
    try {
      return await factory();
    } catch (firstErr) {
      if (!isDynamicImportError(firstErr)) throw firstErr;
      try {
        return await factory();
      } catch (secondErr) {
        if (isDynamicImportError(secondErr) && attemptStaleChunkReload()) {
          return new Promise<never>(() => {});
        }
        throw secondErr;
      }
    }
  });
}

export function installVitePreloadRecovery(): void {
  if (typeof window === "undefined") return;
  window.addEventListener("vite:preloadError", (event) => {
    const payload = "payload" in event ? (event as { payload?: unknown }).payload : undefined;
    if (isDynamicImportError(payload ?? "Failed to fetch dynamically imported module")) {
      event.preventDefault();
      attemptStaleChunkReload();
    }
  });
}
