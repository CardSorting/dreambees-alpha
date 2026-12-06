<!-- [LAYER: UI] -->
# Ideogram.ai Media Crawler (`ideogram_crawler`)

Self-contained, resumable Ideogram.ai feed media extractor writing `GLXB` v1 sharded `.jsonb` files.

---

## Retrieval Paths

### 1. Live Ideogram API (`--mode api`)

Paginates `GET https://ideogram.ai/api/v2/feeds/explore?cursor=<cursor>`:

```bash
python3 -m ideogram_crawler.crawler \
  --mode api \
  --out-dir .dreambees-local/ideogram_shards/explore \
  --max-pages 50 \
  --shard-size 500 \
  --delay-ms 100 \
  --max-retries 5 \
  --sort recent \
  --category poster
```

Optional API query/retry flags:
- `--sort <recent|top>`: sort order passed to the explore feed API
- `--category <name>`: explore category filter (e.g., `poster`, `t-shirt`, `logo`, `marketing`)
- `--max-retries <n>`: maximum retry attempts on transient `429`/`5xx`/network errors (default `5`)

Optional authentication environment variables (read from env if set; never logged or stored in checkpoints/shards):
- `IDEOGRAM_AUTH_TOKEN`: sent as `Authorization: Bearer <token>`
- `IDEOGRAM_COOKIE`: sent as `Cookie: <cookie>`

### 2. Offline JSON Export (`--mode export`)

Streams an offline Ideogram feed JSON export (`{"assets": [...]}` or `[...]`) into identical `GLXB` v1 `.jsonb` shards without network calls:

```bash
python3 -m ideogram_crawler.crawler \
  --mode export \
  --input /path/to/ideogram_explore.json \
  --out-dir .dreambees-local/ideogram_shards/explore \
  --shard-size 500
```

---

## Rate-Limit & Crash-Safety

- **Backoff**: Exponential backoff with jitter on HTTP `429` (respecting `Retry-After` if present), transient `5xx`, and network errors.
- **Atomic Persistence**: Shards (`shard_XXXX.jsonb`), `checkpoint.json` (`next_cursor`, `total_pages`, `total_media`, `shards_written`, `completed`), and `seen_ids.txt` (`fcntl.flock`-safe) are written atomically (`tmp + fsync + os.replace`).
- **Graceful Shutdown**: `SIGINT` / `SIGTERM` flushes buffered records, `seen_ids.txt`, and `checkpoint.json` before exiting.
