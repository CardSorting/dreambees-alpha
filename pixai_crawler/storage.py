# [LAYER: UI]
"""Crash-safe atomic storage, GLXB v1 JSONB shard encoder, checkpointing, and flock-safe seen_ids."""

import fcntl
import json
import os
import struct
import threading
import uuid
from pathlib import Path

JSONB_MAGIC = b"GLXB"
JSONB_VERSION = 1

DEFAULT_CHECKPOINT = {
    "mode": "tag",
    "locale": "",
    "active_tag": "original",
    "next_page": 1,
    "pending_tags": [],
    "completed_tags": [],
    "skipped_tags": {},
    "total_pages": 0,
    "total_media": 0,
    "shards_written": 0,
    "completed": False,
}


def atomic_write_bytes(path: Path, data: bytes) -> None:
    """Atomically write bytes to path using unique temp file + fsync + os.replace + dir fsync."""
    path = Path(path)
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
        try:
            fd = os.open(str(path.parent), os.O_RDONLY)
            try:
                os.fsync(fd)
            finally:
                os.close(fd)
        except OSError:
            pass
    except BaseException:
        try:
            if tmp.exists():
                tmp.unlink()
        except OSError:
            pass
        raise


def atomic_write_text(path: Path, text: str) -> None:
    """Atomically write UTF-8 text to path."""
    atomic_write_bytes(path, text.encode("utf-8"))


def encode_jsonb_shard(records: list[dict]) -> bytes:
    """Encode records into GLXB v1 binary shard format."""
    buf = bytearray()
    buf.extend(JSONB_MAGIC)
    buf.extend(struct.pack("<HI", JSONB_VERSION, len(records)))
    for rec in records:
        payload = json.dumps(rec, ensure_ascii=False, separators=(",", ":")).encode("utf-8")
        buf.extend(struct.pack("<I", len(payload)))
        buf.extend(payload)
    return bytes(buf)


def load_checkpoint(path: Path) -> dict:
    """Load checkpoint.json or return default checkpoint structure."""
    path = Path(path)
    ckpt = dict(DEFAULT_CHECKPOINT)
    ckpt["pending_tags"] = []
    ckpt["completed_tags"] = []
    ckpt["skipped_tags"] = {}
    if not path.exists():
        return ckpt
    data = json.loads(path.read_text(encoding="utf-8"))
    if isinstance(data, dict):
        ckpt.update(data)
    return ckpt


def save_checkpoint(path: Path, checkpoint: dict) -> None:
    """Atomically persist checkpoint.json."""
    payload = {
        "mode": checkpoint.get("mode", "tag"),
        "locale": checkpoint.get("locale", ""),
        "active_tag": checkpoint.get("active_tag"),
        "next_page": int(checkpoint.get("next_page", 1)),
        "pending_tags": list(checkpoint.get("pending_tags", [])),
        "completed_tags": list(checkpoint.get("completed_tags", [])),
        "skipped_tags": dict(checkpoint.get("skipped_tags", {})),
        "total_pages": int(checkpoint.get("total_pages", 0)),
        "total_media": int(checkpoint.get("total_media", 0)),
        "shards_written": int(checkpoint.get("shards_written", 0)),
        "completed": bool(checkpoint.get("completed", False)),
    }
    atomic_write_text(Path(path), json.dumps(payload, indent=2, ensure_ascii=False) + "\n")


def _read_seen_unlocked(path: Path) -> set[str]:
    if not path.exists():
        return set()
    return {line.strip() for line in path.read_text(encoding="utf-8").splitlines() if line.strip()}


def load_seen(path: Path) -> set[str]:
    """Load seen IDs/URLs from seen_ids.txt under shared fcntl.flock."""
    path = Path(path)
    if not path.exists():
        return set()
    lock_path = path.with_name(f".{path.name}.lock")
    lock_path.parent.mkdir(parents=True, exist_ok=True)
    with lock_path.open("a+", encoding="utf-8") as lf:
        fcntl.flock(lf.fileno(), fcntl.LOCK_SH)
        try:
            return _read_seen_unlocked(path)
        finally:
            fcntl.flock(lf.fileno(), fcntl.LOCK_UN)


def save_seen(path: Path, seen_ids: set[str]) -> None:
    """Atomically save seen_ids.txt under exclusive fcntl.flock."""
    path = Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    lock_path = path.with_name(f".{path.name}.lock")
    with lock_path.open("a+", encoding="utf-8") as lf:
        fcntl.flock(lf.fileno(), fcntl.LOCK_EX)
        try:
            content = "\n".join(sorted(seen_ids)) + ("\n" if seen_ids else "")
            atomic_write_text(path, content)
        finally:
            fcntl.flock(lf.fileno(), fcntl.LOCK_UN)


def merge_seen(path: Path, new_ids: set[str]) -> set[str]:
    """Atomically merge new_ids into seen_ids.txt under exclusive fcntl.flock."""
    path = Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    lock_path = path.with_name(f".{path.name}.lock")
    with lock_path.open("a+", encoding="utf-8") as lf:
        fcntl.flock(lf.fileno(), fcntl.LOCK_EX)
        try:
            merged = _read_seen_unlocked(path) | new_ids
            content = "\n".join(sorted(merged)) + ("\n" if merged else "")
            atomic_write_text(path, content)
            return merged
        finally:
            fcntl.flock(lf.fileno(), fcntl.LOCK_UN)


def append_seen(path: Path, new_ids: set[str] | list[str]) -> int:
    """Append only newly discovered IDs to seen_ids.txt under exclusive fcntl.flock (O(delta))."""
    if not new_ids:
        return 0
    path = Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    lock_path = path.with_name(f".{path.name}.lock")
    lines = [str(x).strip() for x in new_ids if str(x).strip()]
    if not lines:
        return 0
    payload = ("\n".join(lines) + "\n").encode("utf-8")
    with lock_path.open("a+", encoding="utf-8") as lf:
        fcntl.flock(lf.fileno(), fcntl.LOCK_EX)
        try:
            with path.open("ab") as f:
                f.write(payload)
                f.flush()
                os.fsync(f.fileno())
            return len(lines)
        finally:
            fcntl.flock(lf.fileno(), fcntl.LOCK_UN)
