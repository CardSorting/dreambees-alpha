# [LAYER: UI]
"""Crash-safe atomic state persistence, non-truncating OS advisory locking (`flock`),
state schema validation, phase logging, and handoff rendering."""

from __future__ import annotations

import fcntl
import json
import os
import re
import socket
import threading
import uuid
from datetime import datetime, timezone
from pathlib import Path


def utc_now_iso() -> str:
    return datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def safe_dir_name(username: str) -> str:
    return re.sub(r"[^A-Za-z0-9_.-]+", "_", username).strip("_") or "account"


def fsync_dir(directory: Path) -> None:
    """Best-effort directory fsync so atomic renames survive power loss or kernel panic."""
    try:
        fd = os.open(str(directory), os.O_RDONLY)
        try:
            os.fsync(fd)
        finally:
            os.close(fd)
    except OSError:
        pass


def atomic_write_text(path: Path, text: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.with_name(
        f".{path.name}.tmp.{os.getpid()}.{threading.get_ident()}.{uuid.uuid4().hex[:8]}"
    )
    try:
        with tmp.open("w", encoding="utf-8") as f:
            f.write(text)
            f.flush()
            os.fsync(f.fileno())
        os.replace(tmp, path)
        fsync_dir(path.parent)
    except BaseException:
        try:
            if tmp.exists():
                tmp.unlink()
        except OSError:
            pass
        raise


class WaveLockError(BlockingIOError):
    """Raised when `.wave.lock` is already held by another live process."""

    def __init__(self, message: str, holder: dict | None = None):
        super().__init__(message)
        self.holder = holder


class WaveLock:
    """Non-blocking exclusive OS advisory file lock (`fcntl.flock`) with safe metadata.

    Opens the lockfile with `O_RDWR | O_CREAT` (never truncating before the lock is acquired!)
    so a contending process can never wipe out the active holder's PID metadata.
    Never unlinks the lockfile on release so concurrent processes always synchronize on the
    exact same inode.
    """

    def __init__(self, lock_path: Path, label: str = "run_wave"):
        self.lock_path = lock_path
        self.label = label
        self._fd: int | None = None

    def __enter__(self):
        self.lock_path.parent.mkdir(parents=True, exist_ok=True)
        fd = os.open(str(self.lock_path), os.O_RDWR | os.O_CREAT, 0o644)
        try:
            fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError as exc:
            holder = _read_lock_holder_fd(fd)
            os.close(fd)
            raise WaveLockError(
                f"lock {self.lock_path} is held by another process", holder=holder
            ) from exc

        self._fd = fd
        payload = (
            json.dumps(
                {
                    "pid": os.getpid(),
                    "host": socket.gethostname(),
                    "label": self.label,
                    "acquired_at": utc_now_iso(),
                }
            )
            + "\n"
        ).encode("utf-8")
        os.ftruncate(fd, 0)
        os.lseek(fd, 0, os.SEEK_SET)
        os.write(fd, payload)
        os.fsync(fd)
        return self

    def __exit__(self, exc_type, exc_val, exc_tb):
        if self._fd is not None:
            fd = self._fd
            self._fd = None
            try:
                fcntl.flock(fd, fcntl.LOCK_UN)
            finally:
                os.close(fd)


def _read_lock_holder_fd(fd: int) -> dict | None:
    try:
        os.lseek(fd, 0, os.SEEK_SET)
        raw = os.read(fd, 4096).decode("utf-8", errors="replace").strip()
        if not raw:
            return None
        parsed = json.loads(raw)
        return parsed if isinstance(parsed, dict) else {"raw": raw}
    except Exception:
        return None


def inspect_wave_lock(lock_path: Path) -> dict:
    """Non-destructively probe whether `lock_path` is actively locked by a live process."""
    if not lock_path.exists():
        return {"exists": False, "locked": False, "holder": None}
    fd = os.open(str(lock_path), os.O_RDWR)
    try:
        holder = _read_lock_holder_fd(fd)
        try:
            fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            return {"exists": True, "locked": True, "holder": holder}
        fcntl.flock(fd, fcntl.LOCK_UN)
        return {"exists": True, "locked": False, "holder": holder}
    finally:
        os.close(fd)


def validate_state(data: object) -> dict:
    if not isinstance(data, dict):
        raise ValueError("autoroll state root must be a JSON object")
    accounts = data.get("accounts")
    if not isinstance(accounts, list):
        raise ValueError("autoroll state missing 'accounts' list")
    if not isinstance(data.get("active_phase"), int):
        raise ValueError("autoroll state missing integer 'active_phase'")
    return data


def load_state(state_path: Path) -> dict:
    primary_err: Exception | None = None
    if state_path.exists():
        try:
            return validate_state(json.loads(state_path.read_text(encoding="utf-8")))
        except (json.JSONDecodeError, OSError, ValueError) as exc:
            primary_err = exc

    bak_path = state_path.with_name(f"{state_path.name}.bak")
    if bak_path.exists():
        return validate_state(json.loads(bak_path.read_text(encoding="utf-8")))

    if primary_err is not None:
        raise primary_err
    raise FileNotFoundError(f"autoroll state not found at {state_path}")


def save_state(state_path: Path, state: dict) -> None:
    validate_state(state)
    state["last_updated"] = utc_now_iso()
    if state_path.exists():
        try:
            existing = state_path.read_text(encoding="utf-8")
            validate_state(json.loads(existing))
            atomic_write_text(state_path.with_name(f"{state_path.name}.bak"), existing)
        except (json.JSONDecodeError, OSError, ValueError):
            pass
    atomic_write_text(state_path, json.dumps(state, indent=2) + "\n")


def append_phase_log(phases_path: Path, entry: dict) -> None:
    phases_path.parent.mkdir(parents=True, exist_ok=True)
    with phases_path.open("a", encoding="utf-8") as f:
        f.write(json.dumps(entry) + "\n")
        f.flush()
        os.fsync(f.fileno())


def list_orphan_temp_files(directory: Path) -> list[Path]:
    if not directory.is_dir():
        return []
    found: list[Path] = []
    for p in directory.iterdir():
        name = p.name
        if p.is_file() and name.startswith(".") and (".tmp." in name or ".baklink." in name):
            found.append(p)
    return sorted(found)


def cleanup_orphan_temp_files(directory: Path) -> int:
    removed = 0
    for p in list_orphan_temp_files(directory):
        try:
            p.unlink()
            removed += 1
        except OSError:
            pass
    if removed > 0:
        fsync_dir(directory)
    return removed


def regenerate_handoff(handoff_path: Path, state: dict) -> None:
    completed = [a for a in state["accounts"] if a.get("status") == "completed"]
    queued = [
        a
        for a in state["accounts"]
        if a.get("status") in ("pending", "crawling", "crawled", "ingested", "in_progress")
    ]
    failed = [a for a in state["accounts"] if a.get("status") == "failed"]
    lines = [
        "<!-- [LAYER: UI] -->",
        "# Auto-Roll Phase Manager & Task Handoff",
        "",
        f"**Last Updated:** {state['last_updated']}  ",
        "**Mode:** Hardened Resource-Guarded Parallel Wave Recovery (`GLXB` v2 compressed shards + streaming `D1Ledger`)  ",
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
