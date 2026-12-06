# [LAYER: UI]
"""Hardened parallel wave orchestration with host resource circuit breakers,
process-group RSS watchdogs, chunked streaming ingestion, crash-safe checkpointing,
and operational subcommands (`run`, `status`, `doctor`, `retry-failed`, `compact`)."""

from __future__ import annotations

import argparse
import concurrent.futures
import json
import signal
import sys
import time
from collections import Counter
from pathlib import Path

from autoroll.wave.resources import (
    GuardedProcessResult,
    ResourceBudget,
    SubprocessInterruptedError,
    SubprocessMemoryLimitError,
    SubprocessTimeoutError,
    default_child_rss_limit_mb,
    evaluate_resource_guard,
    probe_host_resources,
    run_subprocess_guarded,
)
from autoroll.wave.storage import (
    WaveLock,
    WaveLockError,
    append_phase_log,
    cleanup_orphan_temp_files,
    inspect_wave_lock,
    list_orphan_temp_files,
    load_state,
    regenerate_handoff,
    safe_dir_name,
    save_state,
    utc_now_iso,
)

ELIGIBLE_STATUSES = ("ingested", "crawled", "crawling", "in_progress", "pending")
SUBCOMMANDS = {"run", "status", "doctor", "retry-failed", "compact"}
_STOP_REQUESTED = False


def _handle_signal(_signum, _frame):
    global _STOP_REQUESTED
    _STOP_REQUESTED = True


def _is_stop_requested() -> bool:
    return _STOP_REQUESTED


def run_subprocess_bounded(
    cmd: list[str],
    cwd: Path,
    timeout_secs: int,
    max_rss_mb: int = 0,
) -> GuardedProcessResult:
    """Execute `cmd` in an isolated process group with timeout and optional RSS watchdog."""
    return run_subprocess_guarded(
        cmd=cmd,
        cwd=cwd,
        timeout_secs=timeout_secs,
        max_rss_mb=max_rss_mb,
        stop_check=_is_stop_requested,
    )


def crawl_one(
    root: Path,
    account: dict,
    crawl_timeout: int,
    max_crawl_rss_mb: int = 1024,
) -> dict:
    username = account["username"]
    uid = account["uid"]
    out_dir = root / ".dreambees-local" / "crawl_shards" / safe_dir_name(username)
    try:
        res = run_subprocess_bounded(
            [
                sys.executable,
                str(root / "bin" / "crawl-mage-jsonb.py"),
                "--username",
                username,
                "--uid",
                uid,
                "--out-dir",
                str(out_dir),
                "--global-seen-db",
                str(root / ".dreambees-local" / "seen_image_ids.txt"),
                "--delay-ms",
                "40",
            ],
            cwd=root,
            timeout_secs=crawl_timeout,
            max_rss_mb=max_crawl_rss_mb,
        )
    except (SubprocessTimeoutError, SubprocessMemoryLimitError, SubprocessInterruptedError, RuntimeError) as e:
        return {"username": username, "ok": False, "error": str(e), "out_dir": str(out_dir)}

    if res.returncode != 0:
        err_msg = (res.stderr or res.stdout or "non-zero exit").strip()
        return {"username": username, "ok": False, "error": err_msg[-400:], "out_dir": str(out_dir)}
    try:
        info = json.loads(res.stdout)
    except json.JSONDecodeError as e:
        return {
            "username": username,
            "ok": False,
            "error": f"invalid crawler JSON: {e}",
            "out_dir": str(out_dir),
        }
    return {
        "username": username,
        "ok": True,
        "info": info,
        "out_dir": str(out_dir),
        "peak_rss_mb": res.peak_rss_mb,
    }


def _chunked(seq: list, size: int):
    step = max(1, size)
    for i in range(0, len(seq), step):
        yield seq[i : i + step]


def run_single_wave(
    root: Path,
    bin_path: Path,
    wave_size: int,
    workers: int,
    max_retries: int,
    crawl_timeout: int,
    ingest_timeout: int,
    backup_timeout: int,
    compact_d1: bool,
    resource_budget: ResourceBudget | None = None,
    max_child_rss_mb: int = 0,
    ingest_batch_dirs: int = 8,
    skip_empty_backup: bool = True,
) -> dict:
    state_path = root / "autoroll" / "state.json"
    phases_path = root / "autoroll" / "completed_phases.jsonl"
    handoff_path = root / "autoroll" / "handoff.md"
    data_dir = root / ".dreambees-local"
    data_dir.mkdir(parents=True, exist_ok=True)

    # Preflight circuit breaker: never launch heavy jobs on an exhausted host.
    guard = evaluate_resource_guard(data_dir, budget=resource_budget)
    if not guard.ok:
        return {
            "status": "paused_resource_guard",
            "reasons": list(guard.reasons),
            "resources": guard.snapshot.to_dict(),
        }

    effective_workers = max(1, workers)
    effective_wave_size = max(1, wave_size)
    if guard.degraded:
        effective_workers = max(1, min(effective_workers, 2))
        effective_wave_size = max(1, min(effective_wave_size, 4))

    t_wave_start = time.monotonic()
    state = load_state(state_path)

    batch = [a for a in state["accounts"] if a["status"] in ELIGIBLE_STATUSES][:effective_wave_size]
    if not batch:
        return {"status": "idle", "remaining_pending": 0}

    # Stage 1: Crawl
    to_crawl = [a for a in batch if a["status"] in ("pending", "crawling", "in_progress")]
    for a in to_crawl:
        a["status"] = "crawling"
        a["attempts"] = a.get("attempts", 0) + 1
        a["last_attempt_at"] = utc_now_iso()
    if to_crawl:
        save_state(state_path, state)

    t_crawl_start = time.monotonic()
    crawl_failures = 0
    if to_crawl:
        crawl_rss_cap = min(1024, max_child_rss_mb) if max_child_rss_mb > 0 else 1024
        with concurrent.futures.ThreadPoolExecutor(max_workers=effective_workers) as pool:
            futures = {
                pool.submit(crawl_one, root, a, crawl_timeout, crawl_rss_cap): a for a in to_crawl
            }
            for fut in concurrent.futures.as_completed(futures):
                a = futures[fut]
                res = fut.result()
                if not res["ok"]:
                    crawl_failures += 1
                    a["last_error"] = res["error"]
                    a["status"] = "failed" if a.get("attempts", 1) >= max_retries else "pending"
                else:
                    info = res["info"]
                    a["posts_crawled"] = info["total_posts"]
                    a["media_recovered"] = info["total_media"]
                    a["shards_written"] = info["shards_written"]
                    a["out_dir"] = res["out_dir"]
                    a["last_error"] = None
                    a["status"] = "crawled"
        save_state(state_path, state)
    crawl_secs = round(time.monotonic() - t_crawl_start, 2)

    # Stage 2: Chunked streaming ingest into D1Ledger
    to_ingest = [a for a in batch if a["status"] == "crawled"]
    shard_dirs = []
    for a in to_ingest:
        out_dir = a.get("out_dir") or str(
            data_dir / "crawl_shards" / safe_dir_name(a["username"])
        )
        if a.get("shards_written", 0) > 0 and Path(out_dir).is_dir():
            shard_dirs.append(out_dir)

    t_ingest_start = time.monotonic()
    peak_rust_rss_mb = 0.0
    if shard_dirs:
        guard_pre_ingest = evaluate_resource_guard(data_dir, budget=resource_budget)
        if not guard_pre_ingest.ok:
            return {
                "status": "paused_resource_guard",
                "stage": "ingest",
                "reasons": list(guard_pre_ingest.reasons),
                "resources": guard_pre_ingest.snapshot.to_dict(),
            }
        for dir_chunk in _chunked(shard_dirs, ingest_batch_dirs):
            ingest_res = run_subprocess_bounded(
                [str(bin_path), "lookup-ingest-shards", *dir_chunk, "--data-dir", str(data_dir)],
                cwd=root,
                timeout_secs=ingest_timeout,
                max_rss_mb=max_child_rss_mb,
            )
            peak_rust_rss_mb = max(peak_rust_rss_mb, getattr(ingest_res, "peak_rss_mb", 0.0))
            if ingest_res.returncode != 0:
                raise RuntimeError(
                    f"lookup-ingest-shards failed: {(ingest_res.stderr or ingest_res.stdout).strip()}"
                )
    if to_ingest:
        for a in to_ingest:
            a["status"] = "ingested"
        save_state(state_path, state)
    ingest_secs = round(time.monotonic() - t_ingest_start, 2)

    # Stage 3: Auto-scaled compressed R2 backup (skips redundant full export if wave added 0 media)
    to_finalize = [a for a in batch if a["status"] == "ingested"]
    wave_media = sum(a.get("media_recovered", 0) for a in to_finalize)
    t_backup_start = time.monotonic()
    backup_info = None
    backup_skipped = False

    if to_finalize:
        if skip_empty_backup and wave_media == 0:
            backup_skipped = True
            if compact_d1:
                compact_res = run_subprocess_bounded(
                    [str(bin_path), "lookup-compact", "--data-dir", str(data_dir)],
                    cwd=root,
                    timeout_secs=backup_timeout,
                    max_rss_mb=max_child_rss_mb,
                )
                peak_rust_rss_mb = max(peak_rust_rss_mb, getattr(compact_res, "peak_rss_mb", 0.0))
                if compact_res.returncode != 0:
                    raise RuntimeError(
                        f"lookup-compact failed: {(compact_res.stderr or compact_res.stdout).strip()}"
                    )
        else:
            guard_pre_backup = evaluate_resource_guard(data_dir, budget=resource_budget)
            if not guard_pre_backup.ok:
                return {
                    "status": "paused_resource_guard",
                    "stage": "backup",
                    "reasons": list(guard_pre_backup.reasons),
                    "resources": guard_pre_backup.snapshot.to_dict(),
                }
            total_assets_est = sum(
                a.get("media_recovered", 0)
                for a in state["accounts"]
                if a["status"] in ("completed", "ingested")
            )
            target_shards = str(min(1024, max(256, (total_assets_est // 100) + 1)))
            backup_cmd = [
                str(bin_path),
                "lookup-backup-shards",
                target_shards,
                "--data-dir",
                str(data_dir),
            ]
            if not compact_d1:
                backup_cmd.append("--no-compact")

            last_err = ""
            for attempt in range(3):
                backup_res = run_subprocess_bounded(
                    backup_cmd,
                    cwd=root,
                    timeout_secs=backup_timeout,
                    max_rss_mb=max_child_rss_mb,
                )
                peak_rust_rss_mb = max(peak_rust_rss_mb, getattr(backup_res, "peak_rss_mb", 0.0))
                if backup_res.returncode == 0:
                    backup_info = json.loads(backup_res.stdout)
                    break
                last_err = (backup_res.stderr or backup_res.stdout).strip()
                time.sleep(2 * (attempt + 1))
            if backup_info is None:
                raise RuntimeError(f"lookup-backup-shards failed after 3 attempts: {last_err}")

        for a in to_finalize:
            a["status"] = "completed"
    backup_secs = round(time.monotonic() - t_backup_start, 2)

    phase_num = state["active_phase"]
    if to_finalize:
        state["active_phase"] = phase_num + 1
    save_state(state_path, state)

    if to_finalize:
        append_phase_log(
            phases_path,
            {
                "phase": phase_num,
                "wave_accounts": [a["username"] for a in to_finalize],
                "status": "completed",
                "wave_media_recovered": wave_media,
                "backup_skipped": backup_skipped,
                "r2_shard_count": backup_info["shard_count"] if backup_info else None,
                "r2_total_records": backup_info["total_records"] if backup_info else None,
                "r2_total_bytes": backup_info["total_bytes"] if backup_info else None,
                "r2_total_raw_bytes": backup_info.get("total_raw_bytes", 0) if backup_info else 0,
                "d1_compacted": compact_d1,
                "peak_rust_rss_mb": peak_rust_rss_mb,
                "crawl_secs": crawl_secs,
                "ingest_secs": ingest_secs,
                "backup_secs": backup_secs,
                "completed_at": state["last_updated"],
            },
        )

    regenerate_handoff(handoff_path, state)

    remaining = sum(1 for a in state["accounts"] if a["status"] in ELIGIBLE_STATUSES)
    raw_bytes = backup_info.get("total_raw_bytes", 0) if backup_info else 0
    comp_bytes = backup_info.get("total_bytes", 0) if backup_info else 0
    ratio = round(raw_bytes / comp_bytes, 2) if comp_bytes > 0 else 0.0

    return {
        "status": "ok",
        "wave_phase": phase_num,
        "accounts_completed": len(to_finalize),
        "crawl_failures": crawl_failures,
        "wave_media_recovered": wave_media,
        "backup_skipped": backup_skipped,
        "r2_total_records": backup_info["total_records"] if backup_info else None,
        "r2_shards": backup_info["shard_count"] if backup_info else None,
        "r2_compressed_bytes": comp_bytes,
        "compression_ratio": ratio,
        "d1_compacted": compact_d1,
        "degraded_mode": guard.degraded,
        "peak_rust_rss_mb": peak_rust_rss_mb,
        "elapsed_secs": round(time.monotonic() - t_wave_start, 2),
        "timings": {"crawl": crawl_secs, "ingest": ingest_secs, "backup": backup_secs},
        "remaining_pending": remaining,
    }


def collect_status(root: Path) -> dict:
    autoroll_dir = root / "autoroll"
    data_dir = root / ".dreambees-local"
    state_path = autoroll_dir / "state.json"
    lock_info = inspect_wave_lock(autoroll_dir / ".wave.lock")
    resources = probe_host_resources(data_dir if data_dir.exists() else root)
    guard = evaluate_resource_guard(data_dir if data_dir.exists() else root, snapshot=resources)

    state_summary: dict = {"present": state_path.exists()}
    if state_path.exists():
        try:
            state = load_state(state_path)
            counts = Counter(a.get("status", "unknown") for a in state["accounts"])
            state_summary.update(
                {
                    "valid": True,
                    "active_phase": state["active_phase"],
                    "last_updated": state.get("last_updated"),
                    "total_accounts": len(state["accounts"]),
                    "total_media_recovered": sum(
                        int(a.get("media_recovered", 0) or 0) for a in state["accounts"]
                    ),
                    "counts": dict(counts),
                }
            )
        except Exception as exc:
            state_summary.update({"valid": False, "error": str(exc)})

    d1_dir = data_dir / "d1"
    d1_files = {}
    for name in (
        "ledger.snapshot.json",
        "ledger.snapshot.json.bak",
        "ledger.wal.jsonl",
        "ledger.wal.sealed.jsonl",
    ):
        p = d1_dir / name
        d1_files[name] = p.stat().st_size if p.exists() else 0

    return {
        "state": state_summary,
        "wave_lock": lock_info,
        "d1_bytes": d1_files,
        "d1_total_mb": round(sum(d1_files.values()) / (1024 * 1024), 2),
        "resource_guard": guard.to_dict(),
    }


def run_doctor(
    root: Path,
    bin_path: Path,
    repair: bool = False,
    verify_shards: bool = False,
) -> dict:
    autoroll_dir = root / "autoroll"
    data_dir = root / ".dreambees-local"
    d1_dir = data_dir / "d1"
    lock_path = autoroll_dir / ".wave.lock"
    state_path = autoroll_dir / "state.json"
    phases_path = autoroll_dir / "completed_phases.jsonl"

    issues: list[str] = []
    warnings: list[str] = []
    actions_taken: list[str] = []

    lock_info = inspect_wave_lock(lock_path)
    if lock_info["locked"]:
        issues.append(f"active .wave.lock held by {lock_info['holder']}")

    guard = evaluate_resource_guard(data_dir if data_dir.exists() else root)
    if not guard.ok:
        issues.extend(guard.reasons)
    elif guard.degraded:
        warnings.extend(guard.reasons)

    orphan_autoroll = list_orphan_temp_files(autoroll_dir)
    orphan_d1 = list_orphan_temp_files(d1_dir)
    if orphan_autoroll:
        issues.append(f"{len(orphan_autoroll)} orphan temp file(s) in autoroll/")
    if orphan_d1:
        issues.append(f"{len(orphan_d1)} orphan temp file(s) in .dreambees-local/d1/")

    # Check state.json + stuck crawling/in_progress accounts
    stuck_accounts: list[str] = []
    if state_path.exists():
        try:
            state = load_state(state_path)
            stuck_accounts = [
                a["username"]
                for a in state["accounts"]
                if a.get("status") in ("crawling", "in_progress")
            ]
            if stuck_accounts and not lock_info["locked"]:
                issues.append(
                    f"{len(stuck_accounts)} interrupted account(s) left in crawling/in_progress"
                )
        except Exception as exc:
            issues.append(f"state.json validation error: {exc}")
    else:
        issues.append("autoroll/state.json missing")

    # Validate completed_phases.jsonl line-by-line
    corrupt_phase_lines = 0
    if phases_path.exists():
        with phases_path.open("r", encoding="utf-8", errors="replace") as f:
            for line in f:
                s = line.strip()
                if not s:
                    continue
                try:
                    json.loads(s)
                except json.JSONDecodeError:
                    corrupt_phase_lines += 1
        if corrupt_phase_lines > 0:
            issues.append(f"{corrupt_phase_lines} corrupt JSON line(s) in completed_phases.jsonl")

    # Run low-memory Rust lookup-doctor if binary is available
    rust_doctor: dict | None = None
    if bin_path.exists() and data_dir.exists():
        cmd = [str(bin_path), "lookup-doctor", "--data-dir", str(data_dir)]
        if verify_shards:
            cmd.append("--verify-shards")
        res = run_subprocess_bounded(cmd, cwd=root, timeout_secs=120, max_rss_mb=2048)
        if res.returncode == 0:
            rust_doctor = json.loads(res.stdout)
            d1_info = rust_doctor.get("d1", {})
            if d1_info.get("sealed_wal_exists"):
                issues.append("unmerged ledger.wal.sealed.jsonl detected (run `compact` to finish)")
            if d1_info.get("wal_bytes", 0) > 256 * 1024 * 1024:
                issues.append(
                    f"large uncompacted D1 WAL ({d1_info['wal_bytes'] / (1024 * 1024):.1f} MiB); run `compact`"
                )
            if d1_info.get("snapshot_exists") and not d1_info.get("snapshot_compressed") and d1_info.get("snapshot_bytes", 0) > 512 * 1024 * 1024:
                issues.append(
                    f"uncompressed multi-hundred-MB D1 snapshot ({d1_info['snapshot_bytes'] / (1024 * 1024):.1f} MiB); run `compact` to compress ~6x"
                )
            if not rust_doctor.get("healthy", True):
                issues.append("lookup-doctor reported unhealthy D1/R2 state")
        else:
            issues.append(f"lookup-doctor failed: {(res.stderr or res.stdout).strip()[:200]}")

    if repair and not lock_info["locked"]:
        with WaveLock(lock_path, label="doctor_repair"):
            n_auto = cleanup_orphan_temp_files(autoroll_dir)
            if n_auto:
                actions_taken.append(f"removed {n_auto} orphan temp file(s) from autoroll/")
            n_d1 = cleanup_orphan_temp_files(d1_dir)
            if n_d1:
                actions_taken.append(f"removed {n_d1} orphan temp file(s) from .dreambees-local/d1/")
            if stuck_accounts and state_path.exists():
                state = load_state(state_path)
                requeued = 0
                for a in state["accounts"]:
                    if a.get("status") in ("crawling", "in_progress"):
                        a["status"] = "pending"
                        requeued += 1
                if requeued:
                    save_state(state_path, state)
                    regenerate_handoff(autoroll_dir / "handoff.md", state)
                    actions_taken.append(f"re-queued {requeued} interrupted account(s) to pending")

    return {
        "healthy": len(issues) == 0,
        "issues": issues,
        "warnings": warnings,
        "actions_taken": actions_taken,
        "wave_lock": lock_info,
        "resource_guard": guard.to_dict(),
        "rust_doctor": rust_doctor,
    }


def retry_failed_accounts(
    root: Path,
    limit: int = 0,
    account_filter: str | None = None,
) -> dict:
    autoroll_dir = root / "autoroll"
    state_path = autoroll_dir / "state.json"
    with WaveLock(autoroll_dir / ".wave.lock", label="retry_failed"):
        state = load_state(state_path)
        reset_names: list[str] = []
        for a in state["accounts"]:
            if a.get("status") != "failed":
                continue
            if account_filter and a.get("username") != account_filter:
                continue
            a["status"] = "pending"
            a["attempts"] = 0
            a["last_error"] = None
            reset_names.append(a["username"])
            if limit > 0 and len(reset_names) >= limit:
                break
        if reset_names:
            save_state(state_path, state)
            regenerate_handoff(autoroll_dir / "handoff.md", state)
    return {"requeued_count": len(reset_names), "requeued_accounts": reset_names}


def run_compact_command(
    root: Path,
    bin_path: Path,
    timeout_secs: int,
    max_rss_mb: int,
    budget: ResourceBudget,
) -> dict:
    data_dir = root / ".dreambees-local"
    guard = evaluate_resource_guard(data_dir, budget=budget)
    if not guard.ok:
        return {
            "status": "paused_resource_guard",
            "reasons": list(guard.reasons),
            "resources": guard.snapshot.to_dict(),
        }
    with WaveLock(root / "autoroll" / ".wave.lock", label="compact"):
        res = run_subprocess_bounded(
            [str(bin_path), "lookup-compact", "--data-dir", str(data_dir)],
            cwd=root,
            timeout_secs=timeout_secs,
            max_rss_mb=max_rss_mb,
        )
        if res.returncode != 0:
            raise RuntimeError(f"lookup-compact failed: {(res.stderr or res.stdout).strip()}")
        out = json.loads(res.stdout)
        out["peak_rss_mb"] = res.peak_rss_mb
        return out


def _add_run_arguments(parser: argparse.ArgumentParser) -> None:
    parser.add_argument("--wave-size", type=int, default=16)
    parser.add_argument("--workers", type=int, default=8)
    parser.add_argument("--max-retries", type=int, default=3)
    parser.add_argument("--crawl-timeout", type=int, default=120)
    parser.add_argument("--ingest-timeout", type=int, default=300)
    parser.add_argument("--backup-timeout", type=int, default=600)
    parser.add_argument("--discover-timeout", type=int, default=90)
    parser.add_argument("--compact-every", type=int, default=5)
    parser.add_argument("--max-waves", type=int, default=1)
    parser.add_argument("--auto-discover", action="store_true")
    parser.add_argument("--discover-pages", type=int, default=20)
    parser.add_argument("--cooldown-secs", type=int, default=15)
    parser.add_argument("--ingest-batch-dirs", type=int, default=8)
    parser.add_argument("--min-free-disk-gb", type=float, default=2.0)
    parser.add_argument("--max-disk-used-pct", type=float, default=95.0)
    parser.add_argument("--min-avail-mem-gb", type=float, default=1.0)
    parser.add_argument(
        "--max-child-rss-mb",
        type=int,
        default=0,
        help="RSS cap per child process group in MiB (0 = auto ~55%% of host RAM)",
    )
    parser.add_argument(
        "--force-empty-backup",
        action="store_true",
        help="Re-export R2 shards even when a wave recovers 0 new media",
    )


def _parse_cli_args(argv: list[str]) -> argparse.Namespace:
    # Backwards-compatible CLI: if first arg is not a subcommand, default to `run`.
    if not argv or argv[0] not in SUBCOMMANDS and argv[0] not in ("-h", "--help"):
        argv = ["run", *argv]

    parser = argparse.ArgumentParser(
        prog="run_wave.py",
        description="Hardened resource-guarded wave recovery runner (`run`, `status`, `doctor`, `retry-failed`, `compact`)",
    )
    sub = parser.add_subparsers(dest="command", required=True)

    p_run = sub.add_parser("run", help="Run one or more parallel recovery waves (default)")
    _add_run_arguments(p_run)

    sub.add_parser("status", help="Show autoroll state, lock status, D1 sizes, and host health")

    p_doc = sub.add_parser("doctor", help="Audit state, locks, D1/R2 integrity, and host health")
    p_doc.add_argument("--repair", action="store_true", help="Clean orphan temps and requeue interrupted accounts")
    p_doc.add_argument("--verify-shards", action="store_true", help="Verify SHA-256 checksums of all R2 shards")

    p_retry = sub.add_parser("retry-failed", help="Reset exhausted failed accounts back to pending")
    p_retry.add_argument("--limit", type=int, default=0, help="Max failed accounts to reset (0 = all)")
    p_retry.add_argument("--account", default=None, help="Reset only this exact username")

    p_compact = sub.add_parser("compact", help="Run resource-guarded zero-clone D1 streaming compaction")
    p_compact.add_argument("--timeout", type=int, default=600)
    p_compact.add_argument("--min-free-disk-gb", type=float, default=2.0)
    p_compact.add_argument("--max-disk-used-pct", type=float, default=95.0)
    p_compact.add_argument("--min-avail-mem-gb", type=float, default=1.0)
    p_compact.add_argument("--max-child-rss-mb", type=int, default=0)

    return parser.parse_args(argv)


def main(argv: list[str] | None = None):
    signal.signal(signal.SIGINT, _handle_signal)
    signal.signal(signal.SIGTERM, _handle_signal)

    root = Path(__file__).resolve().parent.parent.parent
    args = _parse_cli_args(sys.argv[1:] if argv is None else argv)
    bin_path = root / "target" / "release" / "dreambees-omega"

    try:
        if args.command == "status":
            print(json.dumps(collect_status(root), indent=2))
            return

        if args.command == "doctor":
            report = run_doctor(
                root=root,
                bin_path=bin_path,
                repair=args.repair,
                verify_shards=args.verify_shards,
            )
            print(json.dumps(report, indent=2))
            if not report["healthy"] and not args.repair:
                sys.exit(1)
            return

        if args.command == "retry-failed":
            print(json.dumps(retry_failed_accounts(root, limit=args.limit, account_filter=args.account), indent=2))
            return

        if args.command == "compact":
            if not bin_path.exists():
                raise RuntimeError(f"release binary not found at {bin_path}; run cargo build --release")
            budget = ResourceBudget(
                min_free_disk_gb=args.min_free_disk_gb,
                max_disk_used_pct=args.max_disk_used_pct,
                min_avail_mem_gb=args.min_avail_mem_gb,
            )
            rss_cap = args.max_child_rss_mb or default_child_rss_limit_mb()
            print(json.dumps(run_compact_command(root, bin_path, args.timeout, rss_cap, budget), indent=2))
            return

        # `run` command
        if not bin_path.exists():
            raise RuntimeError(f"release binary not found at {bin_path}; run cargo build --release")

        budget = ResourceBudget(
            min_free_disk_gb=args.min_free_disk_gb,
            max_disk_used_pct=args.max_disk_used_pct,
            min_avail_mem_gb=args.min_avail_mem_gb,
        )
        rss_cap = args.max_child_rss_mb or default_child_rss_limit_mb()

        with WaveLock(root / "autoroll" / ".wave.lock", label="run_wave"):
            current_workers = max(1, args.workers)
            waves_run = 0
            discover_toggle = 0

            while not _STOP_REQUESTED and waves_run < args.max_waves:
                compact_now = args.compact_every > 0 and (
                    (waves_run + 1) % args.compact_every == 0 or waves_run + 1 == args.max_waves
                )
                summary = run_single_wave(
                    root=root,
                    bin_path=bin_path,
                    wave_size=args.wave_size,
                    workers=current_workers,
                    max_retries=args.max_retries,
                    crawl_timeout=args.crawl_timeout,
                    ingest_timeout=args.ingest_timeout,
                    backup_timeout=args.backup_timeout,
                    compact_d1=compact_now,
                    resource_budget=budget,
                    max_child_rss_mb=rss_cap,
                    ingest_batch_dirs=args.ingest_batch_dirs,
                    skip_empty_backup=not args.force_empty_backup,
                )
                if summary.get("status") == "paused_resource_guard":
                    print(json.dumps(summary, indent=2), flush=True)
                    sys.exit(3)

                if summary.get("status") == "idle":
                    if not args.auto_discover:
                        print(json.dumps(summary, indent=2))
                        break
                    order_by = "recent" if discover_toggle % 2 == 0 else "featured"
                    discover_toggle += 1
                    disc_res = run_subprocess_bounded(
                        [
                            sys.executable,
                            str(root / "bin" / "discover-mage-accounts.py"),
                            "--order-by",
                            order_by,
                            "--max-pages",
                            str(args.discover_pages),
                            "--delay-ms",
                            "60",
                            "--skip-lock",
                        ],
                        cwd=root,
                        timeout_secs=args.discover_timeout,
                        max_rss_mb=1024,
                    )
                    newly = (
                        json.loads(disc_res.stdout).get("newly_discovered", 0)
                        if disc_res.returncode == 0
                        else 0
                    )
                    if newly == 0:
                        print(json.dumps({"status": "idle", "message": "No new accounts discovered"}))
                        break
                    continue

                waves_run += 1
                print(json.dumps(summary, indent=2), flush=True)

                attempted = summary["accounts_completed"] + summary["crawl_failures"]
                if attempted > 0 and (summary["crawl_failures"] / attempted) >= 0.5:
                    current_workers = max(2, current_workers // 2)
                    time.sleep(args.cooldown_secs)
                elif summary["remaining_pending"] == 0 and not args.auto_discover:
                    break
    except WaveLockError as exc:
        print(
            json.dumps(
                {
                    "status": "locked",
                    "error": "another run_wave.py instance holds .wave.lock",
                    "holder": exc.holder,
                }
            )
        )
        sys.exit(2)
    except BlockingIOError:
        print(json.dumps({"status": "locked", "error": "another run_wave.py instance holds .wave.lock"}))
        sys.exit(2)
