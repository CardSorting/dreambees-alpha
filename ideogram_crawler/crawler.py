#!/usr/bin/env python3
# [LAYER: UI]
"""Resumable Ideogram.ai explore feed crawler writing GLXB v1 sharded JSONB files.

Supports:
- `--mode api`: Ideogram explore feed API (`IDEOGRAM_AUTH_TOKEN` / `IDEOGRAM_COOKIE` optional)
- `--mode export`: Offline JSON feed export (`{"assets": [...]}` or `[...]`)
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

from ideogram_crawler.extractor import extract_media_from_asset
from ideogram_crawler.storage import (
    atomic_write_bytes,
    atomic_write_text,
    encode_jsonb_shard,
    load_seen,
    save_seen,
)

DEFAULT_OUT_DIR = ".dreambees-local/ideogram_shards/explore"
IDEOGRAM_EXPLORE_URL = "https://ideogram.ai/api/v2/feeds/explore"
TRANSIENT_HTTP_CODES = {408, 425, 429, 500, 502, 503, 504}

_STOP_REQUESTED = False


def _handle_signal(_signum, _frame):
    global _STOP_REQUESTED
    _STOP_REQUESTED = True


def _extract_feed_page(payload) -> tuple[list[dict], str | None]:
    if isinstance(payload, list):
        return payload, None
    if not isinstance(payload, dict):
        return [], None
    items = (
        payload.get("assets")
        or payload.get("responses")
        or payload.get("items")
        or payload.get("data")
        or []
    )
    if not isinstance(items, list):
        items = []
    next_cursor = payload.get("next_cursor") or payload.get("cursor")
    if next_cursor is None and isinstance(payload.get("pagination"), dict):
        next_cursor = payload["pagination"].get("next_cursor")
    return items, (str(next_cursor) if next_cursor is not None else None)


def fetch_explore_page(
    cursor: str | None = None,
    auth_token: str = "",
    cookie: str = "",
    max_retries: int = 5,
    sort: str | None = None,
    category: str | None = None,
) -> tuple[list[dict], str | None]:
    """Fetch one page from Ideogram explore feed API with backoff on 429/5xx."""
    params: dict[str, str] = {}
    if sort:
        params["sort"] = sort
    if category:
        params["category"] = category
    if cursor:
        params["cursor"] = cursor
    url = f"{IDEOGRAM_EXPLORE_URL}?{urllib.parse.urlencode(params)}" if params else IDEOGRAM_EXPLORE_URL

    headers = {
        "Accept": "application/json",
        "User-Agent": "Mozilla/5.0",
    }
    if auth_token:
        headers["Authorization"] = f"Bearer {auth_token}"
    if cookie:
        headers["Cookie"] = cookie

    last_err: Exception | None = None
    for attempt in range(max_retries + 1):
        req = urllib.request.Request(url, headers=headers, method="GET")
        try:
            with urllib.request.urlopen(req, timeout=25) as resp:
                raw = resp.read()
            payload = json.loads(raw.decode("utf-8"))
            return _extract_feed_page(payload)
        except urllib.error.HTTPError as e:
            last_err = e
            if e.code not in TRANSIENT_HTTP_CODES or attempt == max_retries:
                raise RuntimeError(f"Ideogram API HTTP {e.code}") from None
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

    raise RuntimeError(f"Ideogram API fetch failed after retries: {last_err}")


def load_export_assets(input_path: Path) -> list[dict]:
    """Load assets from an Ideogram JSON export (`{"assets": [...]}` or `[...]`)."""
    raw = json.loads(input_path.read_text(encoding="utf-8"))
    if isinstance(raw, dict):
        items = raw.get("assets") or raw.get("responses") or raw.get("items") or raw.get("data")
        if isinstance(items, list):
            return items
    if isinstance(raw, list):
        return raw
    raise ValueError(f"Unsupported Ideogram export JSON structure in {input_path}")


def main() -> int:
    signal.signal(signal.SIGINT, _handle_signal)
    signal.signal(signal.SIGTERM, _handle_signal)

    parser = argparse.ArgumentParser(
        description="Resumable Ideogram.ai explore crawler writing GLXB v1 sharded JSONB files"
    )
    parser.add_argument("--mode", choices=["api", "export"], default="api")
    parser.add_argument("--input", default=None, help="Path to Ideogram JSON export (required for --mode export)")
    parser.add_argument("--out-dir", default=DEFAULT_OUT_DIR)
    parser.add_argument("--max-pages", type=int, default=50)
    parser.add_argument("--shard-size", type=int, default=500)
    parser.add_argument("--delay-ms", type=int, default=100)
    parser.add_argument("--max-retries", type=int, default=5)
    parser.add_argument("--sort", default=None, choices=["recent", "top"])
    parser.add_argument("--category", default=None, help="Optional explore category (e.g. poster, t-shirt, logo, marketing)")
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

        assets = load_export_assets(input_path)
        for item in assets:
            if _STOP_REQUESTED:
                break
            rec = extract_media_from_asset(item, seen)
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

        auth_token = os.environ.get("IDEOGRAM_AUTH_TOKEN", "").strip()
        cookie = os.environ.get("IDEOGRAM_COOKIE", "").strip()

        while not _STOP_REQUESTED:
            if args.max_pages > 0 and pages_done >= args.max_pages:
                break
            items, new_cursor = fetch_explore_page(
                cursor=next_cursor,
                auth_token=auth_token,
                cookie=cookie,
                max_retries=args.max_retries,
                sort=args.sort,
                category=args.category,
            )
            if not items:
                completed = True
                break

            for item in items:
                rec = extract_media_from_asset(item, seen)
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
