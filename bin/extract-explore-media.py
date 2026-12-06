#!/usr/bin/env python3
# [LAYER: UI]
"""Extract media directly from Mage.space /explore (featured + recent) into GLXB v1 JSONB shards."""

import argparse
import base64
import fcntl
import json
import time
import urllib.parse
from importlib.machinery import SourceFileLoader
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
crawl_mod = SourceFileLoader("crawl_mage", str(ROOT / "bin" / "crawl-mage-jsonb.py")).load_module()
discover_mod = SourceFileLoader("discover_mage", str(ROOT / "bin" / "discover-mage-accounts.py")).load_module()

RESIZE_EXTENSIONS = (".webp", ".jpg", ".jpeg", ".png")


def decode_resize_url(url: str) -> str:
    """Decode resize.mage.space/plain/.../<base64>.<ext> into the underlying CDN URL."""
    if not isinstance(url, str):
        return url
    stripped = url.strip()
    parsed = urllib.parse.urlparse(stripped)
    if parsed.netloc.lower() != "resize.mage.space":
        return stripped
    segment = parsed.path.rstrip("/").rsplit("/", 1)[-1]
    lower_seg = segment.lower()
    for ext in RESIZE_EXTENSIONS:
        if lower_seg.endswith(ext):
            segment = segment[: -len(ext)]
            break
    if not segment:
        return stripped
    b64 = segment.replace("-", "+").replace("_", "/")
    b64 += "=" * (-len(b64) % 4)
    try:
        decoded = base64.b64decode(b64, validate=True).decode("utf-8").strip()
    except Exception:
        return stripped
    if decoded.startswith("https://") or decoded.startswith("http://"):
        return decoded
    return stripped


def load_seen_locked(path: Path) -> tuple[set[str], set[str]]:
    """Load seen image_ids and content_hashes under fcntl.flock."""
    if not path.exists():
        return set(), set()
    lock_path = path.with_name(f".{path.name}.lock")
    lock_path.parent.mkdir(parents=True, exist_ok=True)
    with lock_path.open("a+", encoding="utf-8") as lf:
        fcntl.flock(lf.fileno(), fcntl.LOCK_SH)
        try:
            return crawl_mod.load_seen_file(path)
        finally:
            fcntl.flock(lf.fileno(), fcntl.LOCK_UN)


def next_shard_index(out_dir: Path) -> int:
    existing = sorted(out_dir.glob("shard_*.jsonb"))
    if not existing:
        return 0
    max_idx = -1
    for p in existing:
        stem = p.stem
        if stem.startswith("shard_"):
            try:
                max_idx = max(max_idx, int(stem.split("_", 1)[1]))
            except ValueError:
                pass
    return max_idx + 1


def main() -> None:
    parser = argparse.ArgumentParser(description="Extract /explore media directly into JSONB shards")
    parser.add_argument("--max-pages", type=int, default=40, help="Max pages per order_by (featured, recent)")
    parser.add_argument("--delay-ms", type=int, default=50)
    parser.add_argument("--shard-size", type=int, default=500)
    parser.add_argument("--out-dir", default=str(ROOT / ".dreambees-local" / "crawl_shards" / "_explore_direct"))
    parser.add_argument("--seen-db", default=str(ROOT / ".dreambees-local" / "seen_image_ids.txt"))
    args = parser.parse_args()

    out_dir = Path(args.out_dir)
    out_dir.mkdir(parents=True, exist_ok=True)
    seen_db_path = Path(args.seen_db)
    cursor_path = out_dir / "cursor.json"

    cursors = {"featured": 0, "recent": 0, "next_shard_idx": 0}
    if cursor_path.exists():
        try:
            loaded = json.loads(cursor_path.read_text(encoding="utf-8"))
            if isinstance(loaded, dict):
                cursors["featured"] = int(loaded.get("featured", 0))
                cursors["recent"] = int(loaded.get("recent", 0))
                cursors["next_shard_idx"] = int(loaded.get("next_shard_idx", 0))
        except Exception:
            pass

    seen_image_ids, seen_hashes = load_seen_locked(seen_db_path)
    seen_urls: set[str] = set()
    pending_global_ids: set[str] = set()
    pending_global_hashes: set[str] = set()
    stats = {"skipped_duplicates": 0}

    shard_idx = max(cursors["next_shard_idx"], next_shard_index(out_dir))
    shards_written = 0
    buffer: list[dict] = []
    new_media_found = 0
    pages_fetched = {"featured": 0, "recent": 0}
    exhausted_flags = {"featured": False, "recent": False}

    def save_cursors() -> None:
        cursors["next_shard_idx"] = shard_idx
        crawl_mod.atomic_write_text(cursor_path, json.dumps(cursors, indent=2))

    def flush_shards(flush_all: bool = False) -> None:
        nonlocal shard_idx, shards_written, buffer
        while len(buffer) >= args.shard_size or (flush_all and buffer):
            take = args.shard_size if len(buffer) >= args.shard_size else len(buffer)
            chunk = buffer[:take]
            buffer = buffer[take:]
            shard_path = out_dir / f"shard_{shard_idx:04d}.jsonb"
            crawl_mod.atomic_write_bytes(shard_path, crawl_mod.encode_jsonb_shard(chunk))
            shard_idx += 1
            shards_written += 1

    for order_by in ("featured", "recent"):
        offset = int(cursors.get(order_by, 0))
        for _ in range(args.max_pages):
            posts = discover_mod.fetch_explore_page(order_by, offset, discover_mod.PAGE_LIMIT)
            if not posts:
                exhausted_flags[order_by] = True
                break
            pages_fetched[order_by] += 1
            for post in posts:
                if not isinstance(post, dict):
                    continue
                creator = post.get("creator") if isinstance(post.get("creator"), dict) else {}
                username = str(creator.get("username") or creator.get("uid") or "unknown").strip() or "unknown"
                media_list = post.get("media")
                if isinstance(media_list, list) and media_list:
                    for media in media_list:
                        if isinstance(media, dict) and isinstance(media.get("url"), str):
                            media["url"] = decode_resize_url(media["url"])
                    target_post = post
                elif isinstance(post.get("url"), str):
                    post["url"] = decode_resize_url(post["url"])
                    target_post = {
                        "id": post.get("post_id") or post.get("id", ""),
                        "tags": post.get("tags") if isinstance(post.get("tags"), list) else [],
                        "media": [post],
                    }
                else:
                    continue
                reqs = crawl_mod.post_to_requests(
                    target_post,
                    username,
                    seen_urls,
                    seen_image_ids=seen_image_ids,
                    seen_hashes=seen_hashes,
                    pending_global_ids=pending_global_ids,
                    pending_global_hashes=pending_global_hashes,
                    stats=stats,
                )
                if reqs:
                    buffer.extend(reqs)
                    new_media_found += len(reqs)
                    flush_shards(flush_all=False)
            offset += len(posts)
            if len(posts) < discover_mod.PAGE_LIMIT:
                exhausted_flags[order_by] = True
                break
            if args.delay_ms > 0:
                time.sleep(args.delay_ms / 1000.0)
        cursors[order_by] = 0 if exhausted_flags[order_by] else offset

    flush_shards(flush_all=True)
    crawl_mod.merge_global_seen_db(seen_db_path, pending_global_ids, pending_global_hashes)
    save_cursors()

    print(
        json.dumps(
            {
                "new_media_found": new_media_found,
                "skipped_already_backed_up": stats["skipped_duplicates"],
                "shards_written": shards_written,
                "cursors": {"featured": cursors["featured"], "recent": cursors["recent"]},
                "exhausted": exhausted_flags,
                "pages_fetched": pages_fetched,
                "out_dir": str(out_dir),
            },
            indent=2,
        )
    )


if __name__ == "__main__":
    main()
