#!/usr/bin/env python3
"""Auto-rolling phase runner for Mage.space account recovery, GALX D1 ingestion, and R2 sharded backup."""

import json
import re
import subprocess
import sys
from datetime import datetime, timezone
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
STATE_PATH = ROOT / "autoroll" / "state.json"
PHASES_PATH = ROOT / "autoroll" / "completed_phases.jsonl"
HANDOFF_PATH = ROOT / "autoroll" / "handoff.md"


def safe_dir_name(username: str) -> str:
    return re.sub(r"[^A-Za-z0-9_.-]+", "_", username).strip("_") or "account"


def regenerate_handoff(state: dict):
    completed = [a for a in state["accounts"] if a["status"] == "completed"]
    pending = [a for a in state["accounts"] if a["status"] in ("pending", "in_progress")]
    lines = [
        "<!-- [LAYER: UI] -->",
        "# Auto-Roll Phase Manager & Task Handoff",
        "",
        f"**Last Updated:** {state['last_updated']}  ",
        f"**Schedule:** `{state.get('pause_between_phases_cron', '*/5 * * * *')}` (pause/break between completed phases)  ",
        f"**Active Phase:** {state['active_phase']}  ",
        f"**Completed Accounts:** {len(completed)} | **Queued Accounts:** {len(pending)}",
        "",
        "## Completed Accounts",
        "",
        "| Account | UID | Posts Crawled | Media Recovered | Shards |",
        "|---|---|---|---|---|",
    ]
    for a in completed:
        lines.append(
            f"| `{a['username']}` | `{a['uid']}` | {a['posts_crawled']} | {a['media_recovered']} | {a['shards_written']} |"
        )
    lines.extend(["", "## Queued Accounts", ""])
    for a in pending:
        lines.append(f"- `{a['username']}` (`{a['uid']}`) — `{a['status']}`")
    HANDOFF_PATH.write_text("\n".join(lines) + "\n")


def main():
    state = json.loads(STATE_PATH.read_text())
    target = next((a for a in state["accounts"] if a["status"] in ("pending", "in_progress")), None)
    if target is None:
        # Auto-discover more accounts from /explore before declaring idle
        subprocess.run(
            [sys.executable, str(ROOT / "bin" / "discover-mage-accounts.py"), "--order-by", "featured", "--max-pages", "10"],
            cwd=ROOT,
            check=False,
            stdout=subprocess.DEVNULL,
        )
        state = json.loads(STATE_PATH.read_text())
        target = next((a for a in state["accounts"] if a["status"] in ("pending", "in_progress")), None)
    if target is None:
        print(json.dumps({"status": "idle", "message": "No new accounts left to discover or recover"}))
        return

    username = target["username"]
    uid = target["uid"]
    out_dir = ROOT / ".dreambees-local" / "crawl_shards" / safe_dir_name(username)

    target["status"] = "in_progress"
    state["last_updated"] = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    STATE_PATH.write_text(json.dumps(state, indent=2) + "\n")

    crawl_res = subprocess.run(
        [
            sys.executable,
            str(ROOT / "bin" / "crawl-mage-jsonb.py"),
            "--username",
            username,
            "--uid",
            uid,
            "--out-dir",
            str(out_dir),
            "--delay-ms",
            "80",
        ],
        cwd=ROOT,
        capture_output=True,
        text=True,
        check=True,
    )
    crawl_info = json.loads(crawl_res.stdout)

    subprocess.run(
        [
            "cargo",
            "run",
            "--quiet",
            "--",
            "lookup-ingest-shards",
            str(out_dir),
            "--data-dir",
            str(ROOT / ".dreambees-local"),
        ],
        cwd=ROOT,
        check=True,
        stdout=subprocess.DEVNULL,
    )

    # Auto-scale shard count (~100 records/shard, min 256, max 1024)
    total_assets_est = sum(a.get("media_recovered", 0) for a in state["accounts"] if a["status"] == "completed") + crawl_info["total_media"]
    target_shards = str(min(1024, max(256, (total_assets_est // 100) + 1)))

    backup_res = subprocess.run(
        [
            "cargo",
            "run",
            "--quiet",
            "--",
            "lookup-backup-shards",
            target_shards,
            "--data-dir",
            str(ROOT / ".dreambees-local"),
        ],
        cwd=ROOT,
        capture_output=True,
        text=True,
        check=True,
    )
    backup_info = json.loads(backup_res.stdout)

    now = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    target["status"] = "completed"
    target["posts_crawled"] = crawl_info["total_posts"]
    target["media_recovered"] = crawl_info["total_media"]
    target["shards_written"] = crawl_info["shards_written"]

    phase_num = state["active_phase"]
    state["active_phase"] = phase_num + 1
    state["last_updated"] = now
    STATE_PATH.write_text(json.dumps(state, indent=2) + "\n")

    with PHASES_PATH.open("a") as f:
        f.write(
            json.dumps(
                {
                    "phase": phase_num,
                    "account": username,
                    "uid": uid,
                    "status": "completed",
                    "posts_crawled": crawl_info["total_posts"],
                    "media_recovered": crawl_info["total_media"],
                    "shards_written": crawl_info["shards_written"],
                    "r2_total_records": backup_info["total_records"],
                    "r2_total_bytes": backup_info["total_bytes"],
                    "completed_at": now,
                }
            )
            + "\n"
        )

    regenerate_handoff(state)
    print(json.dumps({"phase_completed": phase_num, "account": username, "media_recovered": crawl_info["total_media"]}))


if __name__ == "__main__":
    main()
