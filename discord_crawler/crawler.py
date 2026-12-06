#!/usr/bin/env python3
"""Resumable Discord channel media crawler writing GLXB v1 sharded JSONB files.

Supports:
- `--mode api`: Discord REST API v10 (`DISCORD_BOT_TOKEN` env var, rate-limit & 429/5xx backoff)
- `--mode export`: Offline Discord JSON export ingestion (`{"messages": [...]}` or `[...]`)
"""

import argparse
import http.client
import json
import os
import random
import signal
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from discord_crawler.extractor import extract_media_from_message
from discord_crawler.storage import (
    atomic_write_bytes,
    atomic_write_text,
    encode_jsonb_shard,
    load_seen,
    save_seen,
)

DEFAULT_GUILD_ID = "662267976984297473"
DEFAULT_CHANNEL_ID = "1054958023698825266"
DEFAULT_OUT_DIR = f".dreambees-local/discord_shards/{DEFAULT_CHANNEL_ID}"
DISCORD_API_BASE = "https://discord.com/api/v10"
TRANSIENT_HTTP_CODES = {408, 425, 500, 502, 503, 504}

_STOP_REQUESTED = False


def _handle_signal(_signum, _frame):
    global _STOP_REQUESTED
    _STOP_REQUESTED = True


def fetch_channel_messages_page(
    channel_id: str,
    token: str,
    before_id: str | None = None,
    limit: int = 100,
    max_retries: int = 5,
) -> tuple[list[dict], float | None]:
    """Fetch up to `limit` messages before `before_id` from Discord REST API v10.

    Returns (messages, rate_limit_sleep_secs). Never logs or stores `token`.
    """
    params = {"limit": str(limit)}
    if before_id:
        params["before"] = str(before_id)
    url = f"{DISCORD_API_BASE}/channels/{channel_id}/messages?{urllib.parse.urlencode(params)}"

    last_err: Exception | None = None
    for attempt in range(max_retries + 1):
        req = urllib.request.Request(
            url,
            headers={
                "Authorization": f"Bot {token}",
                "Accept": "application/json",
                "User-Agent": "DiscordBot (https://github.com/dreambees-alpha, 1.0)",
            },
            method="GET",
        )
        try:
            with urllib.request.urlopen(req, timeout=25) as resp:
                raw = resp.read()
                remaining = resp.headers.get("X-RateLimit-Remaining")
                reset_after = resp.headers.get("X-RateLimit-Reset-After")
                sleep_secs: float | None = None
                if remaining is not None and remaining.strip() == "0" and reset_after:
                    try:
                        sleep_secs = max(0.0, float(reset_after)) + 0.05
                    except ValueError:
                        sleep_secs = 1.0
                data = json.loads(raw.decode("utf-8"))
                if not isinstance(data, list):
                    raise RuntimeError(f"Unexpected Discord API response type: {type(data).__name__}")
                return data, sleep_secs
        except urllib.error.HTTPError as e:
            last_err = e
            body_bytes = b""
            try:
                body_bytes = e.read()
            except Exception:
                pass
            if e.code == 429:
                if attempt == max_retries:
                    raise
                retry_after = 1.0
                try:
                    payload = json.loads(body_bytes.decode("utf-8"))
                    if isinstance(payload, dict) and "retry_after" in payload:
                        retry_after = float(payload["retry_after"])
                except Exception:
                    hdr = e.headers.get("Retry-After") if e.headers else None
                    if hdr:
                        try:
                            retry_after = float(hdr)
                        except ValueError:
                            pass
                time.sleep(min(60.0, max(0.1, retry_after)) + 0.1)
                continue
            if e.code not in TRANSIENT_HTTP_CODES or attempt == max_retries:
                raise RuntimeError(
                    f"Discord API HTTP {e.code} for channel {channel_id}"
                ) from None
            delay = min(30.0, (1.0 * (2**attempt)) * random.uniform(0.6, 1.3))
            time.sleep(delay)
        except (urllib.error.URLError, TimeoutError, http.client.HTTPException, OSError) as e:
            last_err = e
            if attempt == max_retries:
                raise
            delay = min(30.0, (1.0 * (2**attempt)) * random.uniform(0.6, 1.3))
            time.sleep(delay)

    raise RuntimeError(f"Discord API fetch failed after retries: {last_err}")


def load_export_messages(input_path: Path) -> list[dict]:
    """Load messages from a Discord JSON export (`{"messages": [...]}` or `[...]`)."""
    raw = json.loads(input_path.read_text(encoding="utf-8"))
    if isinstance(raw, dict) and isinstance(raw.get("messages"), list):
        return raw["messages"]
    if isinstance(raw, list):
        return raw
    raise ValueError(f"Unsupported Discord export JSON structure in {input_path}")


def main() -> int:
    signal.signal(signal.SIGINT, _handle_signal)
    signal.signal(signal.SIGTERM, _handle_signal)

    parser = argparse.ArgumentParser(
        description="Resumable Discord channel media crawler writing GLXB v1 sharded JSONB files"
    )
    parser.add_argument("--guild-id", default=DEFAULT_GUILD_ID)
    parser.add_argument("--channel-id", default=DEFAULT_CHANNEL_ID)
    parser.add_argument("--mode", choices=["api", "export"], default="api")
    parser.add_argument("--input", default=None, help="Path to Discord JSON export (required for --mode export)")
    parser.add_argument("--out-dir", default=DEFAULT_OUT_DIR)
    parser.add_argument("--max-pages", type=int, default=0, help="0 = crawl until exhausted")
    parser.add_argument("--shard-size", type=int, default=500)
    parser.add_argument("--max-retries", type=int, default=5)
    args = parser.parse_args()

    out_dir = Path(args.out_dir)
    out_dir.mkdir(parents=True, exist_ok=True)
    ckpt_path = out_dir / "checkpoint.json"
    seen_path = out_dir / "seen_ids.txt"

    before_id: str | None = None
    total_messages = 0
    total_media = 0
    shards_written = 0
    completed = False

    if ckpt_path.exists():
        ckpt = json.loads(ckpt_path.read_text(encoding="utf-8"))
        before_id = ckpt.get("before_id")
        total_messages = ckpt.get("total_messages", 0)
        total_media = ckpt.get("total_media", 0)
        shards_written = ckpt.get("shards_written", 0)
        completed = ckpt.get("completed", False)

    seen = load_seen(seen_path)
    buffer: list[dict] = []
    pages_done = 0

    def save_checkpoint(is_done: bool) -> None:
        save_seen(seen_path, seen)
        atomic_write_text(
            ckpt_path,
            json.dumps(
                {
                    "guild_id": args.guild_id,
                    "channel_id": args.channel_id,
                    "mode": args.mode,
                    "before_id": before_id,
                    "total_messages": total_messages,
                    "total_media": total_media,
                    "shards_written": shards_written,
                    "completed": is_done,
                },
                indent=2,
            ),
        )

    def flush_full_shards() -> None:
        nonlocal shards_written, buffer
        while len(buffer) >= args.shard_size:
            chunk = buffer[: args.shard_size]
            buffer = buffer[args.shard_size :]
            atomic_write_bytes(
                out_dir / f"shard_{shards_written:04d}.jsonb",
                encode_jsonb_shard(chunk),
            )
            shards_written += 1

    if args.mode == "export":
        if not args.input:
            print(
                "Error: --input <export.json> is required when --mode export is used.",
                file=sys.stderr,
            )
            return 2
        input_path = Path(args.input)
        if not input_path.exists():
            print(f"Error: export file not found: {input_path}", file=sys.stderr)
            return 2

        messages = load_export_messages(input_path)
        for msg in messages:
            if _STOP_REQUESTED:
                break
            total_messages += 1
            items = extract_media_from_message(msg, args.guild_id, args.channel_id, seen)
            if items:
                buffer.extend(items)
                total_media += len(items)
                flush_full_shards()
        if not _STOP_REQUESTED:
            completed = True
    else:
        token = os.environ.get("DISCORD_BOT_TOKEN", "").strip()
        if not token:
            print(
                "Error: DISCORD_BOT_TOKEN environment variable is not set.\n"
                "Export a Discord bot token with VIEW_CHANNEL and READ_MESSAGE_HISTORY permissions:\n"
                "  export DISCORD_BOT_TOKEN='<your-bot-token>'\n"
                "Or use --mode export --input <export.json> for an offline Discord JSON export.",
                file=sys.stderr,
            )
            return 2

        if completed:
            print(
                json.dumps(
                    {
                        "guild_id": args.guild_id,
                        "channel_id": args.channel_id,
                        "mode": args.mode,
                        "pages_fetched_this_run": 0,
                        "total_messages": total_messages,
                        "total_media": total_media,
                        "shards_written": shards_written,
                        "completed": True,
                        "out_dir": str(out_dir),
                    },
                    indent=2,
                )
            )
            return 0

        while not _STOP_REQUESTED:
            if args.max_pages > 0 and pages_done >= args.max_pages:
                break
            messages, rate_limit_sleep = fetch_channel_messages_page(
                args.channel_id,
                token,
                before_id=before_id,
                limit=100,
                max_retries=args.max_retries,
            )
            if not messages:
                completed = True
                break

            total_messages += len(messages)
            for msg in messages:
                items = extract_media_from_message(msg, args.guild_id, args.channel_id, seen)
                if items:
                    buffer.extend(items)
                    total_media += len(items)
            flush_full_shards()

            oldest_id = messages[-1].get("id")
            if oldest_id is not None:
                before_id = str(oldest_id)
            pages_done += 1

            if len(messages) < 100:
                completed = True
                save_checkpoint(True)
                break
            save_checkpoint(False)

            if rate_limit_sleep and not _STOP_REQUESTED:
                time.sleep(rate_limit_sleep)

        if not _STOP_REQUESTED and args.max_pages == 0:
            completed = True

    if buffer:
        atomic_write_bytes(
            out_dir / f"shard_{shards_written:04d}.jsonb",
            encode_jsonb_shard(buffer),
        )
        shards_written += 1
        buffer.clear()

    save_checkpoint(completed)
    print(
        json.dumps(
            {
                "guild_id": args.guild_id,
                "channel_id": args.channel_id,
                "mode": args.mode,
                "pages_fetched_this_run": pages_done,
                "total_messages": total_messages,
                "total_media": total_media,
                "shards_written": shards_written,
                "completed": completed,
                "interrupted": _STOP_REQUESTED,
                "out_dir": str(out_dir),
            },
            indent=2,
        )
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
