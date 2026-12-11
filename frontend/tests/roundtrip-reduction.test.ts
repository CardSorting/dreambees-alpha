// [LAYER: UI]
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import test from "node:test";
import { apiFetch, clearInflightGets } from "../src/api/client.ts";
import { clearMicroHttpCaches, microFetch } from "../src/api/microClient.ts";
import { attemptStaleChunkReload, isDynamicImportError } from "../src/lib/lazy-import.ts";
import {
  clearSwrCache,
  fetchSwr,
  invalidateSwrPrefix,
  peekSwr,
} from "../src/lib/swr-cache.ts";

test("apiFetch and microFetch support ETag/304 reuse, transient 503 GET retry, and mutation eviction", async () => {
  const prevFetch = globalThis.fetch;
  let storeHits = 0;
  let seenIfNoneMatch: string | null = null;
  let retryAttempt = 0;
  let microHits = 0;

  globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = String(input);
    const hdrs = new Headers(init?.headers);
    const method = (init?.method ?? "GET").toUpperCase();

    if (url === "/api/store" && method === "GET") {
      storeHits += 1;
      seenIfNoneMatch = hdrs.get("If-None-Match");
      if (seenIfNoneMatch === 'W/"store-e1-16"') {
        return new Response(null, { status: 304, headers: { ETag: 'W/"store-e1-16"' } });
      }
      return new Response(JSON.stringify({ store: { store_name: "Dreambees" }, pages: [] }), {
        status: 200,
        headers: { "Content-Type": "application/json", ETag: 'W/"store-e1-16"' },
      });
    }

    if (url === "/api/catalog" && method === "GET") {
      retryAttempt += 1;
      if (retryAttempt === 1) {
        return new Response(JSON.stringify({ message: "warming" }), { status: 503 });
      }
      return new Response(JSON.stringify({ products: [{ id: "p1" }] }), {
        status: 200,
        headers: { "Content-Type": "application/json" },
      });
    }

    if (url === "/api/cart/items" && method === "POST") {
      return new Response(JSON.stringify({ items: [] }), {
        status: 200,
        headers: { "Content-Type": "application/json" },
      });
    }

    if (url === "/api/micro/styles" && method === "GET") {
      microHits += 1;
      if (hdrs.get("If-None-Match") === 'W/"styles-e1-12"') {
        return new Response(null, { status: 304, headers: { ETag: 'W/"styles-e1-12"' } });
      }
      return new Response(JSON.stringify({ styles: ["anime"] }), {
        status: 200,
        headers: { "Content-Type": "application/json", ETag: 'W/"styles-e1-12"' },
      });
    }

    return new Response("{}", { status: 200 });
  }) as typeof fetch;

  try {
    clearInflightGets();
    clearMicroHttpCaches();

    // 1. ETag / 304 conditional reuse on apiFetch
    const first = await apiFetch<{ store: { store_name: string } }>("/api/store");
    assert.equal(first.store.store_name, "Dreambees");
    assert.equal(seenIfNoneMatch, null);

    const second = await apiFetch<{ store: { store_name: string } }>("/api/store");
    assert.equal(second.store.store_name, "Dreambees");
    assert.equal(seenIfNoneMatch, 'W/"store-e1-16"');
    assert.equal(storeHits, 2);

    // 2. Mutation evicts cached ETags so subsequent GET sends fresh request without stale ETag
    await apiFetch("/api/cart/items", { method: "POST", body: JSON.stringify({ product_id: "p1", quantity: 1 }) });
    await apiFetch("/api/store");
    assert.equal(seenIfNoneMatch, null);

    // 3. Transient 503 GET retry recovers cleanly
    const cat = await apiFetch<{ products: { id: string }[] }>("/api/catalog");
    assert.equal(retryAttempt, 2);
    assert.equal(cat.products[0].id, "p1");

    // 4. microFetch single-flight + ETag/304 reuse
    const [m1, m2] = await Promise.all([
      microFetch<{ styles: string[] }>("/api/micro/styles"),
      microFetch<{ styles: string[] }>("/api/micro/styles"),
    ]);
    assert.equal(microHits, 1, "concurrent microFetch GETs must coalesce");
    assert.deepEqual(m1, m2);
    const m3 = await microFetch<{ styles: string[] }>("/api/micro/styles");
    assert.deepEqual(m3, { styles: ["anime"] });
    assert.equal(microHits, 2);
  } finally {
    globalThis.fetch = prevFetch;
    clearInflightGets();
    clearMicroHttpCaches();
  }
});

test("swr-cache enforces per-key epoch isolation and forceRefresh bypasses stale inflight", async () => {
  clearSwrCache();
  let resolveCatalog!: (v: { rev: number }) => void;
  const catalogPending = fetchSwr(
    "catalog:list:all",
    () =>
      new Promise<{ rev: number }>((r) => {
        resolveCatalog = r;
      }),
    { freshTtlMs: 60_000, persistSession: false },
  );

  // Invalidating an unrelated prefix must NOT drop the in-flight catalog write
  invalidateSwrPrefix("orders:");
  resolveCatalog({ rev: 7 });
  assert.deepEqual(await catalogPending, { rev: 7 });
  assert.deepEqual(peekSwr("catalog:list:all", false), { rev: 7 });

  // forceRefresh must bypass an older in-flight promise and resolve with fresh data
  let resolveSlow!: (v: { rev: number }) => void;
  const slow = fetchSwr(
    "store:meta",
    () =>
      new Promise<{ rev: number }>((r) => {
        resolveSlow = r;
      }),
    { freshTtlMs: 60_000, persistSession: false },
  );
  const forced = await fetchSwr("store:meta", async () => ({ rev: 99 }), {
    freshTtlMs: 60_000,
    forceRefresh: true,
    persistSession: false,
  });
  assert.deepEqual(forced, { rev: 99 });
  resolveSlow({ rev: 1 });
  await slow;
  clearSwrCache();
});

test("lazy-import detects stale chunks and enforces 15s reload cooldown, and StoreContext gates non-storefront routes", () => {
  assert.equal(
    isDynamicImportError(new TypeError("Failed to fetch dynamically imported module: /assets/AdminPage-abc.js")),
    true,
  );
  assert.equal(isDynamicImportError(new Error("Normal error")), false);

  const bag = new Map<string, string>();
  let reloads = 0;
  const prevWin = (globalThis as { window?: unknown }).window;
  (globalThis as { window?: unknown }).window = {
    sessionStorage: {
      getItem: (k: string) => bag.get(k) ?? null,
      setItem: (k: string, v: string) => bag.set(k, v),
    },
    location: {
      reload: () => {
        reloads += 1;
      },
    },
  };
  try {
    assert.equal(attemptStaleChunkReload(100_000), true);
    assert.equal(attemptStaleChunkReload(105_000), false);
    assert.equal(attemptStaleChunkReload(120_000), true);
    assert.equal(reloads, 2);
  } finally {
    if (prevWin === undefined) {
      delete (globalThis as { window?: unknown }).window;
    } else {
      (globalThis as { window?: unknown }).window = prevWin;
    }
  }

  // Verify StoreContext lazy hydration gate and App.tsx lazyWithRetry route splitting
  const root = path.resolve(import.meta.dirname, "..");
  const ctxSrc = fs.readFileSync(path.join(root, "src/context/StoreContext.tsx"), "utf8");
  assert.match(ctxSrc, /routeNeedsStoreHydration/);
  const appSrc = fs.readFileSync(path.join(root, "src/App.tsx"), "utf8");
  assert.match(appSrc, /lazyWithRetry/);
  assert.match(appSrc, /RouteChunkPrefetcher/);
});

test("microFetch epoch fencing blocks stale ETag writeback when a mutation completes mid-flight", async () => {
  const prevFetch = globalThis.fetch;
  let resolveSlowGet!: (resp: Response) => void;
  let seenIfNoneMatchAfterMutation: string | null = null;
  let getCount = 0;

  globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = String(input);
    const method = (init?.method ?? "GET").toUpperCase();
    const hdrs = new Headers(init?.headers);

    if (url === "/api/micro/sessions" && method === "GET") {
      getCount += 1;
      if (getCount === 1) {
        return new Promise<Response>((resolve) => {
          resolveSlowGet = resolve;
        });
      }
      seenIfNoneMatchAfterMutation = hdrs.get("If-None-Match");
      return new Response(JSON.stringify({ sessions: [{ session_id: "s2" }] }), {
        status: 200,
        headers: { "Content-Type": "application/json", ETag: 'W/"sessions-v2"' },
      });
    }

    if (url === "/api/micro/sessions" && method === "POST") {
      return new Response(JSON.stringify({ session_id: "s2" }), {
        status: 200,
        headers: { "Content-Type": "application/json" },
      });
    }

    return new Response("{}", { status: 200 });
  }) as typeof fetch;

  try {
    clearMicroHttpCaches();

    // Start slow GET with an external AbortController so the mutation doesn't skip our custom fetch mock
    // and resolves AFTER the POST completes — epoch guard must reject stale ETag writeback.
    const slowCtrl = new AbortController();
    const slowGet = microFetch<{ sessions: unknown[] }>("/api/micro/sessions", {
      signal: slowCtrl.signal,
    });

    // Mutation completes while slowGet is still pending -> bumps microHttpEpoch & clears ETag cache.
    await microFetch("/api/micro/sessions", {
      method: "POST",
      body: JSON.stringify({ title: "New" }),
    });

    // Now the stale GET resolves with an old ETag.
    resolveSlowGet(
      new Response(JSON.stringify({ sessions: [] }), {
        status: 200,
        headers: { "Content-Type": "application/json", ETag: 'W/"sessions-v1-stale"' },
      }),
    );
    await slowGet;

    // Next GET must NOT send the stale v1 ETag.
    await microFetch("/api/micro/sessions");
    assert.equal(seenIfNoneMatchAfterMutation, null);
  } finally {
    globalThis.fetch = prevFetch;
    clearMicroHttpCaches();
  }
});
