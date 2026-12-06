<!-- [LAYER: UI] -->
# Civitai Media Crawler (`civitai_crawler`)

Self-contained, resumable Civitai `/api/v1/images` media extractor writing `GLXB` v1 sharded `.jsonb` files.

---

## Retrieval Paths

### 1. Live Civitai API (`--mode api`)

Paginates `GET https://civitai.com/api/v1/images` using `metadata.nextCursor`:

```bash
python3 -m civitai_crawler.crawler \
  --mode api \
  --out-dir .dreambees-local/civitai_shards/images \
  --limit 100 \
  --nsfw None \
  --sort Newest \
  --max-pages 50 \
  --shard-size 500 \
  --delay-ms 150
```

- `--sort` choices: `Most Reactions`, `Most Comments`, `Newest` (default: `Newest`).
- Optional `CIVITAI_API_TOKEN` environment variable: if set, sent as `Authorization: Bearer <token>` (never logged or stored in checkpoints/shards).

### 2. Offline JSON Export (`--mode export`)

Streams an offline Civitai JSON export (`{"items": [...]}` or `[...]`) into identical `GLXB` v1 `.jsonb` shards without network calls:

```bash
python3 -m civitai_crawler.crawler \
  --mode export \
  --input /path/to/civitai_images.json \
  --out-dir .dreambees-local/civitai_shards/images \
  --shard-size 500
```

---

## Rate-Limit & Crash-Safety

- **Backoff**: Exponential backoff with jitter on HTTP `429` (respecting `Retry-After` if present), transient `5xx`, and network errors.
- **Atomic Persistence**: Shards (`shard_XXXX.jsonb`), `checkpoint.json` (`next_cursor`, `total_pages`, `total_media`, `shards_written`, `completed`), and `seen_ids.txt` (`fcntl.flock`-safe) are written atomically (`tmp + fsync + os.replace`).
- **Graceful Shutdown**: `SIGINT` / `SIGTERM` flushes buffered records, `seen_ids.txt`, and `checkpoint.json` before exiting.
