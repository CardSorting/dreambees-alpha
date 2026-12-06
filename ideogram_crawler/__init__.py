# [LAYER: UI]
"""Self-contained Ideogram.ai media extractor and sharded GLXB v1 JSONB storage."""

from .extractor import extract_media_from_asset
from .storage import (
    JSONB_MAGIC,
    JSONB_VERSION,
    atomic_write_bytes,
    atomic_write_text,
    encode_jsonb_shard,
    load_checkpoint,
    load_seen,
    merge_seen,
    save_checkpoint,
    save_seen,
)

__all__ = [
    "JSONB_MAGIC",
    "JSONB_VERSION",
    "atomic_write_bytes",
    "atomic_write_text",
    "encode_jsonb_shard",
    "extract_media_from_asset",
    "load_checkpoint",
    "load_seen",
    "merge_seen",
    "save_checkpoint",
    "save_seen",
]
