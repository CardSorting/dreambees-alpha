# [LAYER: UI]
"""Host resource telemetry, circuit-breaker preflight guards, process-group isolation,
and live RSS memory watchdogs for crash-proof autoroll execution."""

from __future__ import annotations

import dataclasses
import os
import re
import shutil
import signal
import subprocess
import sys
import threading
import time
from pathlib import Path
from typing import Callable

GIB = 1024 * 1024 * 1024
MIB = 1024 * 1024


class SubprocessTimeoutError(RuntimeError):
    """Raised when a guarded subprocess exceeds its wall-clock timeout."""


class SubprocessMemoryLimitError(RuntimeError):
    """Raised when a guarded subprocess process group exceeds its RSS budget."""


class SubprocessInterruptedError(RuntimeError):
    """Raised when a guarded subprocess is terminated due to a parent stop signal."""


@dataclasses.dataclass(frozen=True)
class ResourceSnapshot:
    disk_path: str
    disk_total_bytes: int
    disk_free_bytes: int
    disk_used_pct: float
    mem_total_bytes: int | None
    mem_available_bytes: int | None
    mem_pressure_level: int | None  # macOS: 1=normal, 2=warn, 4=critical

    def to_dict(self) -> dict:
        return {
            "disk_path": self.disk_path,
            "disk_total_gb": round(self.disk_total_bytes / GIB, 2),
            "disk_free_gb": round(self.disk_free_bytes / GIB, 2),
            "disk_used_pct": round(self.disk_used_pct, 2),
            "mem_total_gb": round(self.mem_total_bytes / GIB, 2) if self.mem_total_bytes else None,
            "mem_available_gb": (
                round(self.mem_available_bytes / GIB, 2)
                if self.mem_available_bytes is not None
                else None
            ),
            "mem_pressure_level": self.mem_pressure_level,
        }


@dataclasses.dataclass(frozen=True)
class ResourceBudget:
    min_free_disk_gb: float = 2.0
    max_disk_used_pct: float = 95.0
    min_avail_mem_gb: float = 1.0
    max_pressure_level: int = 2  # macOS: 4=critical halts; 2=warn degrades


@dataclasses.dataclass(frozen=True)
class ResourceGuardDecision:
    ok: bool
    degraded: bool
    reasons: tuple[str, ...]
    snapshot: ResourceSnapshot

    def to_dict(self) -> dict:
        return {
            "ok": self.ok,
            "degraded": self.degraded,
            "reasons": list(self.reasons),
            "snapshot": self.snapshot.to_dict(),
        }


@dataclasses.dataclass
class GuardedProcessResult:
    returncode: int
    stdout: str
    stderr: str
    elapsed_secs: float
    peak_rss_mb: float
    truncated_output: bool = False


def _probe_darwin_memory() -> tuple[int | None, int | None, int | None]:
    total_bytes: int | None = None
    avail_bytes: int | None = None
    pressure_level: int | None = None

    try:
        out = subprocess.check_output(
            ["sysctl", "-n", "hw.memsize"], text=True, timeout=3, stderr=subprocess.DEVNULL
        ).strip()
        total_bytes = int(out)
    except Exception:
        pass

    try:
        out = subprocess.check_output(
            ["sysctl", "-n", "kern.memorystatus_vm_pressure_level"],
            text=True,
            timeout=3,
            stderr=subprocess.DEVNULL,
        ).strip()
        pressure_level = int(out)
    except Exception:
        pass

    try:
        vm = subprocess.check_output(
            ["vm_stat"], text=True, timeout=3, stderr=subprocess.DEVNULL
        )
        page_size = 4096
        m_ps = re.search(r"page size of (\d+) bytes", vm)
        if m_ps:
            page_size = int(m_ps.group(1))
        counts: dict[str, int] = {}
        for line in vm.splitlines():
            if ":" not in line:
                continue
            k, v = line.split(":", 1)
            v_clean = v.strip().rstrip(".")
            if v_clean.isdigit():
                counts[k.strip()] = int(v_clean)
        # On macOS, free + inactive + speculative + purgeable represent immediately reclaimable RAM.
        reclaimable_pages = (
            counts.get("Pages free", 0)
            + counts.get("Pages inactive", 0)
            + counts.get("Pages speculative", 0)
            + counts.get("Pages purgeable", 0)
        )
        if reclaimable_pages > 0:
            avail_bytes = reclaimable_pages * page_size
    except Exception:
        pass

    return total_bytes, avail_bytes, pressure_level


def _probe_linux_memory() -> tuple[int | None, int | None, int | None]:
    total_bytes: int | None = None
    avail_bytes: int | None = None
    meminfo = Path("/proc/meminfo")
    if meminfo.exists():
        try:
            for line in meminfo.read_text(encoding="utf-8").splitlines():
                if line.startswith("MemTotal:"):
                    total_bytes = int(line.split()[1]) * 1024
                elif line.startswith("MemAvailable:"):
                    avail_bytes = int(line.split()[1]) * 1024
        except Exception:
            pass
    return total_bytes, avail_bytes, None


def probe_host_resources(path: Path) -> ResourceSnapshot:
    probe_dir = path if path.exists() else path.parent
    usage = shutil.disk_usage(probe_dir)
    used_pct = ((usage.total - usage.free) / usage.total * 100.0) if usage.total > 0 else 0.0

    if sys.platform == "darwin":
        mem_total, mem_avail, pressure = _probe_darwin_memory()
    elif sys.platform.startswith("linux"):
        mem_total, mem_avail, pressure = _probe_linux_memory()
    else:
        mem_total, mem_avail, pressure = None, None, None

    return ResourceSnapshot(
        disk_path=str(probe_dir),
        disk_total_bytes=usage.total,
        disk_free_bytes=usage.free,
        disk_used_pct=used_pct,
        mem_total_bytes=mem_total,
        mem_available_bytes=mem_avail,
        mem_pressure_level=pressure,
    )


def default_child_rss_limit_mb(snapshot: ResourceSnapshot | None = None) -> int:
    """Compute a safe child RSS cap (~60% of host RAM, clamped to 2048..12288 MiB)."""
    snap = snapshot or probe_host_resources(Path.cwd())
    if snap.mem_total_bytes:
        host_mb = snap.mem_total_bytes // MIB
        return max(2048, min(12288, int(host_mb * 0.60)))
    return 4096


def evaluate_resource_guard(
    path: Path,
    budget: ResourceBudget | None = None,
    snapshot: ResourceSnapshot | None = None,
) -> ResourceGuardDecision:
    b = budget or ResourceBudget()
    snap = snapshot or probe_host_resources(path)
    hard_reasons: list[str] = []
    warn_reasons: list[str] = []

    min_free_bytes = int(b.min_free_disk_gb * GIB)
    if snap.disk_free_bytes < min_free_bytes:
        hard_reasons.append(
            f"free disk {snap.disk_free_bytes / GIB:.2f} GiB < floor {b.min_free_disk_gb:.2f} GiB"
        )
    elif snap.disk_free_bytes < min_free_bytes * 2:
        warn_reasons.append(
            f"low disk headroom ({snap.disk_free_bytes / GIB:.2f} GiB free)"
        )

    if snap.disk_used_pct >= b.max_disk_used_pct:
        hard_reasons.append(
            f"disk usage {snap.disk_used_pct:.1f}% >= ceiling {b.max_disk_used_pct:.1f}%"
        )
    elif snap.disk_used_pct >= max(0.0, b.max_disk_used_pct - 3.0):
        warn_reasons.append(f"elevated disk usage ({snap.disk_used_pct:.1f}%)")

    if snap.mem_available_bytes is not None:
        min_mem_bytes = int(b.min_avail_mem_gb * GIB)
        if snap.mem_available_bytes < min_mem_bytes:
            hard_reasons.append(
                f"available RAM {snap.mem_available_bytes / GIB:.2f} GiB < floor {b.min_avail_mem_gb:.2f} GiB"
            )
        elif snap.mem_available_bytes < min_mem_bytes * 2:
            warn_reasons.append(
                f"tight RAM headroom ({snap.mem_available_bytes / GIB:.2f} GiB available)"
            )

    if snap.mem_pressure_level is not None:
        if snap.mem_pressure_level > b.max_pressure_level:
            hard_reasons.append(
                f"critical OS memory pressure level {snap.mem_pressure_level} > {b.max_pressure_level}"
            )
        elif snap.mem_pressure_level >= 2:
            warn_reasons.append(f"OS memory pressure warning (level {snap.mem_pressure_level})")

    return ResourceGuardDecision(
        ok=len(hard_reasons) == 0,
        degraded=len(warn_reasons) > 0,
        reasons=tuple(hard_reasons + warn_reasons),
        snapshot=snap,
    )


def process_group_rss_mb(pgid: int) -> float:
    """Return aggregate Resident Set Size (MiB) of all processes in process group `pgid`."""
    try:
        out = subprocess.check_output(
            ["ps", "-o", "rss=", "-g", str(pgid)],
            text=True,
            timeout=2,
            stderr=subprocess.DEVNULL,
        )
    except Exception:
        return 0.0
    total_kb = 0
    for token in out.split():
        if token.isdigit():
            total_kb += int(token)
    return total_kb / 1024.0


def terminate_process_group(pgid: int, grace_secs: float = 2.0) -> None:
    """Reliably terminate an entire subprocess group (SIGTERM -> grace -> SIGKILL)."""
    try:
        os.killpg(pgid, signal.SIGTERM)
    except ProcessLookupError:
        return
    except PermissionError:
        return
    deadline = time.monotonic() + grace_secs
    while time.monotonic() < deadline:
        try:
            os.killpg(pgid, 0)
        except ProcessLookupError:
            return
        except PermissionError:
            return
        time.sleep(0.05)
    try:
        os.killpg(pgid, signal.SIGKILL)
    except (ProcessLookupError, PermissionError):
        pass


def _read_stream_bounded(stream, max_bytes: int, sink: list[bytes], truncated_flag: list[bool]) -> None:
    total = 0
    try:
        while True:
            chunk = stream.read(65536)
            if not chunk:
                break
            if total < max_bytes:
                remaining = max_bytes - total
                if len(chunk) > remaining:
                    sink.append(chunk[:remaining])
                    total += remaining
                    truncated_flag[0] = True
                else:
                    sink.append(chunk)
                    total += len(chunk)
            else:
                truncated_flag[0] = True
    finally:
        try:
            stream.close()
        except Exception:
            pass


def build_hardened_child_env(extra_env: dict[str, str] | None = None) -> dict[str, str]:
    """Build child environment enforcing bounded R2 cache, auto gzip snapshot, and disk floor."""
    env = os.environ.copy()
    env.setdefault("DREAMBEES_R2_CACHE_MB", "64")
    env.setdefault("DREAMBEES_MIN_FREE_DISK_MB", "512")
    env.setdefault("DREAMBEES_SNAPSHOT_COMPRESSION", "auto")
    if extra_env:
        env.update(extra_env)
    return env


def run_subprocess_guarded(
    cmd: list[str],
    cwd: Path,
    timeout_secs: int,
    max_rss_mb: int = 0,
    max_capture_bytes: int = 4 * MIB,
    poll_interval: float = 0.25,
    stop_check: Callable[[], bool] | None = None,
    extra_env: dict[str, str] | None = None,
) -> GuardedProcessResult:
    """Execute `cmd` in an isolated process group with bounded output capture,
    wall-clock timeout, graceful stop propagation, and live RSS memory watchdog."""
    t0 = time.monotonic()
    env = build_hardened_child_env(extra_env)
    proc = subprocess.Popen(
        cmd,
        cwd=cwd,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        start_new_session=True,
        env=env,
    )
    pgid = proc.pid

    stdout_chunks: list[bytes] = []
    stderr_chunks: list[bytes] = []
    stdout_trunc = [False]
    stderr_trunc = [False]

    t_out = threading.Thread(
        target=_read_stream_bounded,
        args=(proc.stdout, max_capture_bytes, stdout_chunks, stdout_trunc),
        daemon=True,
    )
    t_err = threading.Thread(
        target=_read_stream_bounded,
        args=(proc.stderr, max_capture_bytes, stderr_chunks, stderr_trunc),
        daemon=True,
    )
    t_out.start()
    t_err.start()

    peak_rss_mb = 0.0
    deadline = t0 + max(1, timeout_secs)

    try:
        while True:
            rc = proc.poll()
            if rc is not None:
                break

            now = time.monotonic()
            if stop_check is not None and stop_check():
                terminate_process_group(pgid)
                proc.wait(timeout=5)
                raise SubprocessInterruptedError(
                    f"command interrupted by stop signal: {' '.join(cmd[:3])}"
                )

            if now >= deadline:
                terminate_process_group(pgid)
                proc.wait(timeout=5)
                raise SubprocessTimeoutError(
                    f"command timed out after {timeout_secs}s: {' '.join(cmd[:3])}"
                )

            if max_rss_mb > 0:
                rss = process_group_rss_mb(pgid)
                if rss > peak_rss_mb:
                    peak_rss_mb = rss
                if rss > max_rss_mb:
                    terminate_process_group(pgid)
                    proc.wait(timeout=5)
                    raise SubprocessMemoryLimitError(
                        f"command exceeded RSS limit ({rss:.1f} MiB > {max_rss_mb} MiB): {' '.join(cmd[:3])}"
                    )

            time.sleep(min(poll_interval, max(0.02, deadline - now)))
    except BaseException:
        if proc.poll() is None:
            terminate_process_group(pgid)
            try:
                proc.wait(timeout=5)
            except Exception:
                pass
        raise
    finally:
        t_out.join(timeout=2.0)
        t_err.join(timeout=2.0)

    stdout_text = b"".join(stdout_chunks).decode("utf-8", errors="replace")
    stderr_text = b"".join(stderr_chunks).decode("utf-8", errors="replace")
    return GuardedProcessResult(
        returncode=proc.returncode,
        stdout=stdout_text,
        stderr=stderr_text,
        elapsed_secs=round(time.monotonic() - t0, 2),
        peak_rss_mb=round(peak_rss_mb, 1),
        truncated_output=stdout_trunc[0] or stderr_trunc[0],
    )
