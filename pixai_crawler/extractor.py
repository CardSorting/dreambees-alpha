# [LAYER: UI]
"""Extract PixAI artwork media records and tag feeds from React Router Turbo-Stream payloads."""

import json
import re
import urllib.parse
from typing import Any

_TURBO_ENQUEUE_RE = re.compile(r'streamController\.enqueue\("((?:[^"\\]|\\.)*)"\)')
_TAG_HREF_RE = re.compile(r"/tags/artwork/([A-Za-z0-9_%-]+)")


def _decode_turbo_array(arr: list[Any], max_depth: int = 32) -> Any:
    """Decode a React Router 7 / Turbo-Stream flat reference array into nested Python objects."""
    if not isinstance(arr, list) or not arr:
        return None

    def _resolve(value: Any, depth: int) -> Any:
        if depth > max_depth:
            return None
        if isinstance(value, int):
            if value < 0 or value >= len(arr):
                return None
            target = arr[value]
        else:
            target = value

        if isinstance(target, dict):
            out: dict[str, Any] = {}
            for k, v in target.items():
                if isinstance(k, str) and k.startswith("_") and k[1:].isdigit():
                    key_idx = int(k[1:])
                    key = arr[key_idx] if 0 <= key_idx < len(arr) else k
                    if not isinstance(key, str):
                        key = str(key)
                else:
                    key = str(k)
                out[key] = _resolve(v, depth + 1)
            return out
        if isinstance(target, list):
            return [_resolve(item, depth + 1) for item in target]
        return target

    return _resolve(0, 0)


def decode_turbo_stream(raw_text: str) -> Any:
    """Decode either a raw `.data` Turbo-Stream response or an SSR HTML page containing one."""
    text = raw_text.strip()
    if not text:
        return None

    # 1. Direct `.data` response (may be single JSON array or NDJSON stream of chunks).
    if text.startswith("["):
        first_line = text.splitlines()[0].strip()
        arr = json.loads(first_line)
        if isinstance(arr, list):
            return _decode_turbo_array(arr)
        return arr

    # 2. SSR HTML page with `window.__reactRouterContext.streamController.enqueue("...")`.
    match = _TURBO_ENQUEUE_RE.search(text)
    if match:
        unescaped = json.loads('"' + match.group(1) + '"')
        arr = json.loads(unescaped)
        if isinstance(arr, list):
            return _decode_turbo_array(arr)

    return None


def _unwrap_route_loader(decoded: Any, route_key: str) -> dict[str, Any]:
    """Locate a route's loader payload from either `.data` or SSR `loaderData` structure."""
    if not isinstance(decoded, dict):
        return {}

    # SSR shape: {"loaderData": {"routes/...": {...}}}
    loader_data = decoded.get("loaderData")
    if isinstance(loader_data, dict):
        route_val = loader_data.get(route_key)
        if isinstance(route_val, dict):
            return route_val

    # `.data` single-fetch shape: {"routes/...": {"data": {...}}}
    direct = decoded.get(route_key)
    if isinstance(direct, dict):
        inner = direct.get("data")
        if isinstance(inner, dict):
            return inner
        return direct

    return {}


def extract_related_tags(decoded: Any, raw_text: str = "") -> list[str]:
    """Discover related artwork tag slugs from a decoded route payload or HTML links."""
    found: list[str] = []
    seen: set[str] = set()

    def _add(slug: str | None) -> None:
        if not isinstance(slug, str):
            return
        cleaned = urllib.parse.unquote(slug).strip().strip("/")
        if cleaned and cleaned not in seen:
            seen.add(cleaned)
            found.append(cleaned)

    def _walk(obj: Any, depth: int = 0) -> None:
        if depth > 12:
            return
        if isinstance(obj, dict):
            code_name = obj.get("codeName")
            if isinstance(code_name, str) and code_name.strip():
                _add(code_name)
            slug = obj.get("tagSlug")
            if isinstance(slug, str) and slug.strip():
                _add(slug)
            for v in obj.values():
                _walk(v, depth + 1)
        elif isinstance(obj, list):
            for item in obj:
                _walk(item, depth + 1)

    if decoded is not None:
        _walk(decoded)

    if raw_text:
        for match in _TAG_HREF_RE.findall(raw_text):
            _add(match)

    return found


def extract_tag_feed_payload(raw_text: str) -> dict[str, Any]:
    """Parse a PixAI `/tags/artwork/<tag>` (.data or HTML) response into feed + metadata."""
    decoded = decode_turbo_stream(raw_text)
    route = _unwrap_route_loader(decoded, "routes/_app.tags.artwork.$tag")

    tag_missing = bool(route.get("tagMissing", False))
    tag_slug = route.get("tagSlug")
    tack_detail = route.get("initialTackDetail")
    feed = route.get("initialArtworkFeed")

    items: list[dict] = []
    page = 1
    page_size = 0
    total_count = 0
    total_pages = 0
    has_next_page = False

    if isinstance(feed, dict):
        raw_items = feed.get("data")
        if isinstance(raw_items, list):
            items = [x for x in raw_items if isinstance(x, dict)]
        page = int(feed.get("page") or 1)
        page_size = int(feed.get("pageSize") or len(items))
        total_count = int(feed.get("totalCount") or 0)
        total_pages = int(feed.get("totalPages") or feed.get("totalPage") or 0)
        has_next_page = bool(feed.get("hasNextPage", False))

    related_tags = extract_related_tags(route, raw_text=raw_text)
    if isinstance(tag_slug, str) and tag_slug in related_tags:
        related_tags = [t for t in related_tags if t != tag_slug]

    return {
        "tag_missing": tag_missing,
        "tag_slug": tag_slug,
        "tack_detail": tack_detail if isinstance(tack_detail, dict) else None,
        "items": items,
        "page": page,
        "page_size": page_size,
        "total_count": total_count,
        "total_pages": total_pages,
        "has_next_page": has_next_page,
        "related_tags": related_tags,
    }


def extract_home_feed_payload(raw_text: str) -> dict[str, Any]:
    """Parse PixAI homepage (`/` or `/{locale}/`) Turbo-Stream for artworks and featured tags."""
    decoded = decode_turbo_stream(raw_text)
    route = _unwrap_route_loader(decoded, "routes/_app._index")

    items: list[dict] = []
    featured_tags: list[str] = []
    seen_tags: set[str] = set()

    dehydrated = route.get("dehydratedState")
    queries = dehydrated.get("queries") if isinstance(dehydrated, dict) else []
    if isinstance(queries, list):
        for q in queries:
            if not isinstance(q, dict):
                continue
            qkey = q.get("queryKey")
            state = q.get("state") if isinstance(q.get("state"), dict) else {}
            data = state.get("data")
            if not isinstance(data, dict):
                continue

            # Recommended visitor artworks feed
            if isinstance(qkey, list) and qkey and qkey[0] == ["artwork", "getRecommendArtworksVisitor"]:
                pages = data.get("pages")
                if isinstance(pages, list):
                    for pg in pages:
                        if isinstance(pg, dict) and isinstance(pg.get("data"), list):
                            items.extend(x for x in pg["data"] if isinstance(x, dict))

            # Featured tags gallery
            if isinstance(qkey, list) and qkey and qkey[0] == ["tack", "gallery"]:
                tacks = data.get("data")
                if isinstance(tacks, list):
                    for tack in tacks:
                        if isinstance(tack, dict):
                            cn = tack.get("codeName")
                            if isinstance(cn, str) and cn.strip() and cn not in seen_tags:
                                seen_tags.add(cn)
                                featured_tags.append(cn)

    return {
        "items": items,
        "featured_tags": featured_tags,
    }


def extract_artwork_detail_payload(raw_text: str) -> dict[str, Any] | None:
    """Parse a PixAI `/artwork/<id>` (.data or SSR HTML) response into an artwork dict."""
    decoded = decode_turbo_stream(raw_text)
    route = _unwrap_route_loader(decoded, "routes/_app.artwork.$idSlug")
    if not route:
        return None

    apollo = route.get("artworkApollo") if isinstance(route.get("artworkApollo"), dict) else {}
    art_data = apollo.get("artworkData") if isinstance(apollo.get("artworkData"), dict) else {}
    artwork = art_data.get("artwork") if isinstance(art_data.get("artwork"), dict) else {}

    item: dict[str, Any] = dict(artwork) if artwork else {}

    # Backfill from route-level metadata if Apollo data is partial.
    if not item.get("id") and apollo.get("artworkId"):
        item["id"] = str(apollo["artworkId"])
    if not item.get("title") and isinstance(route.get("title"), str):
        item["title"] = route["title"]
    if not item.get("createdAt") and isinstance(route.get("publishedTime"), str):
        item["createdAt"] = route["publishedTime"]

    # Merge route-level tags and artwork tacks into `tags`.
    merged_tags: list[str] = []
    for raw_t in route.get("tags") or []:
        if isinstance(raw_t, str) and raw_t.strip() and raw_t.strip() not in merged_tags:
            merged_tags.append(raw_t.strip())
    for tack in item.get("tacks") or []:
        if isinstance(tack, dict):
            name = tack.get("codeName") or tack.get("displayName") or tack.get("defaultName")
            if isinstance(name, str) and name.strip() and name.strip() not in merged_tags:
                merged_tags.append(name.strip())
    if merged_tags:
        item["tags"] = merged_tags

    if not item.get("author") and isinstance(route.get("author"), str):
        item["authorName"] = route["author"]

    summary = route.get("summary")
    if not item.get("prompts") and isinstance(summary, dict) and isinstance(summary.get("text"), str):
        item.setdefault("summaryText", summary["text"])

    return item if item else None


def _extract_extension(url: str) -> str:
    path = urllib.parse.urlparse(url).path.lower()
    for ext in ("webp", "png", "jpg", "jpeg", "gif"):
        if path.endswith(f".{ext}"):
            return ext
    return "webp"


def extract_media_from_item(
    item: dict,
    seen: set[str],
    source_tag: str | None = None,
) -> dict | None:
    """Normalize a PixAI artwork dict into a canonical GLXB v1 media record, or None if invalid/dup."""
    if not isinstance(item, dict):
        return None

    # Skip video-only records when no image URL exists
    if item.get("videoMediaId") and not isinstance(item.get("media"), dict):
        return None

    media = item.get("media") if isinstance(item.get("media"), dict) else {}
    media_urls = media.get("urls") if isinstance(media.get("urls"), list) else []
    variant_map: dict[str, str] = {}
    for entry in media_urls:
        if isinstance(entry, dict) and isinstance(entry.get("url"), str):
            variant = str(entry.get("variant") or "").upper()
            if variant and entry["url"].strip():
                variant_map[variant] = entry["url"].strip()

    raw_url = (
        media.get("publicUrl")
        or media.get("originalUrl")
        or variant_map.get("PUBLIC")
        or media.get("url")
        or media.get("thumbnailUrl")
        or variant_map.get("THUMBNAIL")
        or item.get("url")
    )
    if not isinstance(raw_url, str) or not raw_url.strip():
        return None
    url = raw_url.strip()

    thumb_url = media.get("thumbnailUrl") or variant_map.get("THUMBNAIL")
    if not isinstance(thumb_url, str) or not thumb_url.strip():
        thumb_url = None

    raw_id = item.get("id")
    item_id = str(raw_id).strip() if raw_id is not None and str(raw_id).strip() else None

    dedup_keys = [k for k in (item_id, url) if k]
    if any(k in seen for k in dedup_keys):
        return None
    for k in dedup_keys:
        seen.add(k)

    raw_prompt = item.get("prompts") or item.get("prompt")
    prompt = raw_prompt.strip() if isinstance(raw_prompt, str) and raw_prompt.strip() else None

    raw_title = item.get("title")
    title = raw_title.strip() if isinstance(raw_title, str) and raw_title.strip() else None

    author = item.get("author") if isinstance(item.get("author"), dict) else {}
    raw_username = author.get("username") or item.get("authorName")
    username = raw_username.strip() if isinstance(raw_username, str) and raw_username.strip() else None
    display_name = author.get("displayName")
    if not isinstance(display_name, str) or not display_name.strip():
        display_name = None

    width = media.get("width") if media.get("width") is not None else item.get("width")
    height = media.get("height") if media.get("height") is not None else item.get("height")
    blur_hash = item.get("imageBlurHash") or item.get("blurHash")
    liked_count = item.get("likedCount")
    is_sensitive = bool(item.get("isSensitive", False))
    created_at = item.get("createdAt")

    retrieval_tags: list[str] = []
    if source_tag:
        retrieval_tags.append(source_tag)
    raw_tags = item.get("tags")
    if isinstance(raw_tags, list):
        for t in raw_tags:
            name = t.get("name") if isinstance(t, dict) else (t if isinstance(t, str) else None)
            if isinstance(name, str) and name.strip() and name.strip() not in retrieval_tags:
                retrieval_tags.append(name.strip())

    source_project = (
        f"https://pixai.art/tags/artwork/{urllib.parse.quote(source_tag)}"
        if source_tag
        else "https://pixai.art/"
    )
    record_url = f"https://pixai.art/artwork/{item_id}" if item_id else url

    image_type = media.get("imageType")
    file_format = (
        image_type.strip().lower()
        if isinstance(image_type, str) and image_type.strip()
        else _extract_extension(url)
    )
    summary_text = item.get("summaryText") if isinstance(item.get("summaryText"), str) else None

    return {
        "id": item_id or url,
        "mediaId": item.get("mediaId"),
        "url": url,
        "original_url": url,
        "thumbnail_url": thumb_url,
        "title": title,
        "prompt": prompt,
        "username": username,
        "authorDisplayName": display_name,
        "authorId": item.get("authorId") or author.get("id"),
        "width": width,
        "height": height,
        "hash": blur_hash if isinstance(blur_hash, str) else None,
        "likedCount": liked_count,
        "isSensitive": is_sensitive,
        "visibility": item.get("visibility"),
        "createdAt": created_at,
        "source_project": source_project,
        "source_record_id": record_url,
        "file_metadata": {
            "file_format": file_format,
            "width": width,
            "height": height,
            "file_size_bytes": None,
            "content_hash": None,
            "perceptual_hash": blur_hash if isinstance(blur_hash, str) else None,
        },
        "original_prompt": prompt,
        "canonical_description": prompt or title or summary_text or f"PixAI artwork {item_id or url}",
        "visual_attributes": {},
        "prompt_aliases": [],
        "retrieval_tags": retrieval_tags,
        "extraction_source": record_url,
        "annotation_method": "pixai_turbo_stream_ssr",
        "failure_reason": None,
    }
