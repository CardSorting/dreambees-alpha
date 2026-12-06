# [LAYER: UI]
"""Unit and integration tests for civitai_crawler."""

import json
import struct
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from civitai_crawler.extractor import extract_media_from_item
from civitai_crawler.storage import (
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


class TestCivitaiCrawler(unittest.TestCase):
    def test_extract_media_from_item_filter_metadata_and_dedup(self) -> None:
        seen: set[str] = set()
        video_item = {
            "id": 100,
            "type": "video",
            "url": "https://image.civitai.com/xG1nkqKTMzGDvpLrqFT7WA/vid/100.mp4",
        }
        self.assertIsNone(extract_media_from_item(video_item, seen))

        img_item = {
            "id": 200,
            "type": "image",
            "url": "https://image.civitai.com/xG1nkqKTMzGDvpLrqFT7WA/img/200.jpeg",
            "username": "civit_creator",
            "postId": 555,
            "width": 1024,
            "height": 1536,
            "baseModel": "SDXL 1.0",
            "hash": "UBL_:rOp",
            "nsfwLevel": "None",
            "createdAt": "2026-12-04T10:00:00Z",
            "meta": {
                "prompt": "epic mountain sunrise",
                "negativePrompt": "blurry, watermark",
            },
        }
        rec = extract_media_from_item(img_item, seen)
        self.assertIsNotNone(rec)
        assert rec is not None
        self.assertEqual(rec["id"], 200)
        self.assertEqual(rec["prompt"], "epic mountain sunrise")
        self.assertEqual(rec["negativePrompt"], "blurry, watermark")
        self.assertEqual(rec["username"], "civit_creator")
        self.assertEqual(rec["postId"], 555)
        self.assertEqual(rec["baseModel"], "SDXL 1.0")
        self.assertEqual(rec["hash"], "UBL_:rOp")
        self.assertEqual(rec["nsfwLevel"], "None")

        # Duplicate item returns None
        self.assertIsNone(extract_media_from_item(img_item, seen))

    def test_storage_glxb_checkpoint_and_seen(self) -> None:
        with tempfile.TemporaryDirectory() as tmpdir:
            tmp = Path(tmpdir)

            sample = [{"id": 1, "url": "https://image.civitai.com/a.jpeg"}]
            encoded = encode_jsonb_shard(sample)
            self.assertEqual(_decode_jsonb_shard(encoded), sample)

            ckpt_path = tmp / "checkpoint.json"
            self.assertFalse(load_checkpoint(ckpt_path)["completed"])
            save_checkpoint(
                ckpt_path,
                {
                    "next_cursor": "98765",
                    "total_pages": 5,
                    "total_media": 500,
                    "shards_written": 1,
                    "completed": True,
                },
            )
            loaded = load_checkpoint(ckpt_path)
            self.assertEqual(loaded["next_cursor"], "98765")
            self.assertEqual(loaded["total_pages"], 5)
            self.assertEqual(loaded["total_media"], 500)
            self.assertEqual(loaded["shards_written"], 1)
            self.assertTrue(loaded["completed"])

            seen_path = tmp / "seen_ids.txt"
            save_seen(seen_path, {"200", "201"})
            self.assertEqual(load_seen(seen_path), {"200", "201"})

    def test_crawler_export_mode_end_to_end(self) -> None:
        with tempfile.TemporaryDirectory() as tmpdir:
            tmp = Path(tmpdir)
            export_path = tmp / "civitai_export.json"
            out_dir = tmp / "shards"
            export_payload = {
                "items": [
                    {
                        "id": 3001,
                        "type": "image",
                        "url": "https://image.civitai.com/xG1nkqKTMzGDvpLrqFT7WA/img/3001.png",
                        "username": "artist_1",
                        "meta": {"prompt": "forest temple"},
                    },
                    {
                        "id": 3001,
                        "type": "image",
                        "url": "https://image.civitai.com/xG1nkqKTMzGDvpLrqFT7WA/img/3001.png",
                        "username": "artist_1",
                        "meta": {"prompt": "forest temple"},
                    },
                    {
                        "id": 3002,
                        "type": "video",
                        "url": "https://image.civitai.com/xG1nkqKTMzGDvpLrqFT7WA/vid/3002.mp4",
                    },
                ]
            }
            export_path.write_text(json.dumps(export_payload), encoding="utf-8")

            res = subprocess.run(
                [
                    sys.executable,
                    str(ROOT / "civitai_crawler" / "crawler.py"),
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
            self.assertEqual(records[0]["id"], 3001)
            self.assertEqual(records[0]["prompt"], "forest temple")
            self.assertTrue((out_dir / "checkpoint.json").exists())
            self.assertTrue((out_dir / "seen_ids.txt").exists())


if __name__ == "__main__":
    unittest.main()
