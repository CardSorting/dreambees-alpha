#!/usr/bin/env python3
"""Resumable Civitai /api/v1/images crawler writing GLXB v1 sharded JSONB files.

Supports:
- `--mode api`: Civitai images API (`CIVITAI_API_TOKEN` optional)
- `--mode export`: Offline JSON export (`{"items": [...]}` or `[...]`)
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

from civitai_crawler.extractor import extract_media_from_item
from civitai_crawler.storage import (
    atomic_write_bytes,
    atomic_write_text,
    encode_jsonb_shard,
    load_seen,
    save_seen,
)

DEFAULT_OUT_DIR = ".dreambees-local/civitai_shards/images"
CIVITAI_IMAGES_URL = "https://civitai.com/api/v1/images"
TRANSIENT_HTTP_CODES = {408, 425, 429, 500, 502, 503, 504}

_STOP_REQUESTED = False


def _handle_signal(_signum, _frame):
    global _STOP_REQUESTED
    _STOP_REQUESTED = True


def _extract_images_page(payload) -> tuple[list[dict], str | None]:
    if isinstance(payload, list):
        return payload, None
    if not isinstance(payload, dict):
        return [], None
    items = payload.get("items") or []
    if not isinstance(items, list):
        items = []
    meta = payload.get("metadata")
    next_cursor = meta.get("nextCursor") if isinstance(meta, dict) else None
    return items, (str(next_cursor) if next_cursor is not None else None)


def fetch_civitai_images_page(
    limit: int = 100,
    nsfw: str = "None",
    sort: str = "Newest",
    cursor: str | None = None,
    api_token: str = "",
    max_retries: int = 5,
) -> tuple[list[dict], str | None]:
    """Fetch one page from Civitai /api/v1/images with backoff on 429/5xx."""
    params: dict[str, str] = {
        "limit": str(limit),
        "nsfw": nsfw,
        "sort": sort,
    }
    if cursor:
        params["cursor"] = cursor
    url = f"{CIVITAI_IMAGES_URL}?{urllib.parse.urlencode(params)}"

    headers = {
        "Accept": "application/json",
        "User-Agent": "Mozilla/5.0",
    }
    if api_token:
        headers["Authorization"] = f"Bearer {api_token}"

    last_err: Exception | None = None
    for attempt in range(max_retries + 1):
        req = urllib.request.Request(url, headers=headers, method="GET")
        try:
            with urllib.request.urlopen(req, timeout=25) as resp:
                raw = resp.read()
            payload = json.loads(raw.decode("utf-8"))
            return _extract_images_page(payload)
        except urllib.error.HTTPError as e:
            last_err = e
            if e.code not in TRANSIENT_HTTP_CODES or attempt == max_retries:
                raise RuntimeError(f"Civitai API HTTP {e.code}") from None
            retry_after = e.headers.get("Retry-After") if e.headers else None
            if e.code == 429 and retry_after:
                try:
                    delay = min(60.0, max(0.5, float(retry_after))) + random.uniform(0.1, 0.5)
                except ValueError:
                    delay = min(30.0, (1.0 * (2**attempt)) * random.uniform(0.6, 1.3))
            else:
                delay = min(30.0, (1.0 * (2**attempt)) * random.uniform(0.6, 1.3))
            time.sleep(delay)
        except (urllib.error.URLError, TimeoutError, http.client.HTTPException, OSError) as e:
            last_err = e
            if attempt == max_retries:
                raise
            delay = min(30.0, (1.0 * (2**attempt)) * random.uniform(0.6, 1.3))
            time.sleep(delay)

    raise RuntimeError(f"Civitai API fetch failed after retries: {last_err}")


def load_export_items(input_path: Path) -> list[dict]:
    """Load items from a Civitai JSON export (`{"items": [...]}` or `[...]`)."""
    raw = json.loads(input_path.read_text(encoding="utf-8"))
    if isinstance(raw, dict) and isinstance(raw.get("items"), list):
        return raw["items"]
    if isinstance(raw, list):
        return raw
    raise ValueError(f"Unsupported Civitai export JSON structure in {input_path}")


def main() -> int:
    signal.signal(signal.SIGINT, _handle_signal)
    signal.signal(signal.SIGTERM, _handle_signal)

    parser = argparse.ArgumentParser(
        description="Resumable Civitai /api/v1/images crawler writing GLXB v1 sharded JSONB files"
    )
    parser.add_argument("--mode", choices=["api", "export"], default="api")
    parser.add_argument("--input", default=None, help="Path to Civitai JSON export (required for --mode export)")
    parser.add_argument("--out-dir", default=DEFAULT_OUT_DIR)
    parser.add_argument("--limit", type=int, default=100)
    parser.add_argument("--nsfw", default="None")
    parser.add_argument("--sort", choices=["Most Reactions", "Most Comments", "Newest"], default="Newest")
    parser.add_argument("--max-pages", type=int, default=50)
    parser.add_argument("--shard-size", type=int, default=500)
    parser.add_argument("--delay-ms", type=int, default=150)
    parser.add_argument("--max-retries", type=int, default=5)
    args = parser.parse_args()

    out_dir = Path(args.out_dir)
    out_dir.mkdir(parents=True, exist_ok=True)
    ckpt_path = out_dir / "checkpoint.json"
    seen_path = out_dir / "seen_ids.txt"

    next_cursor: str | None = None
    total_pages = 0
    total_media = 0
    shards_written = 0
    completed = False

    if ckpt_path.exists():
        ckpt = json.loads(ckpt_path.read_text(encoding="utf-8"))
        next_cursor = ckpt.get("next_cursor")
        total_pages = ckpt.get("total_pages", 0)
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
                    "mode": args.mode,
                    "next_cursor": next_cursor,
                    "total_pages": total_pages,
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

        items = load_export_items(input_path)
        for item in items:
            if _STOP_REQUESTED:
                break
            rec = extract_media_from_item(item, seen)
            if rec is not None:
                buffer.append(rec)
                total_media += 1
                flush_full_shards()
        total_pages += 1
        if not _STOP_REQUESTED:
            completed = True
    else:
        if completed:
            print(
                json.dumps(
                    {
                        "mode": args.mode,
                        "pages_fetched_this_run": 0,
                        "total_pages": total_pages,
                        "total_media": total_media,
                        "shards_written": shards_written,
                        "completed": True,
                        "out_dir": str(out_dir),
                    },
                    indent=2,
                )
            )
            return 0

        api_token = os.environ.get("CIVITAI_API_TOKEN", "").strip()

        while not _STOP_REQUESTED:
            if args.max_pages > 0 and pages_done >= args.max_pages:
                break
            items, new_cursor = fetch_civitai_images_page(
                limit=args.limit,
                nsfw=args.nsfw,
                sort=args.sort,
                cursor=next_cursor,
                api_token=api_token,
                max_retries=args.max_retries,
            )
            if not items:
                completed = True
                break

            for item in items:
                rec = extract_media_from_item(item, seen)
                if rec is not None:
                    buffer.append(rec)
                    total_media += 1
            flush_full_shards()

            pages_done += 1
            total_pages += 1
            next_cursor = new_cursor
            if not next_cursor:
                completed = True
                save_checkpoint(True)
                break
            save_checkpoint(False)

            if args.delay_ms > 0 and not _STOP_REQUESTED:
                time.sleep(args.delay_ms / 1000.0)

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
                "mode": args.mode,
                "pages_fetched_this_run": pages_done,
                "total_pages": total_pages,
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
