# [LAYER: UI]
"""Extract media records from Ideogram.ai feed asset items."""

import urllib.parse


def _first_str(*values) -> str | None:
    for v in values:
        if isinstance(v, str) and v.strip():
            return v.strip()
    return None


def _extract_creator(item: dict) -> str | None:
    user = item.get("user") if isinstance(item.get("user"), dict) else {}
    creator_obj = item.get("creator") if isinstance(item.get("creator"), dict) else {}
    return _first_str(
        item.get("user_handle"),
        item.get("handle"),
        item.get("creator") if isinstance(item.get("creator"), str) else None,
        user.get("handle"),
        user.get("username"),
        creator_obj.get("handle"),
        creator_obj.get("username"),
    )


def _extract_extension(url: str) -> str:
    path = urllib.parse.urlparse(url).path.lower()
    for ext in ("webp", "png", "jpg", "jpeg"):
        if path.endswith(f".{ext}"):
            return ext
    return "png"


def extract_media_from_asset(item: dict, seen: set[str]) -> dict | None:
    """Parse an Ideogram feed asset item into a normalized media record, or None if duplicate/invalid."""
    if not isinstance(item, dict):
        return None

    response_id = _first_str(item.get("response_id"), item.get("id"))
    asset_id = _first_str(item.get("asset_id"), response_id)
    image_url = _first_str(item.get("image_url"), item.get("url"))
    if not image_url and response_id:
        image_url = f"https://ideogram.ai/assets/image/balanced/response/{response_id}@2k"
    if not image_url:
        return None

    dedup_keys = [k for k in (image_url, response_id, asset_id) if k]
    if any(k in seen for k in dedup_keys):
        return None
    for k in dedup_keys:
        seen.add(k)

    prompt = _first_str(item.get("prompt"), item.get("user_prompt"), item.get("caption"))
    user_handle = _extract_creator(item)
    post_url = _first_str(item.get("post_url")) or (
        f"https://ideogram.ai/g/{response_id}" if response_id else "https://ideogram.ai/explore"
    )
    visibility = _first_str(item.get("visibility")) or ("private" if item.get("is_private") else "public")
    source_project = f"https://ideogram.ai/u/{user_handle}" if user_handle else "https://ideogram.ai/explore"
    record_id = response_id or asset_id or image_url

    return {
        "original_url": image_url,
        "image_url": image_url,
        "response_id": response_id,
        "asset_id": asset_id,
        "prompt": prompt,
        "user_handle": user_handle,
        "creator": user_handle,
        "post_url": post_url,
        "visibility": visibility,
        "source_project": source_project,
        "source_record_id": f"https://ideogram.ai/g/{record_id}",
        "file_metadata": {
            "file_format": _extract_extension(image_url),
            "width": item.get("width"),
            "height": item.get("height"),
            "file_size_bytes": item.get("size"),
            "content_hash": None,
            "perceptual_hash": None,
        },
        "original_prompt": prompt,
        "canonical_description": prompt or f"Ideogram asset {record_id}",
        "visual_attributes": {},
        "prompt_aliases": [],
        "retrieval_tags": [],
        "extraction_source": post_url,
        "annotation_method": "ideogram_feed_extract_v1",
        "failure_reason": None,
    }
