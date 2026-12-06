#!/usr/bin/env python3
# [LAYER: UI]
"""Resumable, crash-safe Mage.space profile crawler writing GLXB v1 sharded JSONB files.

Hardened with:
- Atomic file writes (tmp + fsync + os.replace) for shards and checkpoints
- Exponential backoff with jitter on transient HTTP 429/5xx/network errors
- Graceful SIGINT/SIGTERM buffer & checkpoint flush
- URL validation and cross-resume / cross-post deduplication via image_id and content_hash
"""

import argparse
import fcntl
import http.client
import json
import os
import random
import signal
import struct
import sys
import threading
import time
import urllib.error
import urllib.parse
import urllib.request
import uuid
from pathlib import Path

JSONB_MAGIC = b"GLXB"
JSONB_VERSION = 1
NEXT_ACTION = "7f8e4bcfc5cacfc7761ca25ad3c797a7a96959e098"
DEFAULT_UID = "1U71w3GBRtUPjvYaRra43GOYyYl2"
TRANSIENT_HTTP_CODES = {408, 425, 429, 500, 502, 503, 504}

_STOP_REQUESTED = False


def _handle_signal(_signum, _frame):
    global _STOP_REQUESTED
    _STOP_REQUESTED = True


def _fsync_dir(directory: Path) -> None:
    try:
        fd = os.open(str(directory), os.O_RDONLY)
        try:
            os.fsync(fd)
        finally:
            os.close(fd)
    except OSError:
        pass


def atomic_write_bytes(path: Path, data: bytes) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.with_name(
        f".{path.name}.tmp.{os.getpid()}.{threading.get_ident()}.{uuid.uuid4().hex[:8]}"
    )
    try:
        with tmp.open("wb") as f:
            f.write(data)
            f.flush()
            os.fsync(f.fileno())
        os.replace(tmp, path)
        _fsync_dir(path.parent)
    except BaseException:
        try:
            if tmp.exists():
                tmp.unlink()
        except OSError:
            pass
        raise


def atomic_write_text(path: Path, text: str) -> None:
    atomic_write_bytes(path, text.encode("utf-8"))


def extract_image_id(url: str) -> str | None:
    """Extract image_id from a Mage.space CDN URL."""
    if not isinstance(url, str):
        return None
    path = urllib.parse.urlparse(url.strip()).path
    segments = [s for s in path.split("/") if s]
    if len(segments) >= 4 and segments[0] == "creations" and segments[2] == "image":
        filename = segments[3]
        image_id = filename.rsplit(".", 1)[0] if "." in filename else filename
        return image_id or None
    if "/image/" in path:
        filename = path.rsplit("/image/", 1)[-1].split("/", 1)[0]
        image_id = filename.rsplit(".", 1)[0] if "." in filename else filename
        return image_id or None
    return None


def load_seen_file(path: Path) -> tuple[set[str], set[str]]:
    """Load persisted image_ids and content_hashes from a seen_ids file."""
    image_ids: set[str] = set()
    hashes: set[str] = set()
    if not path.exists():
        return image_ids, hashes
    for raw_line in path.read_text(encoding="utf-8").splitlines():
        line = raw_line.strip()
        if not line or line.startswith("#"):
            continue
        if line.startswith("id:"):
            val = line[3:].strip()
            if val:
                image_ids.add(val)
        elif line.startswith("hash:"):
            val = line[5:].strip()
            if val:
                hashes.add(val)
        else:
            image_ids.add(line)
    return image_ids, hashes


def format_seen_lines(image_ids: set[str], hashes: set[str]) -> str:
    lines = [f"id:{item}" for item in sorted(image_ids)]
    lines.extend(f"hash:{item}" for item in sorted(hashes))
    return ("\n".join(lines) + "\n") if lines else ""


def merge_global_seen_db(path: Path, new_ids: set[str], new_hashes: set[str]) -> None:
    """Atomically merge newly seen image_ids and content_hashes into global seen DB."""
    if not new_ids and not new_hashes:
        return
    path.parent.mkdir(parents=True, exist_ok=True)
    lock_path = path.with_name(f".{path.name}.lock")
    with lock_path.open("a+", encoding="utf-8") as lf:
        fcntl.flock(lf.fileno(), fcntl.LOCK_EX)
        try:
            existing_ids, existing_hashes = load_seen_file(path)
            merged_ids = existing_ids | new_ids
            merged_hashes = existing_hashes | new_hashes
            if len(merged_ids) != len(existing_ids) or len(merged_hashes) != len(existing_hashes):
                atomic_write_text(path, format_seen_lines(merged_ids, merged_hashes))
        finally:
            fcntl.flock(lf.fileno(), fcntl.LOCK_UN)


def parse_rsc_stream(raw_bytes: bytes) -> dict:
    """Parse Next.js RSC text/x-component stream into {chunk_id: value}."""
    chunks = {}
    pos = 0
    n = len(raw_bytes)
    while pos < n:
        colon = raw_bytes.find(b":", pos)
        if colon == -1:
            break
        chunk_id = raw_bytes[pos:colon].decode("utf-8", errors="replace")
        pos = colon + 1
        if pos >= n:
            break
        if raw_bytes[pos : pos + 1] == b"T":
            comma = raw_bytes.find(b",", pos + 1)
            if comma == -1:
                break
            hex_len = raw_bytes[pos + 1 : comma].decode("ascii", errors="replace")
            try:
                byte_len = int(hex_len, 16)
            except ValueError:
                break
            start = comma + 1
            text_val = raw_bytes[start : start + byte_len].decode("utf-8", errors="replace")
            chunks[chunk_id] = text_val
            pos = start + byte_len
            if pos < n and raw_bytes[pos : pos + 1] == b"\n":
                pos += 1
        else:
            nl = raw_bytes.find(b"\n", pos)
            if nl == -1:
                nl = n
            line = raw_bytes[pos:nl].decode("utf-8", errors="replace").strip()
            pos = nl + 1
            if not line:
                continue
            try:
                chunks[chunk_id] = json.loads(line)
            except json.JSONDecodeError:
                chunks[chunk_id] = line
    return chunks


def resolve_refs(val, chunks: dict, depth: int = 0):
    if depth > 12:
        return val
    if isinstance(val, str):
        if val == "$undefined":
            return None
        if val.startswith("$") and len(val) > 1:
            ref_id = val[1:]
            if ref_id in chunks:
                return resolve_refs(chunks[ref_id], chunks, depth + 1)
        return val
    if isinstance(val, list):
        return [resolve_refs(x, chunks, depth + 1) for x in val]
    if isinstance(val, dict):
        return {k: resolve_refs(v, chunks, depth + 1) for k, v in val.items()}
    return val


def encode_jsonb_shard(records: list) -> bytes:
    buf = bytearray()
    buf.extend(JSONB_MAGIC)
    buf.extend(struct.pack("<HI", JSONB_VERSION, len(records)))
    for rec in records:
        payload = json.dumps(rec, ensure_ascii=False, separators=(",", ":")).encode("utf-8")
        buf.extend(struct.pack("<I", len(payload)))
        buf.extend(payload)
    return bytes(buf)


def fetch_page_with_retry(
    username: str,
    uid: str,
    offset: int,
    limit: int = 40,
    max_retries: int = 4,
) -> list:
    body = json.dumps(
        [
            limit,
            offset,
            {
                "uid": uid,
                "uidView": "posts",
                "orderBy": "recent",
                "adminMode": False,
                "modelIds": [],
                "postedAfterDate": "$undefined",
                "postedBeforeDate": "$undefined",
                "randomSeed": "ghuypfy0nhg",
            },
        ]
    ).encode("utf-8")

    last_err = None
    for attempt in range(max_retries + 1):
        req = urllib.request.Request(
            f"https://www.mage.space/u/{username}",
            data=body,
            headers={
                "next-action": NEXT_ACTION,
                "content-type": "text/plain;charset=UTF-8",
                "accept": "text/x-component",
                "user-agent": "Mozilla/5.0",
            },
            method="POST",
        )
        try:
            with urllib.request.urlopen(req, timeout=25) as resp:
                raw = resp.read()
            chunks = parse_rsc_stream(raw)
            posts = chunks.get("2")
            if not isinstance(posts, list):
                return []
            return resolve_refs(posts, chunks)
        except urllib.error.HTTPError as e:
            last_err = e
            if e.code not in TRANSIENT_HTTP_CODES or attempt == max_retries:
                raise
            retry_after = e.headers.get("Retry-After") if e.headers else None
            if retry_after and retry_after.isdigit():
                delay = min(30.0, float(retry_after))
            else:
                delay = min(20.0, (1.0 * (2**attempt)) * random.uniform(0.6, 1.3))
            time.sleep(delay)
        except (urllib.error.URLError, TimeoutError, http.client.HTTPException, OSError) as e:
            last_err = e
            if attempt == max_retries:
                raise
            delay = min(20.0, (1.0 * (2**attempt)) * random.uniform(0.6, 1.3))
            time.sleep(delay)

    raise RuntimeError(f"fetch_page failed after retries: {last_err}")


def post_to_requests(
    post: dict,
    username: str,
    seen_urls: set,
    seen_image_ids: set | None = None,
    seen_hashes: set | None = None,
    local_seen_ids: set | None = None,
    local_seen_hashes: set | None = None,
    pending_global_ids: set | None = None,
    pending_global_hashes: set | None = None,
    stats: dict | None = None,
) -> list:
    out = []
    if not isinstance(post, dict):
        return out
    if seen_image_ids is None:
        seen_image_ids = set()
    if seen_hashes is None:
        seen_hashes = set()
    post_id = post.get("id", "")
    post_tags = post.get("tags") if isinstance(post.get("tags"), list) else []
    media_list = post.get("media") if isinstance(post.get("media"), list) else []
    profile_url = f"https://www.mage.space/u/{username}"

    for idx, media in enumerate(media_list):
        if not isinstance(media, dict):
            continue
        url = media.get("url")
        if not isinstance(url, str) or "mage.space/creations/" not in url or "/image/" not in url:
            continue
        if media.get("type", "image") != "image":
            continue

        image_id = extract_image_id(url)
        raw_hash = media.get("hash")
        content_hash = raw_hash.strip() if isinstance(raw_hash, str) and raw_hash.strip() else None

        if (
            url in seen_urls
            or (image_id is not None and image_id in seen_image_ids)
            or (content_hash is not None and content_hash in seen_hashes)
        ):
            if stats is not None:
                stats["skipped_duplicates"] = stats.get("skipped_duplicates", 0) + 1
            continue

        seen_urls.add(url)
        if image_id is not None:
            seen_image_ids.add(image_id)
            if local_seen_ids is not None:
                local_seen_ids.add(image_id)
            if pending_global_ids is not None:
                pending_global_ids.add(image_id)
        if content_hash is not None:
            seen_hashes.add(content_hash)
            if local_seen_hashes is not None:
                local_seen_hashes.add(content_hash)
            if pending_global_hashes is not None:
                pending_global_hashes.add(content_hash)

        arch = media.get("architecture_config")
        prompt = arch.get("prompt") if isinstance(arch, dict) else None
        prompt = prompt.strip() if isinstance(prompt, str) and prompt.strip() else None

        tags = media.get("tags") if isinstance(media.get("tags"), list) else post_tags
        tags = [str(t) for t in tags if isinstance(t, (str, int, float))]
        ext = url.rsplit(".", 1)[-1].split("?")[0].lower() if "." in url else "jpg"
        canonical = prompt if prompt else f"Mage.space creation by {username} ({post_id})"

        out.append(
            {
                "original_url": url,
                "source_project": profile_url,
                "source_record_id": f"https://www.mage.space/social/{post_id}/media/{idx}",
                "file_metadata": {
                    "file_format": ext,
                    "width": None,
                    "height": None,
                    "file_size_bytes": None,
                    "content_hash": content_hash,
                    "perceptual_hash": None,
                },
                "original_prompt": prompt,
                "canonical_description": canonical,
                "visual_attributes": {},
                "prompt_aliases": [],
                "retrieval_tags": tags,
                "extraction_source": profile_url,
                "annotation_method": "mage_rsc_crawl_v1",
                "failure_reason": None,
            }
        )
    return out


def main():
    signal.signal(signal.SIGINT, _handle_signal)
    signal.signal(signal.SIGTERM, _handle_signal)

    parser = argparse.ArgumentParser(description="Crash-safe resumable Mage.space sharded JSONB crawler")
    parser.add_argument("--username", default="FireShade")
    parser.add_argument("--uid", default=DEFAULT_UID)
    parser.add_argument("--out-dir", default=".dreambees-local/crawl_shards/FireShade")
    parser.add_argument("--shard-size", type=int, default=500)
    parser.add_argument("--max-pages", type=int, default=0, help="0 = crawl until exhausted")
    parser.add_argument("--delay-ms", type=int, default=80)
    parser.add_argument("--max-retries", type=int, default=4)
    parser.add_argument(
        "--global-seen-db",
        default=None,
        help="Optional path to global seen image_ids/hashes file (e.g. .dreambees-local/seen_image_ids.txt)",
    )
    args = parser.parse_args()

    out_dir = Path(args.out_dir)
    out_dir.mkdir(parents=True, exist_ok=True)
    ckpt_path = out_dir / "checkpoint.json"

    offset = 0
    shard_idx = 0
    total_posts = 0
    total_media = 0
    completed = False
    if ckpt_path.exists():
        ckpt = json.loads(ckpt_path.read_text())
        offset = ckpt.get("next_offset", 0)
        shard_idx = ckpt.get("next_shard_idx", 0)
        total_posts = ckpt.get("total_posts", 0)
        total_media = ckpt.get("total_media", 0)
        completed = ckpt.get("completed", False)

    if completed:
        print(
            json.dumps(
                {
                    "username": args.username,
                    "pages_fetched_this_run": 0,
                    "total_posts": total_posts,
                    "total_media": total_media,
                    "skipped_duplicates": 0,
                    "shards_written": shard_idx,
                    "completed": True,
                    "out_dir": str(out_dir),
                },
                indent=2,
            )
        )
        return

    buffer = []
    seen_urls = set()
    seen_ids_path = out_dir / "seen_ids.txt"
    local_seen_ids, local_seen_hashes = load_seen_file(seen_ids_path)
    seen_image_ids = set(local_seen_ids)
    seen_hashes = set(local_seen_hashes)

    global_seen_path = Path(args.global_seen_db) if args.global_seen_db else None
    if global_seen_path is not None:
        g_ids, g_hashes = load_seen_file(global_seen_path)
        seen_image_ids.update(g_ids)
        seen_hashes.update(g_hashes)
    pending_global_ids: set[str] = set()
    pending_global_hashes: set[str] = set()
    dedup_stats = {"skipped_duplicates": 0}
    pages_done = 0

    def save_checkpoint(is_done: bool):
        atomic_write_text(seen_ids_path, format_seen_lines(local_seen_ids, local_seen_hashes))
        if global_seen_path is not None and (pending_global_ids or pending_global_hashes):
            merge_global_seen_db(global_seen_path, pending_global_ids, pending_global_hashes)
            pending_global_ids.clear()
            pending_global_hashes.clear()
        atomic_write_text(
            ckpt_path,
            json.dumps(
                {
                    "username": args.username,
                    "uid": args.uid,
                    "next_offset": offset,
                    "next_shard_idx": shard_idx,
                    "total_posts": total_posts,
                    "total_media": total_media,
                    "completed": is_done,
                },
                indent=2,
            ),
        )

    def flush_full_shards():
        nonlocal shard_idx, buffer
        while len(buffer) >= args.shard_size:
            chunk = buffer[: args.shard_size]
            buffer = buffer[args.shard_size :]
            atomic_write_bytes(out_dir / f"shard_{shard_idx:04d}.jsonb", encode_jsonb_shard(chunk))
            shard_idx += 1

    while not _STOP_REQUESTED:
        if args.max_pages > 0 and pages_done >= args.max_pages:
            break
        posts = fetch_page_with_retry(
            args.username, args.uid, offset, 40, max_retries=args.max_retries
        )
        if not posts:
            completed = True
            break
        total_posts += len(posts)
        for p in posts:
            reqs = post_to_requests(
                p,
                args.username,
                seen_urls,
                seen_image_ids=seen_image_ids,
                seen_hashes=seen_hashes,
                local_seen_ids=local_seen_ids,
                local_seen_hashes=local_seen_hashes,
                pending_global_ids=pending_global_ids,
                pending_global_hashes=pending_global_hashes,
                stats=dedup_stats,
            )
            buffer.extend(reqs)
            total_media += len(reqs)
        flush_full_shards()

        offset += len(posts)
        pages_done += 1
        if len(posts) < 40:
            completed = True
            save_checkpoint(True)
            break
        save_checkpoint(False)
        if args.delay_ms > 0 and not _STOP_REQUESTED:
            time.sleep(args.delay_ms / 1000.0)

    if buffer:
        atomic_write_bytes(out_dir / f"shard_{shard_idx:04d}.jsonb", encode_jsonb_shard(buffer))
        shard_idx += 1
        buffer.clear()

    if not _STOP_REQUESTED and args.max_pages == 0:
        completed = True
    save_checkpoint(completed)

    print(
        json.dumps(
            {
                "username": args.username,
                "pages_fetched_this_run": pages_done,
                "total_posts": total_posts,
                "total_media": total_media,
                "shards_written": shard_idx,
                "completed": completed,
                "interrupted": _STOP_REQUESTED,
                "out_dir": str(out_dir),
            },
            indent=2,
        )
    )


if __name__ == "__main__":
    main()
