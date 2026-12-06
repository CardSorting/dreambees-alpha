"""Extract image media records from Civitai /api/v1/images items."""

import urllib.parse


def _extract_extension(url: str) -> str:
    path = urllib.parse.urlparse(url).path.lower()
    for ext in ("webp", "png", "jpg", "jpeg"):
        if path.endswith(f".{ext}"):
            return ext
    return "jpeg"


def extract_media_from_item(item: dict, seen: set[str]) -> dict | None:
    """Parse a Civitai /api/v1/images item into a normalized media record, or None if invalid/duplicate."""
    if not isinstance(item, dict):
        return None
    if item.get("type", "image") != "image":
        return None

    raw_url = item.get("url")
    if not isinstance(raw_url, str) or not raw_url.strip():
        return None
    url = raw_url.strip()

    raw_id = item.get("id")
    item_id = str(raw_id).strip() if raw_id is not None and str(raw_id).strip() else None

    dedup_keys = [k for k in (item_id, url) if k]
    if any(k in seen for k in dedup_keys):
        return None
    for k in dedup_keys:
        seen.add(k)

    meta = item.get("meta") if isinstance(item.get("meta"), dict) else {}
    raw_prompt = meta.get("prompt")
    prompt = raw_prompt.strip() if isinstance(raw_prompt, str) and raw_prompt.strip() else None
    raw_neg = meta.get("negativePrompt")
    negative_prompt = raw_neg.strip() if isinstance(raw_neg, str) and raw_neg.strip() else None

    raw_username = item.get("username")
    username = raw_username.strip() if isinstance(raw_username, str) and raw_username.strip() else None
    post_id = item.get("postId")
    width = item.get("width")
    height = item.get("height")
    base_model = item.get("baseModel")
    blur_hash = item.get("hash")
    nsfw_level = item.get("nsfwLevel")
    created_at = item.get("createdAt")

    source_project = f"https://civitai.com/user/{username}" if username else "https://civitai.com/images"
    record_url = f"https://civitai.com/images/{item_id}" if item_id else url

    return {
        "id": raw_id,
        "url": url,
        "original_url": url,
        "prompt": prompt,
        "negativePrompt": negative_prompt,
        "username": username,
        "postId": post_id,
        "width": width,
        "height": height,
        "baseModel": base_model,
        "hash": blur_hash,
        "nsfwLevel": nsfw_level,
        "createdAt": created_at,
        "source_project": source_project,
        "source_record_id": record_url,
        "file_metadata": {
            "file_format": _extract_extension(url),
            "width": width,
            "height": height,
            "file_size_bytes": None,
            "content_hash": None,
            "perceptual_hash": blur_hash if isinstance(blur_hash, str) else None,
        },
        "original_prompt": prompt,
        "canonical_description": prompt or f"Civitai image {item_id or url}",
        "visual_attributes": {},
        "prompt_aliases": [],
        "retrieval_tags": [str(base_model)] if base_model else [],
        "extraction_source": record_url,
        "annotation_method": "civitai_images_api_v1",
        "failure_reason": None,
    }
