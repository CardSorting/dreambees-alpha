#!/usr/bin/env python3
# [LAYER: UI]
"""Hardened Mage.space /explore and /social account discoverer with HTTP retries and atomic state persistence."""

import argparse
import http.client
import json
import random
import sys
import time
import urllib.error
import urllib.request
from datetime import datetime, timezone
from importlib.machinery import SourceFileLoader
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
STATE_PATH = ROOT / "autoroll" / "state.json"
EXPLORE_ACTION = "7f57ceb7ce7eff73b799932e8740190dc108188136"
SOCIAL_ACTION = "7f8e4bcfc5cacfc7761ca25ad3c797a7a96959e098"
LEADERBOARD_ACTIONS = {
    "posts": "7f1021de251ee384070993d1c721bf13600f8482d5",
    "characters": "7f8c4743a63a436d9ef472af8f545d5754aaa14e5d",
    "concepts": "7febe8c8de195c15647661e077c6d3d7e790469cdf",
    "models": "7f9485c75e4023728adf746a8b523b52da8ee5c3bb",
}
LEADERBOARD_DURATIONS = ("Daily", "Weekly", "Monthly")
TRANSIENT_HTTP_CODES = {408, 425, 429, 500, 502, 503, 504}
PAGE_LIMIT = 40

crawl_mod = SourceFileLoader("crawl_mage", str(ROOT / "bin" / "crawl-mage-jsonb.py")).load_module()
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))
from autoroll.wave.storage import WaveLock, WaveLockError, load_state, save_state


def _post_rsc_action(url: str, action_id: str, payload: list, max_retries: int = 4) -> list:
    """Invoke a Next.js Server Action and return resolved post dicts."""
    body = json.dumps(payload).encode("utf-8")
    last_err = None
    for attempt in range(max_retries + 1):
        req = urllib.request.Request(
            url,
            data=body,
            headers={
                "next-action": action_id,
                "content-type": "text/plain;charset=UTF-8",
                "accept": "text/x-component",
                "user-agent": "Mozilla/5.0",
            },
            method="POST",
        )
        try:
            with urllib.request.urlopen(req, timeout=25) as resp:
                raw = resp.read()
            chunks = crawl_mod.parse_rsc_stream(raw)
            posts = chunks.get("2")
            if not isinstance(posts, list):
                for v in chunks.values():
                    if isinstance(v, list) and v and isinstance(v[0], dict) and ("creator" in v[0] or "uid" in v[0]):
                        posts = v
                        break
            if not isinstance(posts, list):
                return []
            return crawl_mod.resolve_refs(posts, chunks)
        except urllib.error.HTTPError as e:
            last_err = e
            if e.code not in TRANSIENT_HTTP_CODES or attempt == max_retries:
                raise
            time.sleep(min(20.0, (1.0 * (2**attempt)) * random.uniform(0.6, 1.3)))
        except (urllib.error.URLError, TimeoutError, http.client.HTTPException, OSError) as e:
            last_err = e
            if attempt == max_retries:
                raise
            time.sleep(min(20.0, (1.0 * (2**attempt)) * random.uniform(0.6, 1.3)))

    raise RuntimeError(f"_post_rsc_action({url}) failed: {last_err}")


def fetch_explore_page(order_by: str, offset: int, limit: int = PAGE_LIMIT, max_retries: int = 4) -> list:
    now_iso = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%S.000Z")
    payload = [
        {
            "orderBy": order_by,
            "postedBeforeDate": f"$D{now_iso}",
            "explore": True,
        },
        limit,
        offset,
        "9fnutpjpau7",
    ]
    return _post_rsc_action("https://www.mage.space/explore", EXPLORE_ACTION, payload, max_retries=max_retries)


def fetch_social_page(order_by: str, offset: int, limit: int = PAGE_LIMIT, max_retries: int = 4) -> list:
    """Fetch a page of posts from /social via getPostsFeedParallel."""
    num_days = 30 if order_by in ("recommended", "liked") else 3
    payload = [
        limit,
        offset,
        {
            "orderBy": order_by,
            "numDays": num_days,
        },
    ]
    return _post_rsc_action("https://www.mage.space/social", SOCIAL_ACTION, payload, max_retries=max_retries)


def fetch_leaderboard_page(tab: str, duration: str, max_retries: int = 4) -> list:
    """Fetch top creators from /leaderboard/<tab> for a given duration."""
    action_id = LEADERBOARD_ACTIONS[tab]
    return _post_rsc_action(
        f"https://www.mage.space/leaderboard/{tab}",
        action_id,
        [duration],
        max_retries=max_retries,
    )


def _normalize_key(value: str) -> str:
    return value.strip().lower()


def _normalize_url(value: str) -> str:
    return value.strip().lower().rstrip("/")


def _resolve_order_by(source: str, order_by: str) -> str:
    if source == "explore":
        return "featured" if order_by in ("featured", "recommended", "liked") else "recent"
    return "recommended" if order_by == "featured" else order_by


def _register_creator(
    creator: dict,
    discovered_from: str,
    state: dict,
    known_uids: set[str],
    known_usernames: set[str],
    known_profile_urls: set[str],
    added: list,
) -> None:
    uid = str(creator.get("uid") or "").strip()
    username = str(creator.get("username") or "").strip()
    if not uid or not username:
        return
    profile_url = f"https://www.mage.space/u/{username}"
    uid_key = _normalize_key(uid)
    username_key = _normalize_key(username)
    profile_key = _normalize_url(profile_url)
    if uid_key in known_uids or username_key in known_usernames or profile_key in known_profile_urls:
        return
    known_uids.add(uid_key)
    known_usernames.add(username_key)
    known_profile_urls.add(profile_key)
    entry = {
        "username": username,
        "uid": uid,
        "profile_url": profile_url,
        "status": "pending",
        "posts_crawled": 0,
        "media_recovered": 0,
        "shards_written": 0,
        "discovered_from": discovered_from,
    }
    state["accounts"].append(entry)
    added.append(entry)


def _discover_leaderboard(
    delay_ms: int,
    state: dict,
    known_uids: set[str],
    known_usernames: set[str],
    known_profile_urls: set[str],
) -> dict:
    added = []
    pages_fetched = 0
    for tab in LEADERBOARD_ACTIONS:
        for dur in LEADERBOARD_DURATIONS:
            users = fetch_leaderboard_page(tab, dur)
            pages_fetched += 1
            for u in users:
                if not isinstance(u, dict):
                    continue
                _register_creator(
                    u,
                    f"https://www.mage.space/leaderboard/{tab} ({dur})",
                    state,
                    known_uids,
                    known_usernames,
                    known_profile_urls,
                    added,
                )
            if delay_ms > 0:
                time.sleep(delay_ms / 1000.0)
    return {
        "source": "leaderboard",
        "order_by": "all",
        "pages_fetched": pages_fetched,
        "next_cursor": 0,
        "exhausted": True,
        "newly_discovered": len(added),
        "sample": [a["username"] for a in added[:10]],
    }


def _discover_source(
    source: str,
    order_by: str,
    max_pages: int,
    delay_ms: int,
    reset_cursor: bool,
    state: dict,
    known_uids: set[str],
    known_usernames: set[str],
    known_profile_urls: set[str],
) -> dict:
    cursor_key = "explore_cursors" if source == "explore" else "social_cursors"
    default_cursors = {"recent": 0, "featured": 0} if source == "explore" else {"recent": 0, "recommended": 0}
    cursors = state.setdefault(cursor_key, default_cursors)
    resolved_order = _resolve_order_by(source, order_by)
    if reset_cursor:
        cursors[resolved_order] = 0

    fetcher = fetch_explore_page if source == "explore" else fetch_social_page
    source_url = "https://www.mage.space/explore" if source == "explore" else "https://www.mage.space/social"

    added = []
    offset = int(cursors.get(resolved_order, 0))
    pages_fetched = 0
    exhausted = False
    for _ in range(max_pages):
        posts = fetcher(resolved_order, offset, PAGE_LIMIT)
        if not posts:
            exhausted = True
            break
        pages_fetched += 1
        for p in posts:
            if not isinstance(p, dict):
                continue
            creator = p.get("creator")
            if not isinstance(creator, dict):
                continue
            _register_creator(
                creator,
                f"{source_url} ({resolved_order})",
                state,
                known_uids,
                known_usernames,
                known_profile_urls,
                added,
            )
        offset += len(posts)
        if len(posts) < PAGE_LIMIT:
            exhausted = True
            break
        if delay_ms > 0:
            time.sleep(delay_ms / 1000.0)

    cursors[resolved_order] = 0 if exhausted else offset
    return {
        "source": source,
        "order_by": resolved_order,
        "pages_fetched": pages_fetched,
        "next_cursor": cursors[resolved_order],
        "exhausted": exhausted,
        "newly_discovered": len(added),
        "sample": [a["username"] for a in added[:10]],
    }


def main():
    parser = argparse.ArgumentParser(description="Discover Mage.space accounts from /explore, /social, and /leaderboard")
    parser.add_argument("--source", default="explore", choices=["explore", "social", "both", "leaderboard", "all"])
    parser.add_argument("--order-by", default="featured", choices=["featured", "recent", "recommended", "liked"])
    parser.add_argument("--max-pages", type=int, default=15)
    parser.add_argument("--delay-ms", type=int, default=100)
    parser.add_argument("--reset-cursor", action="store_true")
    parser.add_argument(
        "--skip-lock",
        action="store_true",
        help="Skip acquiring .wave.lock (only when caller already holds it)",
    )
    args = parser.parse_args()

    def _run_discovery() -> dict:
        state = load_state(STATE_PATH)
        state.setdefault("explore_cursors", {"recent": 0, "featured": 0})
        state.setdefault("social_cursors", {"recent": 0, "recommended": 0})

        known_uids = {_normalize_key(str(a["uid"])) for a in state["accounts"] if a.get("uid")}
        known_usernames = {_normalize_key(str(a["username"])) for a in state["accounts"] if a.get("username")}
        known_profile_urls = {
            _normalize_url(str(a["profile_url"])) for a in state["accounts"] if a.get("profile_url")
        }

        if args.source == "both":
            sources = ["explore", "social"]
        elif args.source == "all":
            sources = ["explore", "social", "leaderboard"]
        else:
            sources = [args.source]

        results = []
        for src in sources:
            if src == "leaderboard":
                results.append(
                    _discover_leaderboard(
                        delay_ms=args.delay_ms,
                        state=state,
                        known_uids=known_uids,
                        known_usernames=known_usernames,
                        known_profile_urls=known_profile_urls,
                    )
                )
            else:
                results.append(
                    _discover_source(
                        source=src,
                        order_by=args.order_by,
                        max_pages=args.max_pages,
                        delay_ms=args.delay_ms,
                        reset_cursor=args.reset_cursor,
                        state=state,
                        known_uids=known_uids,
                        known_usernames=known_usernames,
                        known_profile_urls=known_profile_urls,
                    )
                )

        save_state(STATE_PATH, state)
        if len(results) == 1:
            return {**results[0], "total_known_accounts": len(state["accounts"])}
        return {
            "source": args.source,
            "newly_discovered": sum(r["newly_discovered"] for r in results),
            "total_known_accounts": len(state["accounts"]),
            "results": results,
        }

    if args.skip_lock:
        output = _run_discovery()
    else:
        try:
            with WaveLock(ROOT / "autoroll" / ".wave.lock", label="discover"):
                output = _run_discovery()
        except (WaveLockError, BlockingIOError) as exc:
            print(json.dumps({"status": "locked", "error": str(exc)}))
            sys.exit(2)
    print(json.dumps(output, indent=2))


if __name__ == "__main__":
    main()
