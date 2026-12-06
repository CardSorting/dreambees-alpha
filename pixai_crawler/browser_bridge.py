#!/usr/bin/env python3
# [LAYER: UI]
"""Localhost collector bridge for VPN-authenticated browser-session PixAI recovery.

Runs a loop-back HTTP server (`127.0.0.1`) that feeds pending/region-filtered tags to
the active Chrome browser session on `https://pixai.art/tags` (which carries the JP VPN
route and authenticated cookies) and persists returned artworks/tags into crash-safe
`GLXB` v1 `.jsonb` shards, `seen_ids.txt`, `tag_ids.json`, and `tag_wave_state.json`.
Includes a `postMessage` `/receiver` relay page in case `connect-src` CSP restricts
direct cross-origin `fetch` to localhost.
"""

from __future__ import annotations

import argparse
import json
import signal
import sys
import threading
import time
from http import HTTPStatus
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import parse_qs, urlparse

ROOT = Path(__file__).resolve().parent.parent
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from autoroll.wave.resources import ResourceBudget, evaluate_resource_guard
from pixai_crawler.extractor import extract_media_from_item, extract_tag_feed_payload
from pixai_crawler.graphql_wave import harvest_tack_ids_from_tacks, normalize_graphql_artwork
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

RECEIVER_HTML = """<!doctype html>
<html>
<head><meta charset="utf-8"><title>PixAI Browser Recovery Bridge</title></head>
<body>
<pre id="status">PixAI Browser Recovery Bridge ready.</pre>
<script>
const ALLOWED_ORIGINS = new Set(["https://pixai.art", "https://www.pixai.art"]);
window.addEventListener("message", async (event) => {
  if (!ALLOWED_ORIGINS.has(event.origin)) return;
  const msg = event.data;
  if (!msg || typeof msg !== "object" || msg.type !== "PIXAI_BRIDGE_REQ") return;
  const { id, method, path, body } = msg;
  try {
    const opts = { method: method || "GET", headers: {} };
    if (body !== undefined && body !== null) {
      opts.headers["Content-Type"] = "application/json";
      opts.body = typeof body === "string" ? body : JSON.stringify(body);
    }
    const resp = await fetch(path, opts);
    const text = await resp.text();
    let parsed = text;
    try { parsed = JSON.parse(text); } catch {}
    event.source.postMessage(
      { type: "PIXAI_BRIDGE_RESP", id, ok: resp.ok, status: resp.status, data: parsed },
      event.origin
    );
  } catch (err) {
    event.source.postMessage(
      { type: "PIXAI_BRIDGE_RESP", id, ok: false, status: 0, error: String(err) },
      event.origin
    );
  }
});
if (window.opener) {
  try { window.opener.postMessage({ type: "PIXAI_BRIDGE_READY" }, "https://pixai.art"); } catch {}
}
</script>
</body>
</html>
"""


class PixaiRecoveryState:
    """Thread-safe shard writer and tag queue manager backed by `out_dir`."""

    def __init__(self, out_dir: Path, shard_size: int = 500, lease_ttl_secs: float = 180.0) -> None:
        self.out_dir = out_dir
        self.out_dir.mkdir(parents=True, exist_ok=True)
        self.shard_size = max(1, shard_size)
        self.lease_ttl_secs = max(10.0, lease_ttl_secs)
        self.lock = threading.Lock()

        self.all_tags_path = self.out_dir / "all_tags.json"
        self.tag_ids_path = self.out_dir / "tag_ids.json"
        self.wave_state_path = self.out_dir / "tag_wave_state.json"
        self.ckpt_path = self.out_dir / "checkpoint.json"
        self.seen_path = self.out_dir / "seen_ids.txt"
        self.priority_path = self.out_dir / "priority_tags.json"

        self.all_tags: list[str] = []
        if self.all_tags_path.exists():
            raw = json.loads(self.all_tags_path.read_text(encoding="utf-8"))
            if isinstance(raw, dict) and isinstance(raw.get("tags"), list):
                self.all_tags = [str(t).strip() for t in raw["tags"] if str(t).strip()]

        self.tag_ids: dict[str, str] = {}
        if self.tag_ids_path.exists():
            raw = json.loads(self.tag_ids_path.read_text(encoding="utf-8"))
            if isinstance(raw, dict):
                self.tag_ids = {str(k): str(v) for k, v in raw.items() if k and v}

        self.priority_tags: list[str] = []
        if self.priority_path.exists():
            raw = json.loads(self.priority_path.read_text(encoding="utf-8"))
            if isinstance(raw, list):
                self.priority_tags = [str(t).strip() for t in raw if str(t).strip()]

        wave_state = {}
        if self.wave_state_path.exists():
            raw = json.loads(self.wave_state_path.read_text(encoding="utf-8"))
            if isinstance(raw, dict):
                wave_state = raw

        self.completed_tags: list[str] = list(wave_state.get("completed_tags", []))
        self.completed_set: set[str] = set(self.completed_tags)
        self.skipped_tags: dict[str, str] = dict(wave_state.get("skipped_tags", {}))
        self.waves_completed: int = int(wave_state.get("waves_completed", 0))

        ckpt = load_checkpoint(self.ckpt_path)
        self.total_pages: int = int(ckpt.get("total_pages", 0))
        self.total_media: int = int(ckpt.get("total_media", 0))
        self.shards_written: int = int(ckpt.get("shards_written", 0))

        self.seen: set[str] = load_seen(self.seen_path)
        self.pending_seen: list[str] = []
        self.buffer: list[dict] = []
        self.leased_tags: dict[str, float] = {}
        self.session_shards: list[str] = []
        self.session_new_media: int = 0
        self.session_completed_tags: int = 0
        self.session_recovered_from_skipped: int = 0
        self.session_newly_skipped: int = 0
        self.budget = ResourceBudget()

    def _flush_shards_locked(self, flush_partial: bool = False) -> list[str]:
        written: list[str] = []
        while len(self.buffer) >= self.shard_size or (flush_partial and self.buffer):
            take = self.shard_size if len(self.buffer) >= self.shard_size else len(self.buffer)
            chunk = self.buffer[:take]
            self.buffer = self.buffer[take:]
            dest = self.out_dir / f"shard_{self.shards_written:04d}.jsonb"
            atomic_write_bytes(dest, encode_jsonb_shard(chunk))
            self.shards_written += 1
            self.session_shards.append(str(dest))
            written.append(str(dest))
        return written

    def _persist_locked(self, done: bool = False) -> None:
        if self.pending_seen:
            append_seen(self.seen_path, self.pending_seen)
            self.pending_seen.clear()
        save_checkpoint(
            self.ckpt_path,
            {
                "mode": "browser_vpn_graphql_wave",
                "total_pages": self.total_pages,
                "total_media": self.total_media,
                "shards_written": self.shards_written,
                "completed": done,
            },
        )
        atomic_write_text(self.tag_ids_path, json.dumps(self.tag_ids, ensure_ascii=False))
        atomic_write_text(
            self.wave_state_path,
            json.dumps(
                {
                    "waves_completed": self.waves_completed,
                    "total_tags_catalog": len(self.all_tags),
                    "completed_tags_count": len(self.completed_tags),
                    "skipped_tags_count": len(self.skipped_tags),
                    "resolved_tack_ids_count": len(self.tag_ids),
                    "total_media": self.total_media,
                    "shards_written": self.shards_written,
                    "completed_tags": self.completed_tags,
                    "skipped_tags": self.skipped_tags,
                },
                ensure_ascii=False,
            ),
        )

    def _expire_leases_locked(self) -> None:
        now = time.monotonic()
        expired = [k for k, deadline in self.leased_tags.items() if deadline <= now]
        for k in expired:
            del self.leased_tags[k]

    def _region_skipped_set_locked(self) -> list[str]:
        return [
            slug
            for slug, reason in self.skipped_tags.items()
            if slug not in self.completed_set
            and reason in ("http_404_or_region_filtered", "tag_missing")
        ]

    def status(self) -> dict:
        with self.lock:
            self._expire_leases_locked()
            universe = list(
                dict.fromkeys(self.priority_tags + self.all_tags + list(self.tag_ids.keys()))
            )
            region_skipped = [
                s for s in self._region_skipped_set_locked() if s not in self.leased_tags
            ]
            pending_normal = [
                s
                for s in universe
                if s not in self.completed_set
                and s not in self.skipped_tags
                and s not in self.leased_tags
            ]
            return {
                "out_dir": str(self.out_dir),
                "total_tags_catalog": len(self.all_tags),
                "priority_tags_count": len(self.priority_tags),
                "completed_tags_count": len(self.completed_set),
                "skipped_tags_count": len(self.skipped_tags),
                "region_filtered_retryable_count": len(region_skipped),
                "pending_with_id_count": sum(1 for s in pending_normal if s in self.tag_ids),
                "pending_without_id_count": sum(1 for s in pending_normal if s not in self.tag_ids),
                "resolved_tack_ids_count": len(self.tag_ids),
                "total_media": self.total_media,
                "shards_written": self.shards_written,
                "buffered_records": len(self.buffer),
                "waves_completed": self.waves_completed,
                "session_new_media": self.session_new_media,
                "session_shards_written": len(self.session_shards),
                "session_completed_tags": self.session_completed_tags,
                "session_recovered_from_skipped": self.session_recovered_from_skipped,
                "session_newly_skipped": self.session_newly_skipped,
            }

    def sync_catalog(self, tags: list[dict], priority_slugs: list[str] | None = None) -> dict:
        with self.lock:
            added_catalog = 0
            added_ids = 0
            all_set = set(self.all_tags)
            prio_set = set(self.priority_tags)

            for item in tags:
                if not isinstance(item, dict):
                    continue
                slug = str(
                    item.get("codeName") or item.get("slug") or item.get("defaultName") or ""
                ).strip()
                if not slug:
                    continue
                tid = item.get("id")
                if isinstance(tid, (str, int)) and str(tid).strip():
                    if slug not in self.tag_ids:
                        added_ids += 1
                    self.tag_ids[slug] = str(tid).strip()
                if slug not in all_set:
                    all_set.add(slug)
                    self.all_tags.append(slug)
                    added_catalog += 1
                if slug not in prio_set:
                    prio_set.add(slug)
                    self.priority_tags.append(slug)

            if priority_slugs:
                for slug in priority_slugs:
                    clean = str(slug).strip()
                    if clean and clean not in prio_set:
                        prio_set.add(clean)
                        self.priority_tags.append(clean)
                    if clean and clean not in all_set:
                        all_set.add(clean)
                        self.all_tags.append(clean)
                        added_catalog += 1

            atomic_write_text(
                self.all_tags_path,
                json.dumps({"tags": self.all_tags}, ensure_ascii=False),
            )
            atomic_write_text(
                self.priority_path,
                json.dumps(self.priority_tags, ensure_ascii=False),
            )
            atomic_write_text(
                self.tag_ids_path,
                json.dumps(self.tag_ids, ensure_ascii=False),
            )
            return {
                "ok": True,
                "added_to_catalog": added_catalog,
                "added_tack_ids": added_ids,
                "priority_tags_count": len(self.priority_tags),
                "total_tags_catalog": len(self.all_tags),
                "resolved_tack_ids_count": len(self.tag_ids),
            }

    def next_batch(self, size: int = 100, include_skipped: bool = True, mode: str = "priority") -> dict:
        with self.lock:
            self._expire_leases_locked()
            prio_candidates = [
                s
                for s in self.priority_tags
                if s not in self.completed_set
                and s not in self.leased_tags
                and (include_skipped or s not in self.skipped_tags)
            ]
            skipped_retry = (
                [
                    s
                    for s in self._region_skipped_set_locked()
                    if s not in self.leased_tags and s not in set(prio_candidates)
                ]
                if include_skipped
                else []
            )
            universe = list(dict.fromkeys(self.all_tags + list(self.tag_ids.keys())))
            known_id_pending = [
                s
                for s in universe
                if s not in self.completed_set
                and s not in self.skipped_tags
                and s not in self.leased_tags
                and s in self.tag_ids
                and s not in set(prio_candidates)
            ]
            unknown_id_pending = [
                s
                for s in universe
                if s not in self.completed_set
                and s not in self.skipped_tags
                and s not in self.leased_tags
                and s not in self.tag_ids
                and s not in set(prio_candidates)
            ]

            if mode == "region_skipped":
                ordered = prio_candidates + skipped_retry
            elif mode == "known_ids":
                ordered = prio_candidates + known_id_pending
            else:
                # Prioritize curated/adult/JP trending tags + previously region-filtered tags first,
                # then fast GraphQL tags with known tackIds, then unresolved tags.
                ordered = prio_candidates + skipped_retry + known_id_pending + unknown_id_pending

            chosen = ordered[: max(1, min(500, size))]
            lease_deadline = time.monotonic() + self.lease_ttl_secs
            for s in chosen:
                self.leased_tags[s] = lease_deadline
            batch = [
                {
                    "slug": s,
                    "tack_id": self.tag_ids.get(s),
                    "previously_skipped": s in self.skipped_tags,
                }
                for s in chosen
            ]
            return {
                "batch": batch,
                "remaining_after_batch": max(0, len(ordered) - len(chosen)),
                "breakdown": {
                    "priority": len(prio_candidates),
                    "region_skipped": len(skipped_retry),
                    "known_id_pending": len(known_id_pending),
                    "unknown_id_pending": len(unknown_id_pending),
                },
            }

    def ingest_batch(self, payload: dict) -> dict:
        guard = evaluate_resource_guard(self.out_dir, budget=self.budget)
        if not guard.ok:
            return {
                "ok": False,
                "status": "paused_resource_guard",
                "reasons": list(guard.reasons),
                "resources": guard.snapshot.to_dict(),
            }

        with self.lock:
            new_tag_ids = payload.get("tag_ids") or {}
            if isinstance(new_tag_ids, dict):
                for k, v in new_tag_ids.items():
                    if isinstance(k, str) and k.strip() and v is not None and str(v).strip():
                        self.tag_ids.setdefault(k.strip(), str(v).strip())

            completed_entries = list(payload.get("completed") or [])
            skipped_entries = dict(payload.get("skipped") or {})

            # Also decode any raw `.data` responses sent directly by the browser
            for raw_entry in payload.get("raw_data_pages") or []:
                if not isinstance(raw_entry, dict):
                    continue
                slug = str(raw_entry.get("slug") or "").strip()
                raw_text = raw_entry.get("raw_text") or ""
                http_status = int(raw_entry.get("status") or 200)
                if not slug:
                    continue
                if http_status == 404:
                    skipped_entries[slug] = "jp_browser_http_404"
                    continue
                parsed = extract_tag_feed_payload(raw_text)
                if parsed.get("tag_missing"):
                    skipped_entries[slug] = "jp_browser_tag_missing"
                    continue
                detail = parsed.get("tack_detail") or {}
                if isinstance(detail, dict) and detail.get("id"):
                    self.tag_ids[slug] = str(detail["id"]).strip()
                items = []
                for it in parsed.get("items") or []:
                    if isinstance(it, dict):
                        if isinstance(it.get("tacks"), list):
                            harvest_tack_ids_from_tacks(it["tacks"], self.tag_ids)
                        items.append(it)
                completed_entries.append({"slug": slug, "items": items, "pages": 1})

            batch_new_media = 0
            batch_duplicates = 0
            for slug, reason in skipped_entries.items():
                self.leased_tags.pop(slug, None)
                if slug not in self.completed_set:
                    self.skipped_tags[slug] = str(reason)
                    self.session_newly_skipped += 1

            for entry in completed_entries:
                if not isinstance(entry, dict):
                    continue
                slug = str(entry.get("slug") or "").strip()
                if not slug:
                    continue
                self.leased_tags.pop(slug, None)
                was_skipped = slug in self.skipped_tags
                self.skipped_tags.pop(slug, None)
                if slug not in self.completed_set:
                    self.completed_set.add(slug)
                    self.completed_tags.append(slug)
                    self.session_completed_tags += 1
                    if was_skipped:
                        self.session_recovered_from_skipped += 1

                for raw_item in entry.get("items") or []:
                    if not isinstance(raw_item, dict):
                        continue
                    # Normalize GraphQL nodes if tacks array is present
                    if isinstance(raw_item.get("tacks"), list):
                        norm = normalize_graphql_artwork(raw_item, tag_ids=self.tag_ids)
                        if norm is not None:
                            raw_item = norm
                    before_len = len(self.seen)
                    rec = extract_media_from_item(raw_item, self.seen, source_tag=slug)
                    if rec is not None:
                        if len(self.seen) > before_len:
                            if rec.get("id"):
                                self.pending_seen.append(str(rec["id"]))
                            if rec.get("original_url"):
                                self.pending_seen.append(str(rec["original_url"]))
                        self.buffer.append(rec)
                        self.total_media += 1
                        self.session_new_media += 1
                        batch_new_media += 1
                    else:
                        batch_duplicates += 1
                self.total_pages += int(entry.get("pages") or 1)

            written_shards = self._flush_shards_locked(flush_partial=False)
            self.waves_completed += 1
            self._persist_locked(done=False)

            return {
                "ok": True,
                "batch_new_media": batch_new_media,
                "batch_duplicates": batch_duplicates,
                "shards_written_now": written_shards,
                "total_media": self.total_media,
                "shards_written": self.shards_written,
                "completed_tags_count": len(self.completed_set),
                "skipped_tags_count": len(self.skipped_tags),
                "resolved_tack_ids_count": len(self.tag_ids),
                "session_new_media": self.session_new_media,
                "session_recovered_from_skipped": self.session_recovered_from_skipped,
            }

    def flush(self) -> dict:
        with self.lock:
            written = self._flush_shards_locked(flush_partial=True)
            self._persist_locked(done=False)
            return {
                "ok": True,
                "flushed_shards": written,
                "session_shards": list(self.session_shards),
                "session_new_media": self.session_new_media,
                "session_completed_tags": self.session_completed_tags,
                "session_recovered_from_skipped": self.session_recovered_from_skipped,
                "total_media": self.total_media,
                "shards_written": self.shards_written,
            }


def make_handler(state: PixaiRecoveryState):
    class BridgeHandler(BaseHTTPRequestHandler):
        protocol_version = "HTTP/1.1"

        def log_message(self, format: str, *args) -> None:
            return

        def _send_cors(self) -> None:
            origin = self.headers.get("Origin")
            if origin in ("https://pixai.art", "https://www.pixai.art"):
                self.send_header("Access-Control-Allow-Origin", origin)
            else:
                self.send_header("Access-Control-Allow-Origin", "*")
            self.send_header("Access-Control-Allow-Methods", "GET, POST, OPTIONS")
            self.send_header("Access-Control-Allow-Headers", "Content-Type")

        def _send_json(self, code: int, payload: dict) -> None:
            raw = json.dumps(payload, ensure_ascii=False).encode("utf-8")
            self.send_response(code)
            self._send_cors()
            self.send_header("Content-Type", "application/json; charset=utf-8")
            self.send_header("Content-Length", str(len(raw)))
            self.end_headers()
            self.wfile.write(raw)

        def _read_json_body(self) -> dict:
            length = int(self.headers.get("Content-Length") or "0")
            if length <= 0:
                return {}
            if length > 64 * 1024 * 1024:
                raise ValueError("request body exceeds 64 MiB safety cap")
            raw = self.rfile.read(length)
            data = json.loads(raw.decode("utf-8"))
            if not isinstance(data, dict):
                raise ValueError("JSON body must be an object")
            return data

        def do_OPTIONS(self) -> None:
            self.send_response(HTTPStatus.NO_CONTENT)
            self._send_cors()
            self.send_header("Content-Length", "0")
            self.end_headers()

        def do_GET(self) -> None:
            parsed = urlparse(self.path)
            if parsed.path == "/ping":
                self._send_json(200, {"ok": True})
            elif parsed.path == "/receiver":
                raw = RECEIVER_HTML.encode("utf-8")
                self.send_response(200)
                self._send_cors()
                self.send_header("Content-Type", "text/html; charset=utf-8")
                self.send_header("Content-Length", str(len(raw)))
                self.end_headers()
                self.wfile.write(raw)
            elif parsed.path == "/status":
                self._send_json(200, state.status())
            elif parsed.path == "/next-batch":
                qs = parse_qs(parsed.query)
                size = int((qs.get("size") or ["100"])[0])
                include_skipped = (qs.get("include_skipped") or ["1"])[0] != "0"
                mode = (qs.get("mode") or ["priority"])[0]
                self._send_json(200, state.next_batch(size=size, include_skipped=include_skipped, mode=mode))
            else:
                self._send_json(404, {"error": f"unknown route {parsed.path}"})

        def do_POST(self) -> None:
            parsed = urlparse(self.path)
            try:
                if parsed.path == "/sync-catalog":
                    body = self._read_json_body()
                    res = state.sync_catalog(
                        tags=list(body.get("tags") or []),
                        priority_slugs=body.get("priority_slugs"),
                    )
                    self._send_json(200, res)
                elif parsed.path == "/ingest-batch":
                    body = self._read_json_body()
                    res = state.ingest_batch(body)
                    code = 200 if res.get("ok", True) else 507
                    self._send_json(code, res)
                elif parsed.path == "/flush":
                    self._send_json(200, state.flush())
                else:
                    self._send_json(404, {"error": f"unknown route {parsed.path}"})
            except Exception as exc:
                self._send_json(400, {"ok": False, "error": str(exc)})

    return BridgeHandler


def main() -> int:
    parser = argparse.ArgumentParser(description="Localhost recovery bridge for browser-VPN PixAI crawl")
    parser.add_argument("--out-dir", default=DEFAULT_OUT_DIR)
    parser.add_argument("--port", type=int, default=8799)
    parser.add_argument("--shard-size", type=int, default=500)
    args = parser.parse_args()

    state = PixaiRecoveryState(Path(args.out_dir), shard_size=args.shard_size)
    server = ThreadingHTTPServer(("127.0.0.1", args.port), make_handler(state))

    def _shutdown(_signum, _frame):
        state.flush()
        threading.Thread(target=server.shutdown, daemon=True).start()

    signal.signal(signal.SIGINT, _shutdown)
    signal.signal(signal.SIGTERM, _shutdown)

    print(json.dumps({"listening": f"http://127.0.0.1:{args.port}", "status": state.status()}), flush=True)
    try:
        server.serve_forever()
    finally:
        state.flush()
        server.server_close()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
