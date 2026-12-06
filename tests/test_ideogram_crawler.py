# [LAYER: UI]
"""Unit and integration tests for ideogram_crawler."""

import io
import json
import struct
import subprocess
import sys
import tempfile
import unittest
import urllib.error
from email.message import Message
from pathlib import Path
from unittest.mock import patch

ROOT = Path(__file__).resolve().parent.parent
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from ideogram_crawler.crawler import _extract_feed_page, fetch_explore_page
from ideogram_crawler.extractor import extract_media_from_asset
from ideogram_crawler.storage import (
    JSONB_MAGIC,
    JSONB_VERSION,
    encode_jsonb_shard,
    load_checkpoint,
    load_seen,
    save_checkpoint,
    save_seen,
)


def _decode_jsonb_shard(data: bytes) -> list[dict]:
    assert data[:4] == JSONB_MAGIC
    version, count = struct.unpack("<HI", data[4:10])
    assert version == JSONB_VERSION
    offset = 10
    records = []
    for _ in range(count):
        (length,) = struct.unpack("<I", data[offset : offset + 4])
        offset += 4
        records.append(json.loads(data[offset : offset + length].decode("utf-8")))
        offset += length
    assert offset == len(data)
    return records


class TestIdeogramCrawler(unittest.TestCase):
    def test_extract_media_from_asset_and_dedup(self) -> None:
        seen: set[str] = set()
        item = {
            "response_id": "resp_123",
            "prompt": "cyberpunk botanical garden",
            "user": {"handle": "flora_ai"},
            "visibility": "public",
            "width": 1024,
            "height": 1024,
        }
        rec = extract_media_from_asset(item, seen)
        self.assertIsNotNone(rec)
        assert rec is not None
        self.assertEqual(rec["response_id"], "resp_123")
        self.assertEqual(
            rec["image_url"],
            "https://ideogram.ai/assets/image/balanced/response/resp_123@2k",
        )
        self.assertEqual(rec["prompt"], "cyberpunk botanical garden")
        self.assertEqual(rec["creator"], "flora_ai")
        self.assertEqual(rec["user_handle"], "flora_ai")
        self.assertEqual(rec["visibility"], "public")

        # Duplicate item returns None
        self.assertIsNone(extract_media_from_asset(item, seen))

    def test_storage_glxb_checkpoint_and_seen(self) -> None:
        with tempfile.TemporaryDirectory() as tmpdir:
            tmp = Path(tmpdir)

            sample = [{"image_url": "https://ideogram.ai/assets/image/balanced/response/r1@2k", "response_id": "r1"}]
            encoded = encode_jsonb_shard(sample)
            self.assertEqual(_decode_jsonb_shard(encoded), sample)

            ckpt_path = tmp / "checkpoint.json"
            self.assertFalse(load_checkpoint(ckpt_path)["completed"])
            save_checkpoint(
                ckpt_path,
                {
                    "next_cursor": "cursor_abc",
                    "total_pages": 3,
                    "total_media": 42,
                    "shards_written": 1,
                    "completed": True,
                },
            )
            loaded = load_checkpoint(ckpt_path)
            self.assertEqual(loaded["next_cursor"], "cursor_abc")
            self.assertEqual(loaded["total_pages"], 3)
            self.assertEqual(loaded["total_media"], 42)
            self.assertEqual(loaded["shards_written"], 1)
            self.assertTrue(loaded["completed"])

            seen_path = tmp / "seen_ids.txt"
            save_seen(seen_path, {"resp_1", "resp_2"})
            self.assertEqual(load_seen(seen_path), {"resp_1", "resp_2"})

    def test_crawler_export_mode_end_to_end(self) -> None:
        with tempfile.TemporaryDirectory() as tmpdir:
            tmp = Path(tmpdir)
            export_path = tmp / "ideogram_export.json"
            out_dir = tmp / "shards"
            export_payload = {
                "assets": [
                    {
                        "response_id": "resp_9001",
                        "prompt": "minimalist mountain poster",
                        "creator": "studio_k",
                    },
                    {
                        "response_id": "resp_9001",
                        "prompt": "minimalist mountain poster",
                        "creator": "studio_k",
                    },
                ]
            }
            export_path.write_text(json.dumps(export_payload), encoding="utf-8")

            res = subprocess.run(
                [
                    sys.executable,
                    str(ROOT / "ideogram_crawler" / "crawler.py"),
                    "--mode",
                    "export",
                    "--input",
                    str(export_path),
                    "--out-dir",
                    str(out_dir),
                ],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(res.returncode, 0, msg=res.stderr)
            shard_files = sorted(out_dir.glob("shard_*.jsonb"))
            self.assertEqual(len(shard_files), 1)
            records = _decode_jsonb_shard(shard_files[0].read_bytes())
            self.assertEqual(len(records), 1)
            self.assertEqual(records[0]["response_id"], "resp_9001")
            self.assertEqual(records[0]["creator"], "studio_k")
            self.assertTrue((out_dir / "checkpoint.json").exists())
            self.assertTrue((out_dir / "seen_ids.txt").exists())

    def test_extract_feed_page_variants(self) -> None:
        self.assertEqual(_extract_feed_page([{"id": "1"}]), ([{"id": "1"}], None))
        self.assertEqual(_extract_feed_page("bad"), ([], None))
        self.assertEqual(
            _extract_feed_page({"assets": [{"id": "a"}], "next_cursor": "c1"}),
            ([{"id": "a"}], "c1"),
        )
        self.assertEqual(
            _extract_feed_page({"responses": [{"id": "r"}], "cursor": 42}),
            ([{"id": "r"}], "42"),
        )
        self.assertEqual(
            _extract_feed_page({"items": [{"id": "i"}], "pagination": {"next_cursor": "p2"}}),
            ([{"id": "i"}], "p2"),
        )
        self.assertEqual(
            _extract_feed_page({"data": [{"id": "d"}]}),
            ([{"id": "d"}], None),
        )

    def test_fetch_explore_page_params_headers_and_retry(self) -> None:
        class _FakeResp:
            def __init__(self, body: dict) -> None:
                self._raw = json.dumps(body).encode("utf-8")

            def read(self) -> bytes:
                return self._raw

            def __enter__(self):
                return self

            def __exit__(self, exc_type, exc, tb):
                return False

        seen_requests = []

        def fake_urlopen_ok(req, timeout=25):
            seen_requests.append(req)
            return _FakeResp({"assets": [{"response_id": "r_ok"}], "next_cursor": "cur_2"})

        with patch("urllib.request.urlopen", side_effect=fake_urlopen_ok):
            items, next_cur = fetch_explore_page(
                cursor="cur_1",
                auth_token="tok_secret",
                cookie="sid=abc",
                sort="top",
                category="poster",
            )

        self.assertEqual(items, [{"response_id": "r_ok"}])
        self.assertEqual(next_cur, "cur_2")
        self.assertEqual(len(seen_requests), 1)
        req = seen_requests[0]
        self.assertIn("sort=top", req.full_url)
        self.assertIn("category=poster", req.full_url)
        self.assertIn("cursor=cur_1", req.full_url)
        self.assertEqual(req.get_header("Authorization"), "Bearer tok_secret")
        self.assertEqual(req.get_header("Cookie"), "sid=abc")

        # Transient 429 with Retry-After retries and succeeds on next attempt
        hdrs = Message()
        hdrs["Retry-After"] = "1"
        err_429 = urllib.error.HTTPError(
            url="https://ideogram.ai/api/v2/feeds/explore",
            code=429,
            msg="Too Many Requests",
            hdrs=hdrs,
            fp=io.BytesIO(b""),
        )
        attempts = {"n": 0}

        def fake_urlopen_retry(req, timeout=25):
            attempts["n"] += 1
            if attempts["n"] == 1:
                raise err_429
            return _FakeResp({"assets": [{"response_id": "r_after_429"}], "next_cursor": None})

        with (
            patch("urllib.request.urlopen", side_effect=fake_urlopen_retry),
            patch("time.sleep") as mock_sleep,
        ):
            items, next_cur = fetch_explore_page(max_retries=2)

        self.assertEqual(attempts["n"], 2)
        self.assertEqual(items, [{"response_id": "r_after_429"}])
        self.assertIsNone(next_cur)
        mock_sleep.assert_called_once()

        # Non-transient 403 fails immediately without sleeping or retrying
        err_403 = urllib.error.HTTPError(
            url="https://ideogram.ai/api/v2/feeds/explore",
            code=403,
            msg="Forbidden",
            hdrs=Message(),
            fp=io.BytesIO(b""),
        )
        fail_attempts = {"n": 0}

        def fake_urlopen_403(req, timeout=25):
            fail_attempts["n"] += 1
            raise err_403

        with (
            patch("urllib.request.urlopen", side_effect=fake_urlopen_403),
            patch("time.sleep") as mock_sleep_403,
        ):
            with self.assertRaises(RuntimeError):
                fetch_explore_page(max_retries=3)

        self.assertEqual(fail_attempts["n"], 1)
        mock_sleep_403.assert_not_called()


if __name__ == "__main__":
    unittest.main()
