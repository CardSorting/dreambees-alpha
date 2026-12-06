#!/usr/bin/env python3
# [LAYER: UI]
"""Resumable PixAI.art crawler writing GLXB v1 sharded JSONB files.

Supports:
- `--mode tag`: Paginate PixAI `/tags/artwork/<tag>.data?page=N` (default tag: `original`),
  with optional `--discover-related` BFS across related tags and graceful handling of
  HTTP 404 / region-filtered (`tagMissing`) tags.
- `--mode home`: Extract recommended artworks and featured tags from `https://pixai.art/`.
- `--mode sitemap`: Discover public tags from `https://cdn.pixai.art/seo/sitemap_index_tag.xml`
  and crawl their feeds.
- `--mode artwork-sitemap`: Discover public artworks + image URLs from
  `https://cdn.pixai.art/seo/sitemap_index_artwork.xml` (optionally enriched via
  `/artwork/<id>.data` with `--enrich-artwork`).
- `--mode export`: Offline ingestion of saved JSON exports, `.data` responses, or HTML snapshots.
- Optional `--download-images`: Downloads images locally into `<out-dir>/images/` with SHA-256
  content hashing and file size metadata.
"""

import argparse
import hashlib
import http.client
import json
import os
import random
import re
import signal
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
import xml.etree.ElementTree as ET
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from pixai_crawler.extractor import (
    extract_artwork_detail_payload,
    extract_home_feed_payload,
    extract_media_from_item,
    extract_tag_feed_payload,
)
from pixai_crawler.storage import (
    atomic_write_bytes,
    encode_jsonb_shard,
    load_checkpoint,
    load_seen,
    save_checkpoint,
    save_seen,
)

DEFAULT_OUT_DIR = ".dreambees-local/pixai_shards/original"
PIXAI_BASE_URL = "https://pixai.art"
PIXAI_TAG_SITEMAP_INDEX = "https://cdn.pixai.art/seo/sitemap_index_tag.xml"
PIXAI_ARTWORK_SITEMAP_INDEX = "https://cdn.pixai.art/seo/sitemap_index_artwork.xml"
TRANSIENT_HTTP_CODES = {408, 425, 429, 500, 502, 503, 504}
_SITEMAP_TAG_RE = re.compile(r"/tags/artwork/([^/?#]+)$")
_SITEMAP_ARTWORK_RE = re.compile(r"/artwork/(\d+)$")
_CONTENT_TYPE_EXT = {
    "image/webp": "webp",
    "image/png": "png",
    "image/jpeg": "jpeg",
    "image/jpg": "jpeg",
    "image/gif": "gif",
}

_STOP_REQUESTED = False


def _handle_signal(_signum, _frame):
    global _STOP_REQUESTED
    _STOP_REQUESTED = True


def _build_headers(
    accept: str = "*/*",
    cookie: str = "",
    api_token: str = "",
) -> dict[str, str]:
    headers = {
        "Accept": accept,
        "User-Agent": "Mozilla/5.0 (compatible; DreambeesPixAICrawler/1.0)",
    }
    if cookie:
        headers["Cookie"] = cookie
    if api_token:
        headers["Authorization"] = f"Bearer {api_token}"
    return headers


def _http_get_text(
    url: str,
    headers: dict[str, str],
    max_retries: int = 5,
    timeout: int = 25,
) -> tuple[int, str]:
    """Perform a GET request with exponential backoff on transient errors.

    Returns `(status_code, body_text)`. HTTP 404 is returned cleanly without retrying
    so callers can record missing or region-filtered tags.
    """
    last_err: Exception | None = None
    for attempt in range(max_retries + 1):
        req = urllib.request.Request(url, headers=headers, method="GET")
        try:
            with urllib.request.urlopen(req, timeout=timeout) as resp:
                raw = resp.read()
                return resp.status, raw.decode("utf-8", errors="replace")
        except urllib.error.HTTPError as e:
            last_err = e
            if e.code == 404:
                body = ""
                try:
                    body = e.read().decode("utf-8", errors="replace")
                except Exception:
                    pass
                return 404, body
            if e.code not in TRANSIENT_HTTP_CODES or attempt == max_retries:
                raise RuntimeError(f"PixAI HTTP {e.code} for {url}") from None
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

    raise RuntimeError(f"PixAI fetch failed after retries: {last_err}")


def build_tag_url(
    tag: str,
    page: int = 1,
    locale: str = "",
    sort: str = "",
    use_data_endpoint: bool = True,
) -> str:
    """Build a PixAI artwork tag URL (either `.data` single-fetch or SSR HTML)."""
    clean_locale = locale.strip().strip("/")
    prefix = f"/{clean_locale}" if clean_locale else ""
    encoded_tag = urllib.parse.quote(tag.strip(), safe="")
    suffix = ".data" if use_data_endpoint else ""
    params: dict[str, str] = {"page": str(max(1, page))}
    if sort:
        params["sort"] = sort
    return f"{PIXAI_BASE_URL}{prefix}/tags/artwork/{encoded_tag}{suffix}?{urllib.parse.urlencode(params)}"


def fetch_tag_page(
    tag: str,
    page: int = 1,
    locale: str = "",
    sort: str = "",
    cookie: str = "",
    api_token: str = "",
    max_retries: int = 5,
) -> dict:
    """Fetch one page of a PixAI artwork tag feed (prefers `.data`, falls back to SSR HTML)."""
    headers = _build_headers(cookie=cookie, api_token=api_token)
    data_url = build_tag_url(tag=tag, page=page, locale=locale, sort=sort, use_data_endpoint=True)
    status, text = _http_get_text(data_url, headers=headers, max_retries=max_retries)
    if status == 404:
        parsed = extract_tag_feed_payload(text) if text else {}
        return {
            "status": 404,
            "tag_missing": True,
            "items": [],
            "page": page,
            "total_pages": 0,
            "has_next_page": False,
            "related_tags": parsed.get("related_tags", []),
        }

    parsed = extract_tag_feed_payload(text)
    if not parsed["items"] and not parsed["tag_missing"]:
        # Fallback to full SSR HTML if `.data` format ever changes.
        html_url = build_tag_url(tag=tag, page=page, locale=locale, sort=sort, use_data_endpoint=False)
        h_status, h_text = _http_get_text(
            html_url,
            headers=_build_headers(accept="text/html", cookie=cookie, api_token=api_token),
            max_retries=max_retries,
        )
        if h_status == 404:
            return {
                "status": 404,
                "tag_missing": True,
                "items": [],
                "page": page,
                "total_pages": 0,
                "has_next_page": False,
                "related_tags": [],
            }
        parsed = extract_tag_feed_payload(h_text)

    parsed["status"] = status
    return parsed


def fetch_home_page(
    locale: str = "",
    cookie: str = "",
    api_token: str = "",
    max_retries: int = 5,
) -> dict:
    """Fetch PixAI homepage SSR HTML and extract recommended artworks + featured tags."""
    clean_locale = locale.strip().strip("/")
    url = f"{PIXAI_BASE_URL}/{clean_locale}" if clean_locale else f"{PIXAI_BASE_URL}/"
    status, text = _http_get_text(
        url,
        headers=_build_headers(accept="text/html", cookie=cookie, api_token=api_token),
        max_retries=max_retries,
    )
    payload = extract_home_feed_payload(text)
    payload["status"] = status
    return payload


def discover_tags_from_sitemap(
    max_sitemaps: int = 1,
    max_tags: int = 50,
    max_retries: int = 5,
) -> list[str]:
    """Discover public artwork tag slugs from PixAI's CloudFront CDN tag sitemap index."""
    headers = _build_headers(accept="application/xml,text/xml,*/*")
    status, index_xml = _http_get_text(PIXAI_TAG_SITEMAP_INDEX, headers=headers, max_retries=max_retries)
    if status != 200 or not index_xml.strip():
        return []

    root = ET.fromstring(index_xml)
    child_locs: list[str] = []
    for elem in root.iter():
        if elem.tag.endswith("loc") and elem.text:
            child_locs.append(elem.text.strip())

    tags: list[str] = []
    seen: set[str] = set()
    for sitemap_url in child_locs[: max(1, max_sitemaps)]:
        if _STOP_REQUESTED or (max_tags > 0 and len(tags) >= max_tags):
            break
        c_status, c_xml = _http_get_text(sitemap_url, headers=headers, max_retries=max_retries)
        if c_status != 200 or not c_xml.strip():
            continue
        c_root = ET.fromstring(c_xml)
        for elem in c_root.iter():
            if elem.tag.endswith("loc") and elem.text:
                m = _SITEMAP_TAG_RE.search(elem.text.strip())
                if m:
                    slug = urllib.parse.unquote(m.group(1)).strip()
                    if slug and slug not in seen:
                        seen.add(slug)
                        tags.append(slug)
                        if max_tags > 0 and len(tags) >= max_tags:
                            break
    return tags


def parse_artwork_sitemap_xml(xml_text: str, max_artworks: int = 0) -> list[dict]:
    """Parse a PixAI artwork sitemap XML into deduplicated `{id, url, lastmod}` items."""
    root = ET.fromstring(xml_text)
    entries: list[dict] = []
    seen_ids: set[str] = set()

    for elem in root.iter():
        if not elem.tag.endswith("url"):
            continue
        page_loc = ""
        image_loc = ""
        lastmod = None
        for child in elem:
            tag_name = child.tag.rsplit("}", 1)[-1]
            if tag_name == "loc" and child.text:
                page_loc = child.text.strip()
            elif tag_name == "lastmod" and child.text:
                lastmod = child.text.strip()
            elif tag_name == "image":
                for img_child in child:
                    if img_child.tag.endswith("loc") and img_child.text and not image_loc:
                        image_loc = img_child.text.strip()

        m = _SITEMAP_ARTWORK_RE.search(page_loc)
        if not m:
            continue
        art_id = m.group(1)
        if art_id in seen_ids:
            continue
        seen_ids.add(art_id)
        entries.append(
            {
                "id": art_id,
                "url": image_loc or None,
                "createdAt": lastmod,
            }
        )
        if max_artworks > 0 and len(entries) >= max_artworks:
            break

    return entries


def discover_artworks_from_sitemap(
    max_sitemaps: int = 1,
    max_artworks: int = 50,
    max_retries: int = 5,
) -> list[dict]:
    """Discover public artwork IDs and image URLs from PixAI's CDN artwork sitemap index."""
    headers = _build_headers(accept="application/xml,text/xml,*/*")
    status, index_xml = _http_get_text(
        PIXAI_ARTWORK_SITEMAP_INDEX, headers=headers, max_retries=max_retries
    )
    if status != 200 or not index_xml.strip():
        return []

    root = ET.fromstring(index_xml)
    child_locs: list[str] = []
    for elem in root.iter():
        if elem.tag.endswith("loc") and elem.text:
            child_locs.append(elem.text.strip())

    artworks: list[dict] = []
    seen_ids: set[str] = set()
    for sitemap_url in child_locs[: max(1, max_sitemaps)]:
        if _STOP_REQUESTED or (max_artworks > 0 and len(artworks) >= max_artworks):
            break
        c_status, c_xml = _http_get_text(sitemap_url, headers=headers, max_retries=max_retries)
        if c_status != 200 or not c_xml.strip():
            continue
        remaining = max_artworks - len(artworks) if max_artworks > 0 else 0
        for entry in parse_artwork_sitemap_xml(c_xml, max_artworks=remaining):
            if entry["id"] not in seen_ids:
                seen_ids.add(entry["id"])
                artworks.append(entry)
                if max_artworks > 0 and len(artworks) >= max_artworks:
                    break
    return artworks


def fetch_artwork_detail(
    artwork_id: str,
    locale: str = "",
    cookie: str = "",
    api_token: str = "",
    max_retries: int = 5,
) -> dict | None:
    """Fetch full artwork metadata from `https://pixai.art/{locale}/artwork/<id>.data`."""
    clean_locale = locale.strip().strip("/")
    prefix = f"/{clean_locale}" if clean_locale else ""
    url = f"{PIXAI_BASE_URL}{prefix}/artwork/{urllib.parse.quote(str(artwork_id), safe='')}.data"
    status, text = _http_get_text(
        url,
        headers=_build_headers(cookie=cookie, api_token=api_token),
        max_retries=max_retries,
    )
    if status != 200 or not text.strip():
        return None
    return extract_artwork_detail_payload(text)


def download_image_for_record(
    record: dict,
    images_dir: Path,
    max_retries: int = 3,
    timeout: int = 30,
) -> Path | None:
    """Download a record's image atomically into `images_dir` and populate SHA-256 + size metadata."""
    url = record.get("original_url") or record.get("url")
    if not isinstance(url, str) or not url.strip():
        return None

    raw_id = str(record.get("id") or hashlib.sha256(url.encode("utf-8")).hexdigest()[:16])
    safe_id = re.sub(r"[^A-Za-z0-9._-]", "_", raw_id)
    file_meta = record.get("file_metadata")
    if not isinstance(file_meta, dict):
        file_meta = {}
        record["file_metadata"] = file_meta

    ext = str(file_meta.get("file_format") or "webp").lower().lstrip(".")
    images_dir.mkdir(parents=True, exist_ok=True)

    # Check if already downloaded under any common image extension.
    for candidate_ext in (ext, "webp", "png", "jpeg", "jpg", "gif"):
        existing = images_dir / f"{safe_id}.{candidate_ext}"
        if existing.exists() and existing.stat().st_size > 0:
            data = existing.read_bytes()
            file_meta["file_format"] = candidate_ext
            file_meta["file_size_bytes"] = len(data)
            file_meta["content_hash"] = hashlib.sha256(data).hexdigest()
            record["local_image_path"] = str(existing)
            return existing

    headers = _build_headers(accept="image/*,*/*")
    last_err: Exception | None = None
    for attempt in range(max_retries + 1):
        req = urllib.request.Request(url, headers=headers, method="GET")
        try:
            with urllib.request.urlopen(req, timeout=timeout) as resp:
                data = resp.read()
                ctype = (resp.headers.get("Content-Type") or "").split(";")[0].strip().lower()
                if ctype in _CONTENT_TYPE_EXT:
                    ext = _CONTENT_TYPE_EXT[ctype]
            dest = images_dir / f"{safe_id}.{ext}"
            atomic_write_bytes(dest, data)
            file_meta["file_format"] = ext
            file_meta["file_size_bytes"] = len(data)
            file_meta["content_hash"] = hashlib.sha256(data).hexdigest()
            record["local_image_path"] = str(dest)
            return dest
        except urllib.error.HTTPError as e:
            last_err = e
            if e.code not in TRANSIENT_HTTP_CODES or attempt == max_retries:
                print(
                    f"Warning: image download failed for '{safe_id}' (HTTP {e.code}).",
                    file=sys.stderr,
                )
                return None
            time.sleep(min(20.0, (1.0 * (2**attempt)) * random.uniform(0.6, 1.3)))
        except (urllib.error.URLError, TimeoutError, http.client.HTTPException, OSError) as e:
            last_err = e
            if attempt == max_retries:
                print(
                    f"Warning: image download failed for '{safe_id}' ({last_err}).",
                    file=sys.stderr,
                )
                return None
            time.sleep(min(20.0, (1.0 * (2**attempt)) * random.uniform(0.6, 1.3)))
    return None


def load_export_items(input_path: Path) -> list[dict]:
    """Load artwork items from an offline PixAI JSON export, `.data` payload, or SSR HTML file."""
    raw_text = input_path.read_text(encoding="utf-8")
    stripped = raw_text.strip()

    # Try Turbo-Stream (.data or HTML) first when applicable.
    if stripped.startswith("<") or "streamController.enqueue" in stripped:
        tag_payload = extract_tag_feed_payload(raw_text)
        if tag_payload["items"]:
            return tag_payload["items"]
        home_payload = extract_home_feed_payload(raw_text)
        if home_payload["items"]:
            return home_payload["items"]

    # Try JSON structures.
    try:
        parsed = json.loads(stripped)
    except json.JSONDecodeError:
        raise ValueError(f"Unsupported PixAI export file structure in {input_path}") from None

    if isinstance(parsed, list):
        # Could be either a Turbo-Stream array or a plain list of artwork dicts.
        if parsed and isinstance(parsed[0], dict) and any(k.startswith("_") for k in parsed[0].keys()):
            tag_payload = extract_tag_feed_payload(raw_text)
            if tag_payload["items"]:
                return tag_payload["items"]
            home_payload = extract_home_feed_payload(raw_text)
            if home_payload["items"]:
                return home_payload["items"]
        return [x for x in parsed if isinstance(x, dict)]

    if isinstance(parsed, dict):
        for key in ("data", "items", "artworks"):
            val = parsed.get(key)
            if isinstance(val, list):
                return [x for x in val if isinstance(x, dict)]

    raise ValueError(f"Unsupported PixAI export JSON structure in {input_path}")


def main() -> int:
    signal.signal(signal.SIGINT, _handle_signal)
    signal.signal(signal.SIGTERM, _handle_signal)

    parser = argparse.ArgumentParser(
        description="Resumable PixAI.art crawler writing GLXB v1 sharded JSONB files"
    )
    parser.add_argument(
        "--mode",
        choices=["tag", "home", "sitemap", "artwork-sitemap", "export"],
        default="tag",
        help="Crawl mode: tag (default), home, sitemap, artwork-sitemap, or export",
    )
    parser.add_argument(
        "--tag",
        default="original",
        help="Primary artwork tag slug to crawl (default: original)",
    )
    parser.add_argument(
        "--tags",
        default="",
        help="Optional comma-separated list of artwork tag slugs (overrides --tag)",
    )
    parser.add_argument(
        "--locale",
        default="",
        help="Optional PixAI locale path prefix (e.g. '' for default en, 'ja', 'zh', 'ko')",
    )
    parser.add_argument(
        "--sort",
        default="",
        help="Optional sort query parameter passed to the tag endpoint",
    )
    parser.add_argument(
        "--discover-related",
        action="store_true",
        help="Enqueue related tags discovered from crawled tag/home pages",
    )
    parser.add_argument(
        "--max-tags",
        type=int,
        default=10,
        help="Maximum total tags to process when discovering related or sitemap tags (0 = unlimited)",
    )
    parser.add_argument(
        "--max-sitemaps",
        type=int,
        default=1,
        help="Maximum child sitemaps to read in --mode sitemap or --mode artwork-sitemap (default: 1)",
    )
    parser.add_argument(
        "--max-artworks",
        type=int,
        default=50,
        help="Maximum artworks to crawl in --mode artwork-sitemap (0 = unlimited, default: 50)",
    )
    parser.add_argument(
        "--enrich-artwork",
        action="store_true",
        help="In --mode artwork-sitemap, fetch /artwork/<id>.data for full prompts, tags, and dimensions",
    )
    parser.add_argument(
        "--download-images",
        action="store_true",
        help="Download each extracted image locally into <out-dir>/images/ with SHA-256 metadata",
    )
    parser.add_argument(
        "--input",
        default=None,
        help="Path to offline PixAI JSON, .data, or HTML export (required for --mode export)",
    )
    parser.add_argument("--out-dir", default=DEFAULT_OUT_DIR)
    parser.add_argument("--max-pages", type=int, default=10, help="Max pages per tag (0 = all)")
    parser.add_argument("--shard-size", type=int, default=500)
    parser.add_argument("--delay-ms", type=int, default=250)
    parser.add_argument("--max-retries", type=int, default=5)
    args = parser.parse_args()

    out_dir = Path(args.out_dir)
    out_dir.mkdir(parents=True, exist_ok=True)
    ckpt_path = out_dir / "checkpoint.json"
    seen_path = out_dir / "seen_ids.txt"

    ckpt = load_checkpoint(ckpt_path)
    total_pages = int(ckpt.get("total_pages", 0))
    total_media = int(ckpt.get("total_media", 0))
    shards_written = int(ckpt.get("shards_written", 0))
    completed = bool(ckpt.get("completed", False))
    completed_tags: list[str] = list(ckpt.get("completed_tags", []))
    skipped_tags: dict[str, str] = dict(ckpt.get("skipped_tags", {}))
    pending_tags: list[str] = list(ckpt.get("pending_tags", []))
    active_tag: str | None = ckpt.get("active_tag")
    next_page = int(ckpt.get("next_page", 1))

    seen = load_seen(seen_path)
    buffer: list[dict] = []
    pages_done_this_run = 0
    images_downloaded = 0
    images_dir = out_dir / "images"

    cookie = os.environ.get("PIXAI_COOKIE", "").strip()
    api_token = os.environ.get("PIXAI_API_TOKEN", "").strip()

    def maybe_download(rec: dict) -> None:
        nonlocal images_downloaded
        if args.download_images:
            if download_image_for_record(rec, images_dir, max_retries=min(3, args.max_retries)):
                images_downloaded += 1

    def persist(is_done: bool) -> None:
        save_seen(seen_path, seen)
        save_checkpoint(
            ckpt_path,
            {
                "mode": args.mode,
                "locale": args.locale,
                "active_tag": active_tag,
                "next_page": next_page,
                "pending_tags": pending_tags,
                "completed_tags": completed_tags,
                "skipped_tags": skipped_tags,
                "total_pages": total_pages,
                "total_media": total_media,
                "images_downloaded": images_downloaded,
                "shards_written": shards_written,
                "completed": is_done,
            },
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

    def enqueue_tags(new_tags: list[str]) -> None:
        known = set(completed_tags) | set(skipped_tags.keys()) | set(pending_tags)
        if active_tag:
            known.add(active_tag)
        for slug in new_tags:
            if args.max_tags > 0 and (len(known) >= args.max_tags):
                break
            if slug and slug not in known:
                known.add(slug)
                pending_tags.append(slug)

    if args.mode == "export":
        if not args.input:
            print("Error: --input <file> is required when --mode export is used.", file=sys.stderr)
            return 2
        input_path = Path(args.input)
        if not input_path.exists():
            print(f"Error: export file not found: {input_path}", file=sys.stderr)
            return 2
        items = load_export_items(input_path)
        for item in items:
            if _STOP_REQUESTED:
                break
            rec = extract_media_from_item(item, seen, source_tag=args.tag or None)
            if rec is not None:
                maybe_download(rec)
                buffer.append(rec)
                total_media += 1
                flush_full_shards()
        pages_done_this_run += 1
        total_pages += 1
        if not _STOP_REQUESTED:
            completed = True
    else:
        if completed and ckpt_path.exists():
            print(
                json.dumps(
                    {
                        "mode": args.mode,
                        "pages_fetched_this_run": 0,
                        "total_pages": total_pages,
                        "total_media": total_media,
                        "shards_written": shards_written,
                        "completed_tags": completed_tags,
                        "skipped_tags": skipped_tags,
                        "completed": True,
                        "out_dir": str(out_dir),
                    },
                    indent=2,
                    ensure_ascii=False,
                )
            )
            return 0

        # Seed queue if starting fresh (no checkpoint yet).
        if not ckpt_path.exists():
            active_tag = None
            next_page = 1
            pending_tags = []
            if args.mode == "tag":
                seed_tags = (
                    [t.strip() for t in args.tags.split(",") if t.strip()]
                    if args.tags.strip()
                    else [args.tag.strip()]
                )
                pending_tags.extend(seed_tags)
            elif args.mode == "home":
                home_payload = fetch_home_page(
                    locale=args.locale,
                    cookie=cookie,
                    api_token=api_token,
                    max_retries=args.max_retries,
                )
                for item in home_payload["items"]:
                    rec = extract_media_from_item(item, seen, source_tag=None)
                    if rec is not None:
                        maybe_download(rec)
                        buffer.append(rec)
                        total_media += 1
                flush_full_shards()
                pages_done_this_run += 1
                total_pages += 1
                if args.discover_related:
                    enqueue_tags(home_payload["featured_tags"])
                persist(not pending_tags)
            elif args.mode == "sitemap":
                discovered = discover_tags_from_sitemap(
                    max_sitemaps=args.max_sitemaps,
                    max_tags=args.max_tags,
                    max_retries=args.max_retries,
                )
                pending_tags.extend(discovered)
            elif args.mode == "artwork-sitemap":
                artworks = discover_artworks_from_sitemap(
                    max_sitemaps=args.max_sitemaps,
                    max_artworks=args.max_artworks,
                    max_retries=args.max_retries,
                )
                for entry in artworks:
                    if _STOP_REQUESTED:
                        break
                    item = entry
                    if args.enrich_artwork:
                        detail = fetch_artwork_detail(
                            artwork_id=entry["id"],
                            locale=args.locale,
                            cookie=cookie,
                            api_token=api_token,
                            max_retries=args.max_retries,
                        )
                        if detail is not None:
                            if entry.get("url") and not detail.get("media"):
                                detail["url"] = entry["url"]
                            item = detail
                        if args.delay_ms > 0 and not _STOP_REQUESTED:
                            time.sleep(args.delay_ms / 1000.0)
                    rec = extract_media_from_item(item, seen, source_tag=None)
                    if rec is not None:
                        maybe_download(rec)
                        buffer.append(rec)
                        total_media += 1
                        flush_full_shards()
                pages_done_this_run += 1
                total_pages += 1
                if not _STOP_REQUESTED:
                    completed = True
                persist(completed)

        # Process tag queue (used by tag, sitemap, and home --discover-related).
        while not _STOP_REQUESTED:
            if not active_tag:
                if not pending_tags:
                    completed = True
                    break
                active_tag = pending_tags.pop(0)
                next_page = 1

            pages_this_tag = 0
            while not _STOP_REQUESTED:
                if args.max_pages > 0 and pages_this_tag >= args.max_pages:
                    if active_tag not in completed_tags:
                        completed_tags.append(active_tag)
                    active_tag = None
                    next_page = 1
                    persist(False)
                    break

                res = fetch_tag_page(
                    tag=active_tag,
                    page=next_page,
                    locale=args.locale,
                    sort=args.sort,
                    cookie=cookie,
                    api_token=api_token,
                    max_retries=args.max_retries,
                )

                if res.get("tag_missing") or res.get("status") == 404:
                    reason = (
                        "http_404_or_region_filtered"
                        if res.get("status") == 404
                        else "tag_missing"
                    )
                    print(
                        f"Warning: skipping tag '{active_tag}' ({reason}).",
                        file=sys.stderr,
                    )
                    skipped_tags[active_tag] = reason
                    active_tag = None
                    next_page = 1
                    persist(False)
                    break

                if args.discover_related and res.get("related_tags"):
                    enqueue_tags(res["related_tags"])

                items = res.get("items") or []
                if not items:
                    if active_tag not in completed_tags:
                        completed_tags.append(active_tag)
                    active_tag = None
                    next_page = 1
                    persist(False)
                    break

                for item in items:
                    rec = extract_media_from_item(item, seen, source_tag=active_tag)
                    if rec is not None:
                        maybe_download(rec)
                        buffer.append(rec)
                        total_media += 1
                flush_full_shards()

                pages_done_this_run += 1
                pages_this_tag += 1
                total_pages += 1

                if not res.get("has_next_page"):
                    if active_tag not in completed_tags:
                        completed_tags.append(active_tag)
                    active_tag = None
                    next_page = 1
                    persist(False)
                    break

                next_page += 1
                persist(False)

                if args.delay_ms > 0 and not _STOP_REQUESTED:
                    time.sleep(args.delay_ms / 1000.0)

        if not _STOP_REQUESTED and not active_tag and not pending_tags:
            completed = True

    if buffer:
        atomic_write_bytes(
            out_dir / f"shard_{shards_written:04d}.jsonb",
            encode_jsonb_shard(buffer),
        )
        shards_written += 1
        buffer.clear()

    persist(completed)
    print(
        json.dumps(
            {
                "mode": args.mode,
                "locale": args.locale,
                "pages_fetched_this_run": pages_done_this_run,
                "total_pages": total_pages,
                "total_media": total_media,
                "images_downloaded": images_downloaded,
                "shards_written": shards_written,
                "completed_tags": completed_tags,
                "skipped_tags": skipped_tags,
                "completed": completed,
                "interrupted": _STOP_REQUESTED,
                "out_dir": str(out_dir),
            },
            indent=2,
            ensure_ascii=False,
        )
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
