"""Parallel wave orchestration with bounded timeouts, stage-checkpointing, and adaptive backoff."""

import argparse
import concurrent.futures
import json
import signal
import subprocess
import sys
import time
from pathlib import Path

from autoroll.wave.storage import (
    WaveLock,
    append_phase_log,
    load_state,
    regenerate_handoff,
    safe_dir_name,
    save_state,
    utc_now_iso,
)

ELIGIBLE_STATUSES = ("ingested", "crawled", "crawling", "in_progress", "pending")
_STOP_REQUESTED = False


def _handle_signal(_signum, _frame):
    global _STOP_REQUESTED
    _STOP_REQUESTED = True


def run_subprocess_bounded(cmd: list, cwd: Path, timeout_secs: int) -> subprocess.CompletedProcess:
    try:
        return subprocess.run(
            cmd,
            cwd=cwd,
            capture_output=True,
            text=True,
            timeout=timeout_secs,
        )
    except subprocess.TimeoutExpired as e:
        raise RuntimeError(f"command timed out after {timeout_secs}s: {' '.join(cmd[:3])}") from e


def crawl_one(root: Path, account: dict, crawl_timeout: int) -> dict:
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
        )
    except RuntimeError as e:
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
    return {"username": username, "ok": True, "info": info, "out_dir": str(out_dir)}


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
) -> dict:
    state_path = root / "autoroll" / "state.json"
    phases_path = root / "autoroll" / "completed_phases.jsonl"
    handoff_path = root / "autoroll" / "handoff.md"
    data_dir = root / ".dreambees-local"

    t_wave_start = time.monotonic()
    state = load_state(state_path)

    batch = [a for a in state["accounts"] if a["status"] in ELIGIBLE_STATUSES][:wave_size]
    if not batch:
        return {"status": "idle", "remaining_pending": 0}

    # Stage 1: Crawl
    to_crawl = [a for a in batch if a["status"] in ("pending", "crawling", "in_progress")]
    for a in to_crawl:
        a["status"] = "crawling"
        a["attempts"] = a.get("attempts", 0) + 1
        a["last_attempt_at"] = utc_now_iso()
    save_state(state_path, state)

    t_crawl_start = time.monotonic()
    crawl_failures = 0
    if to_crawl:
        with concurrent.futures.ThreadPoolExecutor(max_workers=workers) as pool:
            futures = {pool.submit(crawl_one, root, a, crawl_timeout): a for a in to_crawl}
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

    # Stage 2: Single-open streaming ingest into D1Ledger
    to_ingest = [a for a in batch if a["status"] == "crawled"]
    shard_dirs = []
    for a in to_ingest:
        out_dir = a.get("out_dir") or str(
            data_dir / "crawl_shards" / safe_dir_name(a["username"])
        )
        if a.get("shards_written", 0) > 0 and Path(out_dir).is_dir():
            shard_dirs.append(out_dir)

    t_ingest_start = time.monotonic()
    if shard_dirs:
        ingest_res = run_subprocess_bounded(
            [str(bin_path), "lookup-ingest-shards", *shard_dirs, "--data-dir", str(data_dir)],
            cwd=root,
            timeout_secs=ingest_timeout,
        )
        if ingest_res.returncode != 0:
            raise RuntimeError(
                f"lookup-ingest-shards failed: {(ingest_res.stderr or ingest_res.stdout).strip()}"
            )
    for a in to_ingest:
        a["status"] = "ingested"
    save_state(state_path, state)
    ingest_secs = round(time.monotonic() - t_ingest_start, 2)

    # Stage 3: Auto-scaled compressed R2 backup (optionally skipping D1 full-snapshot compaction)
    to_finalize = [a for a in batch if a["status"] == "ingested"]
    t_backup_start = time.monotonic()
    backup_info = None
    if to_finalize:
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
            backup_res = run_subprocess_bounded(backup_cmd, cwd=root, timeout_secs=backup_timeout)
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

    wave_media = sum(a.get("media_recovered", 0) for a in to_finalize)
    phase_num = state["active_phase"]
    if to_finalize:
        state["active_phase"] = phase_num + 1
    save_state(state_path, state)

    if to_finalize and backup_info is not None:
        append_phase_log(
            phases_path,
            {
                "phase": phase_num,
                "wave_accounts": [a["username"] for a in to_finalize],
                "status": "completed",
                "wave_media_recovered": wave_media,
                "r2_shard_count": backup_info["shard_count"],
                "r2_total_records": backup_info["total_records"],
                "r2_total_bytes": backup_info["total_bytes"],
                "r2_total_raw_bytes": backup_info.get("total_raw_bytes", 0),
                "d1_compacted": compact_d1,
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
        "r2_total_records": backup_info["total_records"] if backup_info else None,
        "r2_shards": backup_info["shard_count"] if backup_info else None,
        "r2_compressed_bytes": comp_bytes,
        "compression_ratio": ratio,
        "d1_compacted": compact_d1,
        "elapsed_secs": round(time.monotonic() - t_wave_start, 2),
        "timings": {"crawl": crawl_secs, "ingest": ingest_secs, "backup": backup_secs},
        "remaining_pending": remaining,
    }


def main():
    signal.signal(signal.SIGINT, _handle_signal)
    signal.signal(signal.SIGTERM, _handle_signal)

    root = Path(__file__).resolve().parent.parent.parent
    parser = argparse.ArgumentParser(description="Hardened modular parallel wave recovery runner")
    parser.add_argument("--wave-size", type=int, default=16)
    parser.add_argument("--workers", type=int, default=8)
    parser.add_argument("--max-retries", type=int, default=3)
    parser.add_argument("--crawl-timeout", type=int, default=120)
    parser.add_argument("--ingest-timeout", type=int, default=180)
    parser.add_argument("--backup-timeout", type=int, default=120)
    parser.add_argument("--discover-timeout", type=int, default=90)
    parser.add_argument("--compact-every", type=int, default=5)
    parser.add_argument("--max-waves", type=int, default=1)
    parser.add_argument("--auto-discover", action="store_true")
    parser.add_argument("--discover-pages", type=int, default=20)
    parser.add_argument("--cooldown-secs", type=int, default=15)
    args = parser.parse_args()

    bin_path = root / "target" / "release" / "dreambees-omega"
    if not bin_path.exists():
        raise RuntimeError(f"release binary not found at {bin_path}; run cargo build --release")

    try:
        with WaveLock(root / "autoroll" / ".wave.lock"):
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
                )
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
                        ],
                        cwd=root,
                        timeout_secs=args.discover_timeout,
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
    except BlockingIOError:
        print(json.dumps({"status": "locked", "error": "another run_wave.py instance holds .wave.lock"}))
        sys.exit(2)
