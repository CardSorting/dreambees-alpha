#!/usr/bin/env python3
# [LAYER: UI]
"""High-throughput resumable PixAI GraphQL tag-wave recovery engine.

Recovers artworks, prompts, tags, and author metadata across the full tag catalog
(`all_tags.json`) using:
- Thread-local HTTP/1.1 Keep-Alive + `gzip` connection pooling (`api.pixai.art`, `pixai.art`)
- PixAI's public `listArtworks` persisted GraphQL query with concurrent workers
- Dynamic self-discovering `tackId` caching (`tag_ids.json`) re-prioritized each wave
- O(delta) `flock`-safe `append_seen` persistence + atomic `GLXB` v1 shards
- Optional `--autoroll-ingest` into Dreambees Omega's D1Ledger
"""

import argparse
import concurrent.futures
import gzip
import http.client
import json
import os
import random
import signal
import subprocess
import sys
import tempfile
import threading
import time
import urllib.parse
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from autoroll.wave.resources import (
    default_child_rss_limit_mb,
    evaluate_resource_guard,
    run_subprocess_guarded,
)
from autoroll.wave.storage import WaveLock
from pixai_crawler.crawler import build_tag_url
from pixai_crawler.extractor import extract_media_from_item, extract_tag_feed_payload
from pixai_crawler.storage import (
    atomic_write_bytes,
    atomic_write_text,
    append_seen,
    encode_jsonb_shard,
    load_checkpoint,
    load_seen,
    save_checkpoint,
)

DEFAULT_OUT_DIR = ".dreambees-local/pixai_shards/recovered"
PIXAI_API_HOST = "api.pixai.art"
PIXAI_WEB_HOST = "pixai.art"
LIST_ARTWORKS_HASH = "71698d0feae26f2bf71c6002322915dcf7a974b34df53cb73fb7cd17f274f22b"
TRANSIENT_HTTP_CODES = {408, 425, 429, 500, 502, 503, 504}

_STOP_REQUESTED = False


def _handle_signal(_signum, _frame):
    global _STOP_REQUESTED
    _STOP_REQUESTED = True


def decode_http_body(raw: bytes, content_encoding: str = "") -> str:
    """Decompress gzip/deflate HTTP response bodies into UTF-8 text."""
    enc = (content_encoding or "").strip().lower()
    if "gzip" in enc or raw[:2] == b"\x1f\x8b":
        raw = gzip.decompress(raw)
    elif "deflate" in enc:
        try:
            raw = zlib.decompress(raw)
        except zlib.error:
            raw = zlib.decompress(raw, -zlib.MAX_WBITS)
    return raw.decode("utf-8", errors="replace")


class _KeepAlivePool:
    """Thread-local HTTP/1.1 Keep-Alive + gzip connection pool."""

    def __init__(self, timeout: int = 25) -> None:
        self._local = threading.local()
        self._timeout = timeout

    def _get_conn(self, host: str) -> http.client.HTTPSConnection:
        conns: dict[str, http.client.HTTPSConnection] = getattr(self._local, "conns", None)
        if conns is None:
            conns = {}
            self._local.conns = conns
        conn = conns.get(host)
        if conn is None:
            conn = http.client.HTTPSConnection(host, timeout=self._timeout)
            conns[host] = conn
        return conn

    def _reset_conn(self, host: str) -> None:
        conns: dict[str, http.client.HTTPSConnection] | None = getattr(self._local, "conns", None)
        if conns and host in conns:
            try:
                conns[host].close()
            except Exception:
                pass
            del conns[host]

    def get_text(
        self,
        host: str,
        path_and_query: str,
        headers: dict[str, str],
        max_retries: int = 5,
        metrics: dict | None = None,
    ) -> tuple[int, str]:
        """Perform a Keep-Alive GET with gzip decompression and backoff on 429/5xx."""
        req_headers = {
            "Connection": "keep-alive",
            "Accept-Encoding": "gzip, deflate",
            **headers,
        }
        for attempt in range(max_retries + 1):
            conn = self._get_conn(host)
            try:
                if metrics is not None:
                    metrics["requests"] += 1
                conn.request("GET", path_and_query, headers=req_headers)
                resp = conn.getresponse()
                raw = resp.read()
                status = resp.status
                enc = resp.getheader("Content-Encoding") or ""
                retry_after = resp.getheader("Retry-After")
            except (http.client.HTTPException, OSError, TimeoutError):
                self._reset_conn(host)
                if attempt == max_retries:
                    raise
                time.sleep(min(20.0, (0.5 * (2**attempt)) * random.uniform(0.6, 1.3)))
                continue

            if status == 404:
                return 404, decode_http_body(raw, enc)
            if status in TRANSIENT_HTTP_CODES:
                if status == 429 and metrics is not None:
                    metrics["retries_429"] += 1
                if attempt == max_retries:
                    raise RuntimeError(f"PixAI HTTP {status} for https://{host}{path_and_query}")
                if status == 429 and retry_after:
                    try:
                        delay = min(60.0, max(0.5, float(retry_after))) + random.uniform(0.1, 0.5)
                    except ValueError:
                        delay = min(30.0, (1.0 * (2**attempt)) * random.uniform(0.6, 1.3))
                else:
                    delay = min(30.0, (1.0 * (2**attempt)) * random.uniform(0.6, 1.3))
                time.sleep(delay)
                continue
            if status >= 400:
                raise RuntimeError(f"PixAI HTTP {status} for https://{host}{path_and_query}")
            return status, decode_http_body(raw, enc)

        raise RuntimeError(f"PixAI GET failed after retries: https://{host}{path_and_query}")


_HTTP_POOL = _KeepAlivePool()


def harvest_tack_ids_from_tacks(
    tacks: list,
    tag_ids: dict[str, str],
    lock: threading.Lock | None = None,
) -> list[str]:
    """Extract tag slugs from GraphQL `tacks` and harvest `{codeName: id}` into `tag_ids`."""
    slugs: list[str] = []
    discovered: dict[str, str] = {}
    for tack in tacks or []:
        if not isinstance(tack, dict):
            continue
        code = tack.get("codeName") or tack.get("displayName") or tack.get("defaultName")
        if isinstance(code, str) and code.strip():
            clean_code = code.strip()
            if clean_code not in slugs:
                slugs.append(clean_code)
            tid = tack.get("id")
            if isinstance(tid, (str, int)) and str(tid).strip():
                discovered[clean_code] = str(tid).strip()

    if discovered:
        if lock is not None:
            with lock:
                for k, v in discovered.items():
                    tag_ids.setdefault(k, v)
        else:
            for k, v in discovered.items():
                tag_ids.setdefault(k, v)
    return slugs


def normalize_graphql_artwork(
    node: dict,
    tag_ids: dict[str, str] | None = None,
    lock: threading.Lock | None = None,
) -> dict | None:
    """Normalize a GraphQL `listArtworks` node into `extract_media_from_item` input shape."""
    if not isinstance(node, dict) or not node.get("id"):
        return None
    tacks = node.get("tacks") if isinstance(node.get("tacks"), list) else []
    if tag_ids is not None:
        tags = harvest_tack_ids_from_tacks(tacks, tag_ids, lock=lock)
    else:
        tags = []
        for tack in tacks:
            if isinstance(tack, dict):
                code = tack.get("codeName") or tack.get("displayName") or tack.get("defaultName")
                if isinstance(code, str) and code.strip() and code.strip() not in tags:
                    tags.append(code.strip())

    out = dict(node)
    if tags:
        out["tags"] = tags
    return out


def fetch_graphql_tag_page(
    tack_id: str,
    after: str | None = None,
    first: int = 50,
    max_retries: int = 5,
    cookie: str = "",
    api_token: str = "",
    metrics: dict | None = None,
) -> tuple[list[dict], str | None, bool]:
    """Fetch one page of `listArtworks` for a `tackId` over Keep-Alive + gzip."""
    variables: dict = {"tackId": str(tack_id), "first": first, "tackLanguage": "en"}
    if after:
        variables["after"] = after
    params = {
        "operationName": "listArtworks",
        "variables": json.dumps(variables, separators=(",", ":")),
        "extensions": json.dumps(
            {"persistedQuery": {"version": 1, "sha256Hash": LIST_ARTWORKS_HASH}},
            separators=(",", ":"),
        ),
    }
    path_and_query = f"/graphql?{urllib.parse.urlencode(params)}"
    headers = {
        "Content-Type": "application/json",
        "Accept": "application/json",
        "User-Agent": "Mozilla/5.0 (compatible; DreambeesPixAICrawler/1.0)",
    }
    if cookie:
        headers["Cookie"] = cookie
    if api_token:
        headers["Authorization"] = f"Bearer {api_token}"

    status, body = _HTTP_POOL.get_text(
        PIXAI_API_HOST,
        path_and_query,
        headers=headers,
        max_retries=max_retries,
        metrics=metrics,
    )
    if status == 404 or not body.strip():
        return [], None, False

    payload = json.loads(body)
    artworks = (payload.get("data") or {}).get("artworks") or {}
    edges = artworks.get("edges") or []
    nodes = [e["node"] for e in edges if isinstance(e, dict) and isinstance(e.get("node"), dict)]
    page_info = artworks.get("pageInfo") or {}
    end_cursor = page_info.get("endCursor")
    has_next = bool(page_info.get("hasNextPage", False))
    return nodes, (str(end_cursor) if end_cursor else None), has_next


def _fetch_tag_page_fast(
    slug: str,
    cookie: str = "",
    api_token: str = "",
    max_retries: int = 5,
    metrics: dict | None = None,
) -> dict:
    """Resolve an unknown tag's `tackId` and page-1 items over Keep-Alive + gzip `.data`."""
    full_url = build_tag_url(tag=slug, page=1, use_data_endpoint=True)
    parsed_url = urllib.parse.urlparse(full_url)
    path_and_query = f"{parsed_url.path}?{parsed_url.query}"
    headers = {
        "Accept": "*/*",
        "User-Agent": "Mozilla/5.0 (compatible; DreambeesPixAICrawler/1.0)",
    }
    if cookie:
        headers["Cookie"] = cookie
    if api_token:
        headers["Authorization"] = f"Bearer {api_token}"

    status, text = _HTTP_POOL.get_text(
        PIXAI_WEB_HOST,
        path_and_query,
        headers=headers,
        max_retries=max_retries,
        metrics=metrics,
    )
    if status == 404:
        return {"status": 404, "tag_missing": True, "items": []}
    parsed = extract_tag_feed_payload(text)
    parsed["status"] = status
    return parsed


def process_single_tag(
    slug: str,
    tag_ids: dict[str, str],
    tag_lock: threading.Lock,
    pages_per_tag: int,
    max_retries: int,
    cookie: str = "",
    api_token: str = "",
    metrics: dict | None = None,
) -> dict:
    """Fetch up to `pages_per_tag` pages for `slug` via GraphQL (resolving `tackId` if needed)."""
    with tag_lock:
        tack_id = tag_ids.get(slug)

    collected_items: list[dict] = []
    if not tack_id:
        res = _fetch_tag_page_fast(
            slug=slug,
            cookie=cookie,
            api_token=api_token,
            max_retries=max_retries,
            metrics=metrics,
        )
        if res.get("tag_missing") or res.get("status") == 404:
            reason = "http_404_or_region_filtered" if res.get("status") == 404 else "tag_missing"
            return {"slug": slug, "status": "skipped", "reason": reason, "items": []}

        for it in res.get("items") or []:
            if isinstance(it, dict):
                collected_items.append(it)
                if isinstance(it.get("tacks"), list):
                    harvest_tack_ids_from_tacks(it["tacks"], tag_ids, lock=tag_lock)

        detail = res.get("tack_detail") or {}
        if isinstance(detail, dict) and detail.get("id"):
            tack_id = str(detail["id"]).strip()
            with tag_lock:
                tag_ids[slug] = tack_id

    if tack_id and not _STOP_REQUESTED:
        after: str | None = None
        gql_pages = max(0, pages_per_tag - (1 if collected_items else 0))
        for _ in range(gql_pages):
            if _STOP_REQUESTED:
                break
            nodes, end_cursor, has_next = fetch_graphql_tag_page(
                tack_id=tack_id,
                after=after,
                first=50,
                max_retries=max_retries,
                cookie=cookie,
                api_token=api_token,
                metrics=metrics,
            )
            for node in nodes:
                norm = normalize_graphql_artwork(node, tag_ids=tag_ids, lock=tag_lock)
                if norm is not None:
                    collected_items.append(norm)
            if not has_next or not end_cursor or not nodes:
                break
            after = end_cursor

    return {"slug": slug, "status": "ok", "items": collected_items}


def _load_json_dict(path: Path) -> dict:
    if not path.exists():
        return {}
    data = json.loads(path.read_text(encoding="utf-8"))
    return data if isinstance(data, dict) else {}


def _autoroll_ingest_shards(
    bin_path: Path,
    data_dir: Path,
    shard_paths: list[Path],
    batch_shards: int = 16,
    timeout_secs: int = 300,
) -> dict | None:
    if not shard_paths or not bin_path.exists():
        return None
    guard = evaluate_resource_guard(data_dir)
    if not guard.ok:
        raise RuntimeError(f"autoroll ingest paused by resource guard: {'; '.join(guard.reasons)}")
    rss_cap = default_child_rss_limit_mb(guard.snapshot)
    totals = {
        "total_submitted": 0,
        "ingested_count": 0,
        "deduplicated_count": 0,
        "failed_count": 0,
        "peak_rss_mb": 0.0,
    }
    with WaveLock(ROOT / "autoroll" / ".wave.lock", label="pixai_autoroll_ingest"):
        for idx in range(0, len(shard_paths), max(1, batch_shards)):
            chunk = shard_paths[idx : idx + max(1, batch_shards)]
            with tempfile.TemporaryDirectory(prefix="pixai_wave_ingest_") as tmpdir:
                tmp = Path(tmpdir)
                for p in chunk:
                    (tmp / p.name).symlink_to(p.resolve())
                res = run_subprocess_guarded(
                    [str(bin_path), "lookup-ingest-shards", str(tmp), "--data-dir", str(data_dir)],
                    cwd=ROOT,
                    timeout_secs=timeout_secs,
                    max_rss_mb=rss_cap,
                    stop_check=lambda: _STOP_REQUESTED,
                )
                if res.returncode != 0:
                    raise RuntimeError(
                        f"lookup-ingest-shards failed: {(res.stderr or res.stdout).strip()}"
                    )
                part = json.loads(res.stdout.strip().splitlines()[-1])
                totals["total_submitted"] += int(part.get("total_submitted", 0))
                totals["ingested_count"] += int(part.get("ingested_count", 0))
                totals["deduplicated_count"] += int(part.get("deduplicated_count", 0))
                totals["failed_count"] += int(part.get("failed_count", 0))
                totals["peak_rss_mb"] = max(totals["peak_rss_mb"], res.peak_rss_mb)
    return totals


def main() -> int:
    signal.signal(signal.SIGINT, _handle_signal)
    signal.signal(signal.SIGTERM, _handle_signal)

    parser = argparse.ArgumentParser(description="High-throughput PixAI GraphQL tag-wave recovery engine")
    parser.add_argument("--out-dir", default=DEFAULT_OUT_DIR)
    parser.add_argument("--data-dir", default=".dreambees-local")
    parser.add_argument("--bin-path", default="target/release/dreambees-omega")
    parser.add_argument("--wave-tags", type=int, default=250, help="Tags per wave (default: 250)")
    parser.add_argument("--max-waves", type=int, default=1, help="Max waves to run (0 = all)")
    parser.add_argument("--pages-per-tag", type=int, default=4, help="Max pages per tag (default: 4)")
    parser.add_argument("--workers", type=int, default=32, help="Concurrent Keep-Alive workers (default: 32)")
    parser.add_argument("--shard-size", type=int, default=500)
    parser.add_argument("--max-retries", type=int, default=5)
    parser.add_argument("--autoroll-ingest", action="store_true", help="Ingest new shards into D1Ledger after each wave")
    args = parser.parse_args()

    out_dir = Path(args.out_dir)
    out_dir.mkdir(parents=True, exist_ok=True)
    all_tags_path = out_dir / "all_tags.json"
    if not all_tags_path.exists():
        print(f"Error: {all_tags_path} not found.", file=sys.stderr)
        return 2

    all_tags = json.loads(all_tags_path.read_text(encoding="utf-8")).get("tags") or []
    tag_ids_path = out_dir / "tag_ids.json"
    tag_ids: dict[str, str] = _load_json_dict(tag_ids_path)
    tag_lock = threading.Lock()

    wave_state_path = out_dir / "tag_wave_state.json"
    wave_state = _load_json_dict(wave_state_path)
    completed_tags: list[str] = list(wave_state.get("completed_tags", []))
    skipped_tags: dict[str, str] = dict(wave_state.get("skipped_tags", {}))
    waves_completed = int(wave_state.get("waves_completed", 0))

    ckpt_path = out_dir / "checkpoint.json"
    ckpt = load_checkpoint(ckpt_path)
    total_pages = int(ckpt.get("total_pages", 0))
    total_media = int(ckpt.get("total_media", 0))
    shards_written = int(ckpt.get("shards_written", 0))

    seen_path = out_dir / "seen_ids.txt"
    seen = load_seen(seen_path)
    pending_seen_append: list[str] = []
    buffer: list[dict] = []
    wave_shards: list[Path] = []

    cookie = os.environ.get("PIXAI_COOKIE", "").strip()
    api_token = os.environ.get("PIXAI_API_TOKEN", "").strip()

    def flush_shards(flush_partial: bool = False) -> None:
        nonlocal shards_written, buffer
        while len(buffer) >= args.shard_size or (flush_partial and buffer):
            take = args.shard_size if len(buffer) >= args.shard_size else len(buffer)
            chunk = buffer[:take]
            buffer = buffer[take:]
            dest = out_dir / f"shard_{shards_written:04d}.jsonb"
            atomic_write_bytes(dest, encode_jsonb_shard(chunk))
            wave_shards.append(dest)
            shards_written += 1

    def persist(done: bool) -> None:
        nonlocal pending_seen_append
        if pending_seen_append:
            append_seen(seen_path, pending_seen_append)
            pending_seen_append = []
        save_checkpoint(
            ckpt_path,
            {
                "mode": "graphql_wave",
                "total_pages": total_pages,
                "total_media": total_media,
                "shards_written": shards_written,
                "completed": done,
            },
        )
        with tag_lock:
            atomic_write_text(tag_ids_path, json.dumps(tag_ids, ensure_ascii=False))
            resolved_count = len(tag_ids)
        atomic_write_text(
            wave_state_path,
            json.dumps(
                {
                    "waves_completed": waves_completed,
                    "total_tags_catalog": len(all_tags),
                    "completed_tags_count": len(completed_tags),
                    "skipped_tags_count": len(skipped_tags),
                    "resolved_tack_ids_count": resolved_count,
                    "total_media": total_media,
                    "shards_written": shards_written,
                    "completed_tags": completed_tags,
                    "skipped_tags": skipped_tags,
                },
                ensure_ascii=False,
            ),
        )

    done_set = set(completed_tags)
    # Any tag with a known tackId is eligible even if `.data` previously 404'd;
    # tags without a tackId that were already skipped remain skipped.
    known_tags_universe = list(dict.fromkeys(list(all_tags) + list(tag_ids.keys())))
    pending_set = [
        t for t in known_tags_universe if t not in done_set and (t in tag_ids or t not in skipped_tags)
    ]
    enqueued_or_done = set(done_set) | set(skipped_tags.keys()) | set(pending_set)
    waves_this_run = 0
    new_media_this_run = 0
    bin_path = ROOT / args.bin_path
    data_dir = ROOT / args.data_dir
    run_start = time.monotonic()

    while pending_set and not _STOP_REQUESTED:
        if args.max_waves > 0 and waves_this_run >= args.max_waves:
            break

        # Dynamic re-prioritization: pick tags with known tackIds first each wave.
        with tag_lock:
            with_id = [t for t in pending_set if t in tag_ids]
            without_id = [t for t in pending_set if t not in tag_ids]
        ordered = with_id + without_id
        batch = ordered[: args.wave_tags]
        pending_set = ordered[args.wave_tags :]

        wave_shards.clear()
        wave_new_media = 0
        wave_start = time.monotonic()
        worker_metrics = [{"requests": 0, "retries_429": 0} for _ in range(len(batch))]

        with concurrent.futures.ThreadPoolExecutor(max_workers=args.workers) as pool:
            futs = {
                pool.submit(
                    process_single_tag,
                    slug,
                    tag_ids,
                    tag_lock,
                    args.pages_per_tag,
                    args.max_retries,
                    cookie,
                    api_token,
                    worker_metrics[idx],
                ): slug
                for idx, slug in enumerate(batch)
            }
            for fut in concurrent.futures.as_completed(futs):
                slug = futs[fut]
                try:
                    res = fut.result()
                except Exception as exc:
                    msg = str(exc)
                    if "HTTP 403" in msg or "HTTP 401" in msg:
                        _STOP_REQUESTED = True
                        print(f"Warning: pausing run due to auth/rate-limit block on '{slug}': {msg}", file=sys.stderr)
                        continue
                    skipped_tags[slug] = f"error:{msg}"
                    continue
                if res["status"] == "skipped":
                    skipped_tags[slug] = res["reason"]
                    continue
                skipped_tags.pop(slug, None)
                completed_tags.append(slug)
                for item in res["items"]:
                    before_len = len(seen)
                    rec = extract_media_from_item(item, seen, source_tag=slug)
                    if rec is not None:
                        if len(seen) > before_len:
                            if rec.get("id"):
                                pending_seen_append.append(str(rec["id"]))
                            if rec.get("original_url"):
                                pending_seen_append.append(str(rec["original_url"]))
                        buffer.append(rec)
                        total_media += 1
                        wave_new_media += 1
                        new_media_this_run += 1
                        flush_shards(False)
                total_pages += 1

        if _STOP_REQUESTED or not pending_set or (args.max_waves > 0 and waves_this_run + 1 >= args.max_waves):
            flush_shards(True)

        # Dynamically enqueue any newly discovered tackIds from this wave.
        with tag_lock:
            for new_slug in tag_ids:
                if new_slug not in enqueued_or_done:
                    enqueued_or_done.add(new_slug)
                    pending_set.append(new_slug)

        waves_completed += 1
        waves_this_run += 1
        persist(not pending_set and not _STOP_REQUESTED)

        ingest_report = None
        if args.autoroll_ingest and wave_shards:
            ingest_report = _autoroll_ingest_shards(bin_path, data_dir, wave_shards)

        wave_secs = max(0.01, time.monotonic() - wave_start)
        total_reqs = sum(m["requests"] for m in worker_metrics)
        total_429 = sum(m["retries_429"] for m in worker_metrics)
        elapsed_total = max(0.01, time.monotonic() - run_start)
        tags_done_run = waves_this_run * args.wave_tags
        tags_per_sec = tags_done_run / elapsed_total
        eta_mins = round((len(pending_set) / tags_per_sec) / 60.0, 1) if tags_per_sec > 0 else None

        print(
            json.dumps(
                {
                    "wave": waves_completed,
                    "batch_tags": len(batch),
                    "remaining_tags": len(pending_set),
                    "wave_new_media": wave_new_media,
                    "total_media": total_media,
                    "shards_written": shards_written,
                    "resolved_tack_ids": len(tag_ids),
                    "skipped_tags": len(skipped_tags),
                    "wave_secs": round(wave_secs, 2),
                    "requests": total_reqs,
                    "retries_429": total_429,
                    "req_per_sec": round(total_reqs / wave_secs, 1),
                    "media_per_sec": round(wave_new_media / wave_secs, 1),
                    "eta_mins": eta_mins,
                    "autoroll_ingest": ingest_report,
                }
            ),
            flush=True,
        )

    flush_shards(True)
    persist(not pending_set and not _STOP_REQUESTED)
    print(
        json.dumps(
            {
                "status": "completed" if not pending_set else "paused",
                "waves_this_run": waves_this_run,
                "new_media_this_run": new_media_this_run,
                "total_media": total_media,
                "shards_written": shards_written,
                "completed_tags_count": len(completed_tags),
                "skipped_tags_count": len(skipped_tags),
                "remaining_tags": len(pending_set),
                "resolved_tack_ids": len(tag_ids),
                "elapsed_secs": round(time.monotonic() - run_start, 2),
            },
            indent=2,
        )
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
