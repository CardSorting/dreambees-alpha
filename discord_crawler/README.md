<!-- [LAYER: UI] -->
# Discord Media Crawler (`discord_crawler`)

Self-contained, resumable Discord channel media extractor writing `GLXB` v1 sharded `.jsonb` files.

---

## Retrieval Paths

### 1. Live Discord API (`--mode api`)

Requires a Discord Bot Token with **`VIEW_CHANNEL`** and **`READ_MESSAGE_HISTORY`** permissions in the target channel.

```bash
export DISCORD_BOT_TOKEN="<your-bot-token>"
python3 -m discord_crawler.crawler \
  --mode api \
  --guild-id 662267976984297473 \
  --channel-id 1054958023698825266 \
  --out-dir .dreambees-local/discord_shards/1054958023698825266 \
  --shard-size 500
```

- **Security**: `DISCORD_BOT_TOKEN` is read exclusively from the `DISCORD_BOT_TOKEN` environment variable. It is never written to `checkpoint.json`, shard files, or stdout/stderr logs.
- **Pagination**: Fetches `GET https://discord.com/api/v10/channels/{channel_id}/messages?limit=100&before={before_id}` backwards through channel history and persists `before_id` in `checkpoint.json` for crash-safe resumption.

### 2. Offline JSON Export (`--mode export`)

If you already have a Discord channel export JSON file (e.g. from DiscordChatExporter, either `{"messages": [...]}` or a top-level JSON array `[...]`), stream it into identical `GLXB` v1 `.jsonb` shards without any network calls or bot token:

```bash
python3 -m discord_crawler.crawler \
  --mode export \
  --input /path/to/channel_export.json \
  --guild-id 662267976984297473 \
  --channel-id 1054958023698825266 \
  --out-dir .dreambees-local/discord_shards/1054958023698825266 \
  --shard-size 500
```

---

## Rate-Limit & Retry Handling

- **Proactive bucket pacing**: When `X-RateLimit-Remaining` reaches `0`, the crawler sleeps for `X-RateLimit-Reset-After` seconds (plus a small jitter) before the next request.
- **HTTP 429 (`Too Many Requests`)**: Parses `retry_after` from the JSON response body (falling back to the `Retry-After` header) and sleeps before retrying.
- **Transient 5xx / network errors**: Retries with bounded exponential backoff and jitter.
- **Graceful shutdown**: `SIGINT` / `SIGTERM` flushes buffered media records, `seen_ids.txt`, and `checkpoint.json` atomically before exiting.

---

## Inspecting & Backing Up Shards

Each output directory (default `.dreambees-local/discord_shards/1054958023698825266/`) contains:

- `shard_0000.jsonb`, `shard_0001.jsonb`, ... — `GLXB` v1 binary shards (`b"GLXB"` magic + `<HI(1, count)` + `[<I(len) + utf8_json]`)
- `checkpoint.json` — resumable cursor (`before_id`, `total_messages`, `total_media`, `shards_written`, `completed`)
- `seen_ids.txt` — `fcntl.flock`-protected deduplication ledger

### Inspect a shard

```bash
python3 -c '
import json, struct, sys
data = open(sys.argv[1], "rb").read()
assert data[:4] == b"GLXB"
ver, count = struct.unpack_from("<HI", data, 4)
pos = 10
print(f"GLXB v{ver}, records={count}")
for i in range(min(3, count)):
    (n,) = struct.unpack_from("<I", data, pos); pos += 4
    rec = json.loads(data[pos:pos+n]); pos += n
    print(json.dumps(rec, indent=2))
' .dreambees-local/discord_shards/1054958023698825266/shard_0000.jsonb
```

### Backup

Copy or sync the shard directory (`.dreambees-local/discord_shards/<channel_id>/`) to durable storage; all shard writes and checkpoint updates use atomic `tmp + fsync + os.replace`.
