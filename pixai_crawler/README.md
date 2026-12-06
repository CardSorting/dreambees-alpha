<!-- [LAYER: UI] -->
# PixAI.art Media & Tag Crawler (`pixai_crawler`)

Self-contained, resumable PixAI.art crawler extracting artworks, prompts, and tag feeds into `GLXB` v1 sharded `.jsonb` files using PixAI's public React Router 7 single-fetch `.data` endpoints and SSR Turbo-Stream payloads (no headless browser required).

---

## Retrieval Paths

### 1. Tag Feed (`--mode tag`, default `original`)

Paginates `GET https://pixai.art/tags/artwork/<tag>.data?page=N` (with automatic SSR HTML fallback):

```bash
python3 -m pixai_crawler.crawler \
  --mode tag \
  --tag original \
  --out-dir .dreambees-local/pixai_shards/original \
  --max-pages 19 \
  --shard-size 500 \
  --delay-ms 250
```

Crawl multiple tags or follow related tags discovered on `original`:

```bash
python3 -m pixai_crawler.crawler \
  --mode tag \
  --tag original \
  --discover-related \
  --max-tags 20 \
  --max-pages 5 \
  --out-dir .dreambees-local/pixai_shards/related
```

Locale-prefixed routes (documented in PixAI's `robots.txt` and `sitemap_locales.xml`):

```bash
python3 -m pixai_crawler.crawler \
  --mode tag \
  --tag original \
  --locale ja \
  --out-dir .dreambees-local/pixai_shards/original_ja
```

### 2. Homepage Recommended Feed (`--mode home`)

Extracts the visitor artwork feed (`getRecommendArtworksVisitor`) and featured tag gallery (`tack.gallery`) from `https://pixai.art/`:

```bash
python3 -m pixai_crawler.crawler \
  --mode home \
  --discover-related \
  --max-tags 10 \
  --max-pages 3 \
  --out-dir .dreambees-local/pixai_shards/home
```

### 3. CDN Tag Sitemap Discovery (`--mode sitemap`)

Discovers public artwork tag slugs from `https://cdn.pixai.art/seo/sitemap_index_tag.xml` and crawls their feeds:

```bash
python3 -m pixai_crawler.crawler \
  --mode sitemap \
  --max-sitemaps 1 \
  --max-tags 25 \
  --max-pages 3 \
  --out-dir .dreambees-local/pixai_shards/sitemap
```

### 4. CDN Artwork Sitemap Discovery (`--mode artwork-sitemap`)

Discovers public artwork IDs and original `images-ng.pixai.art` URLs directly from `https://cdn.pixai.art/seo/sitemap_index_artwork.xml` (deduplicating locale alternates). Add `--enrich-artwork` to fetch full prompts, tags, and dimensions from `/artwork/<id>.data`, and `--download-images` to save images locally into `<out-dir>/images/` with `SHA-256` content hashes:

```bash
python3 -m pixai_crawler.crawler \
  --mode artwork-sitemap \
  --max-sitemaps 1 \
  --max-artworks 50 \
  --enrich-artwork \
  --download-images \
  --out-dir .dreambees-local/pixai_shards/artworks
```

### 5. Offline Export Ingestion (`--mode export`)

Streams an offline PixAI JSON export (`{"data": [...]}` / `{"items": [...]}` / `[...]`), a saved `.data` Turbo-Stream file, or a saved SSR HTML page into `GLXB` v1 `.jsonb` shards with zero network calls:

```bash
python3 -m pixai_crawler.crawler \
  --mode export \
  --input /path/to/pixai_export.json \
  --out-dir .dreambees-local/pixai_shards/export
```

### 6. Concurrent GraphQL Tag-Wave Recovery (`pixai_crawler.graphql_wave`)

Crawls all tags in `<out-dir>/all_tags.json` concurrently via PixAI's `listArtworks` persisted GraphQL query over a thread-local HTTP/1.1 Keep-Alive + `gzip` connection pool, with dynamic `tackId` caching (`tag_ids.json`), O(delta) `append_seen` persistence, resumable wave checkpoints (`tag_wave_state.json`), and optional `--autoroll-ingest` into D1Ledger:

```bash
python3 -m pixai_crawler.graphql_wave \
  --out-dir .dreambees-local/pixai_shards/recovered \
  --wave-tags 500 \
  --max-waves 0 \
  --pages-per-tag 4 \
  --workers 32
```

### 7. Browser-VPN Recovery Bridge (`pixai_crawler.browser_bridge`)

When Japanese or region-filtered tags are only accessible through an authenticated Chrome session with a browser VPN extension (`x-country-code: JP`), `pixai_crawler/browser_bridge.py` runs a loopback HTTP + `postMessage` `/receiver` collector on `127.0.0.1:8799` so the browser session drives `listArtworks` and `.data` fetches while persisting `GLXB` v1 shards, `seen_ids.txt`, `tag_ids.json`, and `tag_wave_state.json` atomically:

```bash
python3 pixai_crawler/browser_bridge.py --out-dir .dreambees-local/pixai_shards/recovered --port 8799
```

---

## Investigating the USA vs. Japan Tag Issue (Without a Paid VPN)

### What We Observed from a US IP (CloudFront `LAX54-P7`)

1. **SFW / General Tags Work Directly in the US**:
   - `https://pixai.art/tags/artwork/original` and `https://pixai.art/tags/artwork/original.data?page=1..19` return `HTTP 200` directly from the US with full prompts, author metadata, and `images-ng.pixai.art/images/orig/...` URLs.
   - `https://pixai.art/` and `https://cdn.pixai.art/seo/sitemap_index_tag.xml` also return `HTTP 200` directly.
2. **Sensitive / Region-Filtered Tags Return `HTTP 404` (`tagMissing: true`)**:
   - Certain sensitive tags (even when linked from `original`) return `HTTP 404` with `tagMissing: true` on both `/tags/artwork/<tag>` and `/ja/tags/artwork/<tag>` when requested from a US IP.
   - This is enforced **server-side** via IP geolocation / CloudFront regional compliance policies (PixAI also references `get.geojs.io` in its frontend CSP for client-side regional checks).

### Legitimate No-VPN Alternatives Built Into / Compatible With This Crawler

1. **Direct `.data` + CDN Sitemap Crawling**: For `original` and other globally available tags, no VPN is required at all — use `--mode tag`, `--mode home`, or `--mode sitemap`.
2. **Graceful `tagMissing` / `404` Skipping**: When crawling related or sitemap tags, `pixai_crawler` detects `HTTP 404` / `tagMissing: true`, logs a warning, records the tag under `skipped_tags` in `checkpoint.json`, and continues without failing the crawl.
3. **Optional Authenticated Account Session (`PIXAI_COOKIE` / `PIXAI_API_TOKEN`)**: Some visibility rules depend on logged-in account age/safety preferences rather than IP alone. You can supply your own session cookie or token via environment variable (never logged or written to checkpoints/shards).
4. **Locale-Prefixed Routes (`--locale ja`)**: Supported natively for localized tag metadata and canonical routes listed in `sitemap_locales.xml`. (Note: changing `--locale` or HTTP headers does **not** override hard server-side IP geo-filters, and header spoofing is intentionally not implemented.)
5. **Free-Tier Regional Cloud Execution + `--mode export`**: If you need to collect publicly accessible tags that PixAI only serves in Japan (and your usage complies with PixAI's Terms of Service), you can run `pixai_crawler` on an always-free-tier cloud VM or scheduled runner hosted in Tokyo (`ap-northeast-1` / `asia-northeast1`, e.g. Oracle Cloud Always Free or GCP/AWS free tier) instead of purchasing a commercial VPN, or ingest exported snapshots locally with `--mode export`.

---

## GALX Lookup Kernel Integration

Every `shard_XXXX.jsonb` written by `pixai_crawler` conforms directly to `UpsertMediaAssetRequest` in `GLXB` v1 format and can be streamed directly into Dreambees Omega's lookup kernel via `GalxLookupKernel::ingest_sharded_jsonb_dir` (verified in [`tests/lookup_kernel.rs`](../tests/lookup_kernel.rs)).

---

## Rate-Limit & Crash-Safety

- **Backoff**: Exponential backoff with jitter on HTTP `429` (respecting `Retry-After`), transient `5xx`, and network errors.
- **Atomic Persistence**: Shards (`shard_XXXX.jsonb`), `checkpoint.json`, and `seen_ids.txt` (`fcntl.flock`-safe) are written atomically (`tmp + fsync + os.replace`).
- **Graceful Shutdown**: `SIGINT` / `SIGTERM` flushes buffered records, `seen_ids.txt`, and `checkpoint.json` before exiting.
