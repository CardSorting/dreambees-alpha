"""Atomic state persistence, advisory file locking, phase logging, and handoff rendering."""

import fcntl
import json
import os
import re
from datetime import datetime, timezone
from pathlib import Path


def utc_now_iso() -> str:
    return datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def safe_dir_name(username: str) -> str:
    return re.sub(r"[^A-Za-z0-9_.-]+", "_", username).strip("_") or "account"


def atomic_write_text(path: Path, text: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.with_name(f".{path.name}.tmp.{os.getpid()}")
    with tmp.open("w", encoding="utf-8") as f:
        f.write(text)
        f.flush()
        os.fsync(f.fileno())
    os.replace(tmp, path)


class WaveLock:
    """Non-blocking exclusive advisory file lock (`fcntl.flock`) with PID metadata."""

    def __init__(self, lock_path: Path):
        self.lock_path = lock_path
        self._fp = None

    def __enter__(self):
        self.lock_path.parent.mkdir(parents=True, exist_ok=True)
        self._fp = self.lock_path.open("w", encoding="utf-8")
        try:
            fcntl.flock(self._fp.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            self._fp.close()
            self._fp = None
            raise
        self._fp.write(json.dumps({"pid": os.getpid(), "acquired_at": utc_now_iso()}) + "\n")
        self._fp.flush()
        return self

    def __exit__(self, exc_type, exc_val, exc_tb):
        if self._fp is not None:
            try:
                fcntl.flock(self._fp.fileno(), fcntl.LOCK_UN)
            finally:
                self._fp.close()
                self._fp = None


def load_state(state_path: Path) -> dict:
    try:
        return json.loads(state_path.read_text(encoding="utf-8"))
    except (json.JSONDecodeError, OSError):
        bak_path = state_path.with_name(f"{state_path.name}.bak")
        if bak_path.exists():
            return json.loads(bak_path.read_text(encoding="utf-8"))
        raise


def save_state(state_path: Path, state: dict) -> None:
    state["last_updated"] = utc_now_iso()
    if state_path.exists():
        try:
            existing = state_path.read_text(encoding="utf-8")
            json.loads(existing)
            atomic_write_text(state_path.with_name(f"{state_path.name}.bak"), existing)
        except (json.JSONDecodeError, OSError):
            pass
    atomic_write_text(state_path, json.dumps(state, indent=2) + "\n")


def append_phase_log(phases_path: Path, entry: dict) -> None:
    phases_path.parent.mkdir(parents=True, exist_ok=True)
    with phases_path.open("a", encoding="utf-8") as f:
        f.write(json.dumps(entry) + "\n")
        f.flush()
        os.fsync(f.fileno())


def regenerate_handoff(handoff_path: Path, state: dict) -> None:
    completed = [a for a in state["accounts"] if a["status"] == "completed"]
    queued = [
        a
        for a in state["accounts"]
        if a["status"] in ("pending", "crawling", "crawled", "ingested", "in_progress")
    ]
    failed = [a for a in state["accounts"] if a["status"] == "failed"]
    lines = [
        "<!-- [LAYER: UI] -->",
        "# Auto-Roll Phase Manager & Task Handoff",
        "",
        f"**Last Updated:** {state['last_updated']}  ",
        "**Mode:** Modular Parallel Wave Recovery (auto-scaled `GLXB` v2 compressed shards)  ",
        f"**Active Phase:** {state['active_phase']}  ",
        f"**Completed Accounts:** {len(completed)} | **Queued Accounts:** {len(queued)} | **Failed:** {len(failed)}",
        "",
        "## Completed Accounts",
        "",
        "| Account | UID | Posts Crawled | Media Recovered | Shards |",
        "|---|---|---|---|---|",
    ]
    for a in completed:
        lines.append(
            f"| `{a['username']}` | `{a['uid']}` | {a.get('posts_crawled', 0)} | {a.get('media_recovered', 0)} | {a.get('shards_written', 0)} |"
        )
    lines.extend(["", "## Queued Accounts", ""])
    for a in queued[:30]:
        lines.append(f"- `{a['username']}` (`{a['uid']}`) — `{a['status']}`")
    if len(queued) > 30:
        lines.append(f"- ...and {len(queued) - 30} more")
    if failed:
        lines.extend(["", "## Failed Accounts (Exhausted Retries)", ""])
        for a in failed[:20]:
            err = a.get("last_error", "unknown error")
            lines.append(f"- `{a['username']}` (`{a['uid']}`) — `{err}`")
    atomic_write_text(handoff_path, "\n".join(lines) + "\n")
