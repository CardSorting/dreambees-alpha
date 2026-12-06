"""Extract image media records from Discord API or export message objects."""

import urllib.parse

IMAGE_EXTENSIONS = (".png", ".jpg", ".jpeg", ".webp")


def _extract_extension(url: str) -> str:
    path = urllib.parse.urlparse(url).path.lower()
    for ext in IMAGE_EXTENSIONS:
        if path.endswith(ext):
            return ext.lstrip(".")
    return "png"


def _is_image_attachment(att: dict) -> bool:
    content_type = att.get("content_type")
    if isinstance(content_type, str) and content_type.lower().startswith("image/"):
        return True
    for candidate in (att.get("filename"), att.get("url")):
        if isinstance(candidate, str):
            path = urllib.parse.urlparse(candidate).path.lower()
            if path.endswith(IMAGE_EXTENSIONS):
                return True
    return False


def _extract_author(msg: dict) -> dict | str | None:
    author = msg.get("author")
    if isinstance(author, dict):
        return {
            "id": author.get("id"),
            "username": author.get("username") or author.get("name"),
            "global_name": author.get("global_name") or author.get("nickname"),
        }
    return author


def _build_record(
    *,
    url: str,
    width: int | None,
    height: int | None,
    size: int | None,
    message_id: str,
    guild_id: str,
    channel_id: str,
    author: dict | str | None,
    timestamp: str | None,
    content: str | None,
    idx: int,
) -> dict:
    channel_url = f"https://discord.com/channels/{guild_id}/{channel_id}"
    message_url = f"{channel_url}/{message_id}" if message_id else channel_url
    prompt = content.strip() if isinstance(content, str) and content.strip() else None
    ext = _extract_extension(url)
    return {
        "original_url": url,
        "message_id": message_id,
        "guild_id": guild_id,
        "channel_id": channel_id,
        "author": author,
        "timestamp": timestamp,
        "content": content,
        "width": width,
        "height": height,
        "size": size,
        "source_project": channel_url,
        "source_record_id": f"{message_url}#media/{idx}",
        "file_metadata": {
            "file_format": ext,
            "width": width,
            "height": height,
            "file_size_bytes": size,
            "content_hash": None,
            "perceptual_hash": None,
        },
        "original_prompt": prompt,
        "canonical_description": prompt or f"Discord media in {channel_id} ({message_id})",
        "visual_attributes": {},
        "prompt_aliases": [],
        "retrieval_tags": [],
        "extraction_source": message_url,
        "annotation_method": "discord_media_extract_v1",
        "failure_reason": None,
    }


def extract_media_from_message(
    msg: dict,
    guild_id: str,
    channel_id: str,
    seen: set[str],
) -> list[dict]:
    """Extract deduplicated image records from a Discord message's attachments and embeds."""
    if not isinstance(msg, dict):
        return []

    message_id = str(msg.get("id") or "").strip()
    author = _extract_author(msg)
    timestamp = msg.get("timestamp")
    content = msg.get("content") if isinstance(msg.get("content"), str) else ""

    candidates: list[tuple[str, int | None, int | None, int | None]] = []

    attachments = msg.get("attachments")
    if isinstance(attachments, list):
        for att in attachments:
            if not isinstance(att, dict) or not _is_image_attachment(att):
                continue
            url = att.get("url") or att.get("proxy_url")
            if isinstance(url, str) and url.strip():
                candidates.append((url.strip(), att.get("width"), att.get("height"), att.get("size")))

    embeds = msg.get("embeds")
    if isinstance(embeds, list):
        for embed in embeds:
            if not isinstance(embed, dict):
                continue
            for key in ("image", "thumbnail"):
                media_obj = embed.get(key)
                if isinstance(media_obj, dict):
                    url = media_obj.get("url") or media_obj.get("proxy_url")
                    if isinstance(url, str) and url.strip():
                        candidates.append((url.strip(), media_obj.get("width"), media_obj.get("height"), None))

    out: list[dict] = []
    for idx, (url, width, height, size) in enumerate(candidates):
        dedup_key = url.split("?", 1)[0]
        if url in seen or dedup_key in seen:
            continue
        seen.add(url)
        seen.add(dedup_key)
        out.append(
            _build_record(
                url=url,
                width=width,
                height=height,
                size=size,
                message_id=message_id,
                guild_id=str(guild_id),
                channel_id=str(channel_id),
                author=author,
                timestamp=timestamp,
                content=content,
                idx=idx,
            )
        )
    return out
