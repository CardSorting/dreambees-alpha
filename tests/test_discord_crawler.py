# [LAYER: UI]
"""Unit and integration tests for discord_crawler."""

import json
import os
import struct
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from discord_crawler.extractor import extract_media_from_message
from discord_crawler.storage import (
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


class TestDiscordCrawler(unittest.TestCase):
    def test_extract_media_attachments_embeds_and_dedup(self) -> None:
        seen: set[str] = set()
        msg = {
            "id": "111222333",
            "author": {"id": "u1", "username": "alice", "global_name": "Alice"},
            "timestamp": "2026-12-04T10:00:00Z",
            "content": "a neon dreamscape",
            "attachments": [
                {
                    "id": "a1",
                    "filename": "render.png",
                    "content_type": "image/png",
                    "url": "https://cdn.discordapp.com/attachments/1/2/render.png",
                    "width": 1024,
                    "height": 1024,
                    "size": 123456,
                },
                {
                    "id": "a2",
                    "filename": "notes.txt",
                    "content_type": "text/plain",
                    "url": "https://cdn.discordapp.com/attachments/1/2/notes.txt",
                    "size": 42,
                },
            ],
            "embeds": [
                {
                    "image": {
                        "url": "https://cdn.discordapp.com/attachments/1/2/embed_img.webp",
                        "width": 512,
                        "height": 512,
                    },
                    "thumbnail": {
                        "url": "https://cdn.discordapp.com/attachments/1/2/render.png",
                        "width": 128,
                        "height": 128,
                    },
                }
            ],
        }

        records = extract_media_from_message(msg, "662267976984297473", "1054958023698825266", seen)
        self.assertEqual(len(records), 2)
        self.assertEqual(records[0]["original_url"], "https://cdn.discordapp.com/attachments/1/2/render.png")
        self.assertEqual(records[0]["message_id"], "111222333")
        self.assertEqual(records[0]["author"]["username"], "alice")
        self.assertEqual(records[0]["timestamp"], "2026-12-04T10:00:00Z")
        self.assertEqual(records[0]["content"], "a neon dreamscape")
        self.assertEqual(records[0]["width"], 1024)
        self.assertEqual(records[0]["height"], 1024)
        self.assertEqual(records[0]["size"], 123456)
        self.assertEqual(records[1]["original_url"], "https://cdn.discordapp.com/attachments/1/2/embed_img.webp")

        # Re-extracting the same message yields 0 new records due to seen set
        dup_records = extract_media_from_message(msg, "662267976984297473", "1054958023698825266", seen)
        self.assertEqual(dup_records, [])

    def test_storage_glxb_checkpoint_and_seen(self) -> None:
        with tempfile.TemporaryDirectory() as tmpdir:
            tmp = Path(tmpdir)

            # GLXB v1 round-trip
            sample = [{"original_url": "https://example.com/a.png", "message_id": "1"}]
            encoded = encode_jsonb_shard(sample)
            decoded = _decode_jsonb_shard(encoded)
            self.assertEqual(decoded, sample)

            # Atomic checkpoint round-trip
            ckpt_path = tmp / "checkpoint.json"
            self.assertFalse(load_checkpoint(ckpt_path)["completed"])
            save_checkpoint(
                ckpt_path,
                {
                    "before_id": "999",
                    "total_messages": 10,
                    "total_media": 4,
                    "shards_written": 1,
                    "completed": True,
                },
            )
            loaded = load_checkpoint(ckpt_path)
            self.assertEqual(loaded["before_id"], "999")
            self.assertEqual(loaded["total_messages"], 10)
            self.assertEqual(loaded["total_media"], 4)
            self.assertEqual(loaded["shards_written"], 1)
            self.assertTrue(loaded["completed"])

            # seen_ids.txt round-trip
            seen_path = tmp / "seen_ids.txt"
            save_seen(seen_path, {"id_a", "id_b"})
            self.assertEqual(load_seen(seen_path), {"id_a", "id_b"})

    def test_crawler_export_mode_and_missing_token(self) -> None:
        with tempfile.TemporaryDirectory() as tmpdir:
            tmp = Path(tmpdir)
            export_path = tmp / "export.json"
            out_dir = tmp / "shards"
            export_payload = {
                "messages": [
                    {
                        "id": "5001",
                        "author": {"id": "u1", "username": "bob"},
                        "timestamp": "2026-12-04T10:01:00Z",
                        "content": "sunset",
                        "attachments": [
                            {
                                "id": "att1",
                                "filename": "sunset.jpg",
                                "content_type": "image/jpeg",
                                "url": "https://cdn.discordapp.com/attachments/1/2/sunset.jpg",
                                "width": 800,
                                "height": 600,
                                "size": 54321,
                            }
                        ],
                    }
                ]
            }
            export_path.write_text(json.dumps(export_payload), encoding="utf-8")

            res = subprocess.run(
                [
                    sys.executable,
                    str(ROOT / "discord_crawler" / "crawler.py"),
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
            self.assertEqual(records[0]["original_url"], "https://cdn.discordapp.com/attachments/1/2/sunset.jpg")
            self.assertTrue((out_dir / "checkpoint.json").exists())
            self.assertTrue((out_dir / "seen_ids.txt").exists())

            # Missing DISCORD_BOT_TOKEN in api mode fails cleanly
            env = {k: v for k, v in os.environ.items() if k != "DISCORD_BOT_TOKEN"}
            api_res = subprocess.run(
                [
                    sys.executable,
                    str(ROOT / "discord_crawler" / "crawler.py"),
                    "--mode",
                    "api",
                    "--out-dir",
                    str(out_dir),
                ],
                env=env,
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertNotEqual(api_res.returncode, 0)
            self.assertIn("DISCORD_BOT_TOKEN", api_res.stderr + api_res.stdout)


if __name__ == "__main__":
    unittest.main()
