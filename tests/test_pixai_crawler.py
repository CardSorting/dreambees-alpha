# [LAYER: UI]
"""Unit and integration tests for pixai_crawler."""

import json
import struct
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parent.parent
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from pixai_crawler.crawler import (
    build_tag_url,
    download_image_for_record,
    fetch_tag_page,
    parse_artwork_sitemap_xml,
)
from pixai_crawler.extractor import (
    decode_turbo_stream,
    extract_artwork_detail_payload,
    extract_home_feed_payload,
    extract_media_from_item,
    extract_tag_feed_payload,
)
from pixai_crawler.storage import (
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


def _sample_tag_dotdata() -> str:
    """Build a minimal React Router 7 Turbo-Stream `.data` array for `/tags/artwork/original`."""
    arr = [
        {"_1": 2},  # 0: root map
        "routes/_app.tags.artwork.$tag",  # 1
        {"_3": 4},  # 2
        "data",  # 3
        {"_5": 6, "_7": 8, "_9": 10},  # 4
        "tagMissing",  # 5
        False,  # 6
        "tagSlug",  # 7
        "original",  # 8
        "initialArtworkFeed",  # 9
        {"_11": 12, "_13": 14, "_15": 16, "_17": 18},  # 10
        "data",  # 11
        [19],  # 12
        "page",  # 13
        1,  # 14
        "totalPages",  # 15
        5,  # 16
        "hasNextPage",  # 17
        True,  # 18
        {"_20": 21, "_22": 23, "_24": 25, "_26": 27},  # 19: artwork item
        "id",  # 20
        "2069181963206718028",  # 21
        "prompts",  # 22
        "anime girl with white hair, watercolor",  # 23
        "media",  # 24
        {"_28": 29, "_30": 31, "_32": 33},  # 25
        "author",  # 26
        {"_34": 35},  # 27
        "publicUrl",  # 28
        "https://images-ng.pixai.art/images/orig/sample-uuid",  # 29
        "width",  # 30
        1024,  # 31
        "height",  # 32
        1536,  # 33
        "username",  # 34
        "pix_artist",  # 35
    ]
    return json.dumps(arr)


class TestPixaiCrawler(unittest.TestCase):
    def test_build_tag_url_variants(self) -> None:
        self.assertEqual(
            build_tag_url("original", page=2),
            "https://pixai.art/tags/artwork/original.data?page=2",
        )
        self.assertEqual(
            build_tag_url("original", page=1, locale="ja", use_data_endpoint=False),
            "https://pixai.art/ja/tags/artwork/original?page=1",
        )

    def test_decode_turbo_stream_dotdata_and_html(self) -> None:
        dotdata = _sample_tag_dotdata()
        parsed = extract_tag_feed_payload(dotdata)
        self.assertFalse(parsed["tag_missing"])
        self.assertEqual(parsed["tag_slug"], "original")
        self.assertEqual(parsed["page"], 1)
        self.assertEqual(parsed["total_pages"], 5)
        self.assertTrue(parsed["has_next_page"])
        self.assertEqual(len(parsed["items"]), 1)
        self.assertEqual(parsed["items"][0]["id"], "2069181963206718028")

        # Also test HTML wrapper with `streamController.enqueue("...")`
        escaped = json.dumps(dotdata)
        html = f'<html><script>window.__reactRouterContext.streamController.enqueue({escaped})</script><a href="/tags/artwork/kimono">Kimono</a></html>'
        parsed_html = extract_tag_feed_payload(html)
        self.assertEqual(len(parsed_html["items"]), 1)
        self.assertIn("kimono", parsed_html["related_tags"])

    def test_extract_home_feed_payload(self) -> None:
        arr = [
            {"_1": 2},
            "loaderData",
            {"_3": 4},
            "routes/_app._index",
            {"_5": 6},
            "dehydratedState",
            {"_7": 8},
            "queries",
            [9, 18],
            {"_10": 11, "_12": 13},  # 9: artworks query
            "queryKey",
            [[14, 15]],
            "state",
            {"_16": 17},
            "artwork",
            "getRecommendArtworksVisitor",
            "data",
            {"_19": 20},
            {"_10": 21, "_12": 22},  # 18: tack gallery query
            "pages",
            [{"_16": [23]}],
            [[24, 25]],
            {"_16": {"_16": [{"_26": 27}]}},
            {"_28": 29, "_30": {"_31": 32}},
            "tack",
            "gallery",
            "codeName",
            "original",
            "id",
            "999001",
            "media",
            "publicUrl",
            "https://images-ng.pixai.art/images/orig/home-uuid",
        ]
        decoded = decode_turbo_stream(json.dumps(arr))
        self.assertIsNotNone(decoded)
        home = extract_home_feed_payload(json.dumps(arr))
        self.assertEqual(len(home["items"]), 1)
        self.assertEqual(home["items"][0]["id"], "999001")
        self.assertEqual(home["featured_tags"], ["original"])

    def test_extract_media_from_item_and_dedup(self) -> None:
        seen: set[str] = set()
        item = {
            "id": "2069181963206718028",
            "mediaId": "778711129436147307",
            "title": "Angel Portrait",
            "prompts": "soft lighting, anime girl",
            "likedCount": 559,
            "isSensitive": False,
            "createdAt": "2026-10-20T07:20:40.837Z",
            "imageBlurHash": "LKO2?U%2Tw=w",
            "author": {"id": "2041568", "username": "pix_artist", "displayName": "Artist"},
            "media": {
                "width": 1232,
                "height": 1632,
                "thumbnailUrl": "https://images-ng.pixai.art/images/thumb/abc",
                "publicUrl": "https://images-ng.pixai.art/images/orig/abc",
            },
        }
        rec = extract_media_from_item(item, seen, source_tag="original")
        self.assertIsNotNone(rec)
        assert rec is not None
        self.assertEqual(rec["id"], "2069181963206718028")
        self.assertEqual(rec["original_url"], "https://images-ng.pixai.art/images/orig/abc")
        self.assertEqual(rec["prompt"], "soft lighting, anime girl")
        self.assertEqual(rec["username"], "pix_artist")
        self.assertEqual(rec["retrieval_tags"], ["original"])
        self.assertEqual(rec["source_project"], "https://pixai.art/tags/artwork/original")

        # Duplicate item returns None
        self.assertIsNone(extract_media_from_item(item, seen, source_tag="original"))

    def test_decode_ndjson_and_extract_artwork_detail(self) -> None:
        arr = [
            {"_1": 2},
            "routes/_app.artwork.$idSlug",
            {"_3": 4},
            "data",
            {"_5": 6, "_7": 8, "_9": 10},
            "title",
            "Kimono Portrait",
            "tags",
            ["Kimono", "white hair"],
            "artworkApollo",
            {"_11": 12, "_13": 14},
            "artworkId",
            "2083993505209223430",
            "artworkData",
            {"_15": 16},
            "artwork",
            {"_17": 18, "_19": 20, "_21": 22},
            "id",
            "2083993505209223430",
            "prompts",
            "kimono anime girl under cherry blossoms",
            "media",
            {"_23": 24, "_25": 26, "_27": 28},
            "width",
            1104,
            "imageType",
            "webp",
            "urls",
            [{"_29": 30, "_31": 32}],
            "variant",
            "PUBLIC",
            "url",
            "https://images-ng.pixai.art/ji/orig/e442264c-127e-4f7a-baa8-e69174fefd62",
        ]
        # Simulate multi-line NDJSON stream from React Router 7 `.data`
        ndjson = json.dumps(arr) + "\n" + json.dumps([{"deferred": True}]) + "\n"
        detail = extract_artwork_detail_payload(ndjson)
        self.assertIsNotNone(detail)
        assert detail is not None
        rec = extract_media_from_item(detail, set())
        self.assertIsNotNone(rec)
        assert rec is not None
        self.assertEqual(rec["id"], "2083993505209223430")
        self.assertEqual(
            rec["original_url"],
            "https://images-ng.pixai.art/ji/orig/e442264c-127e-4f7a-baa8-e69174fefd62",
        )
        self.assertEqual(rec["file_metadata"]["file_format"], "webp")
        self.assertIn("Kimono", rec["retrieval_tags"])

    def test_parse_artwork_sitemap_xml_deduplicates_locales(self) -> None:
        xml_sample = """<?xml version="1.0" encoding="UTF-8"?>
        <urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9"
                xmlns:image="http://www.google.com/schemas/sitemap-image/1.1">
          <url>
            <loc>https://pixai.art/artwork/2057304669521595799</loc>
            <lastmod>2026-09-23T07:02:57.508Z</lastmod>
            <image:image>
              <image:loc>https://images-ng.pixai.art/images/orig/11579ad7-3e89-4ee4-9d94-2799ece407b4</image:loc>
            </image:image>
          </url>
          <url>
            <loc>https://pixai.art/ja/artwork/2057304669521595799</loc>
            <lastmod>2026-09-23T07:02:57.508Z</lastmod>
            <image:image>
              <image:loc>https://images-ng.pixai.art/images/orig/11579ad7-3e89-4ee4-9d94-2799ece407b4</image:loc>
            </image:image>
          </url>
          <url>
            <loc>https://pixai.art/artwork/2057304669521595800</loc>
            <image:image>
              <image:loc>https://images-ng.pixai.art/images/orig/22579ad7-3e89-4ee4-9d94-2799ece407b4</image:loc>
            </image:image>
          </url>
        </urlset>"""
        entries = parse_artwork_sitemap_xml(xml_sample)
        self.assertEqual(len(entries), 2)
        self.assertEqual(entries[0]["id"], "2057304669521595799")
        self.assertEqual(
            entries[0]["url"],
            "https://images-ng.pixai.art/images/orig/11579ad7-3e89-4ee4-9d94-2799ece407b4",
        )
        self.assertEqual(entries[1]["id"], "2057304669521595800")

    def test_download_image_for_record_writes_atomically_and_hashes(self) -> None:
        fake_bytes = b"\x89PNG\r\n\x1a\nfakepngpayload"

        class _FakeResp:
            headers = {"Content-Type": "image/png"}

            def read(self) -> bytes:
                return fake_bytes

            def __enter__(self):
                return self

            def __exit__(self, *args):
                return False

        with tempfile.TemporaryDirectory() as tmpdir:
            images_dir = Path(tmpdir) / "images"
            record = {
                "id": "777",
                "original_url": "https://images-ng.pixai.art/images/orig/777",
                "file_metadata": {"file_format": "webp"},
            }
            with mock.patch("urllib.request.urlopen", return_value=_FakeResp()) as m_open:
                dest = download_image_for_record(record, images_dir)
                self.assertIsNotNone(dest)
                assert dest is not None
                self.assertTrue(dest.exists())
                self.assertEqual(dest.name, "777.png")
                self.assertEqual(record["file_metadata"]["file_format"], "png")
                self.assertEqual(record["file_metadata"]["file_size_bytes"], len(fake_bytes))
                self.assertEqual(len(record["file_metadata"]["content_hash"]), 64)
                self.assertEqual(m_open.call_count, 1)

                # Calling again reuses existing file without network call
                dest2 = download_image_for_record(record, images_dir)
                self.assertEqual(dest2, dest)
                self.assertEqual(m_open.call_count, 1)

    def test_fetch_tag_page_handles_404_region_filter_gracefully(self) -> None:
        with mock.patch("pixai_crawler.crawler._http_get_text", return_value=(404, "")):
            res = fetch_tag_page("restricted_tag", page=1)
        self.assertEqual(res["status"], 404)
        self.assertTrue(res["tag_missing"])
        self.assertEqual(res["items"], [])
        self.assertFalse(res["has_next_page"])

    def test_storage_glxb_checkpoint_and_seen(self) -> None:
        with tempfile.TemporaryDirectory() as tmpdir:
            tmp = Path(tmpdir)
            sample = [{"id": "1", "url": "https://images-ng.pixai.art/images/orig/a"}]
            encoded = encode_jsonb_shard(sample)
            self.assertEqual(_decode_jsonb_shard(encoded), sample)

            ckpt_path = tmp / "checkpoint.json"
            self.assertFalse(load_checkpoint(ckpt_path)["completed"])
            save_checkpoint(
                ckpt_path,
                {
                    "mode": "tag",
                    "locale": "ja",
                    "active_tag": "original",
                    "next_page": 3,
                    "pending_tags": ["kimono"],
                    "completed_tags": ["landscape"],
                    "skipped_tags": {"restricted_tag": "http_404_or_region_filtered"},
                    "total_pages": 4,
                    "total_media": 96,
                    "shards_written": 1,
                    "completed": False,
                },
            )
            loaded = load_checkpoint(ckpt_path)
            self.assertEqual(loaded["locale"], "ja")
            self.assertEqual(loaded["next_page"], 3)
            self.assertEqual(loaded["skipped_tags"]["restricted_tag"], "http_404_or_region_filtered")
            self.assertEqual(loaded["total_media"], 96)

            seen_path = tmp / "seen_ids.txt"
            save_seen(seen_path, {"200", "201"})
            self.assertEqual(load_seen(seen_path), {"200", "201"})

    def test_crawler_export_mode_end_to_end(self) -> None:
        with tempfile.TemporaryDirectory() as tmpdir:
            tmp = Path(tmpdir)
            export_path = tmp / "pixai_export.json"
            out_dir = tmp / "shards"
            export_payload = {
                "data": [
                    {
                        "id": "5001",
                        "prompts": "floating island castle",
                        "author": {"username": "sky_painter"},
                        "media": {
                            "width": 1024,
                            "height": 1024,
                            "publicUrl": "https://images-ng.pixai.art/images/orig/5001",
                        },
                    },
                    {
                        "id": "5001",
                        "prompts": "floating island castle",
                        "author": {"username": "sky_painter"},
                        "media": {
                            "width": 1024,
                            "height": 1024,
                            "publicUrl": "https://images-ng.pixai.art/images/orig/5001",
                        },
                    },
                ]
            }
            export_path.write_text(json.dumps(export_payload), encoding="utf-8")

            res = subprocess.run(
                [
                    sys.executable,
                    str(ROOT / "pixai_crawler" / "crawler.py"),
                    "--mode",
                    "export",
                    "--tag",
                    "original",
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
            self.assertEqual(records[0]["id"], "5001")
            self.assertEqual(records[0]["prompt"], "floating island castle")
            self.assertEqual(records[0]["retrieval_tags"], ["original"])
            self.assertTrue((out_dir / "checkpoint.json").exists())
            self.assertTrue((out_dir / "seen_ids.txt").exists())

    def test_graphql_wave_normalization_and_tack_id_harvesting(self) -> None:
        import threading
        from unittest.mock import patch
        from pixai_crawler.graphql_wave import normalize_graphql_artwork, process_single_tag

        tag_ids: dict[str, str] = {}
        lock = threading.Lock()
        node = {
            "id": "99001",
            "prompts": "moonlit shrine",
            "tacks": [
                {"id": "111", "codeName": "shrine"},
                {"id": "222", "codeName": "moonlight"},
            ],
            "media": {"publicUrl": "https://images-ng.pixai.art/gi/orig/99001"},
        }
        norm = normalize_graphql_artwork(node, tag_ids=tag_ids, lock=lock)
        self.assertIsNotNone(norm)
        assert norm is not None
        self.assertEqual(norm["tags"], ["shrine", "moonlight"])
        self.assertEqual(tag_ids, {"shrine": "111", "moonlight": "222"})

        with patch(
            "pixai_crawler.graphql_wave.fetch_graphql_tag_page",
            return_value=([node], None, False),
        ) as mock_gql:
            res = process_single_tag("shrine", tag_ids, lock, pages_per_tag=2, max_retries=1)
        self.assertEqual(res["status"], "ok")
        self.assertEqual(len(res["items"]), 1)
        mock_gql.assert_called_once()

    def test_append_seen_and_decode_http_body_gzip(self) -> None:
        import gzip
        from pixai_crawler.graphql_wave import decode_http_body
        from pixai_crawler.storage import append_seen

        with tempfile.TemporaryDirectory() as tmpdir:
            seen_path = Path(tmpdir) / "seen_ids.txt"
            self.assertEqual(append_seen(seen_path, ["id_1", "id_2"]), 2)
            self.assertEqual(append_seen(seen_path, ["id_3"]), 1)
            self.assertEqual(load_seen(seen_path), {"id_1", "id_2", "id_3"})

        raw_gz = gzip.compress(b'{"hello":"pixai"}')
        self.assertEqual(decode_http_body(raw_gz, "gzip"), '{"hello":"pixai"}')
        self.assertEqual(decode_http_body(b'{"plain":true}', ""), '{"plain":true}')

    def test_browser_bridge_state_prioritizes_region_skipped_and_writes_shards(self) -> None:
        from pixai_crawler.browser_bridge import PixaiRecoveryState

        with tempfile.TemporaryDirectory() as tmpdir:
            out_dir = Path(tmpdir)
            (out_dir / "all_tags.json").write_text(
                json.dumps({"tags": ["normal_tag", "jp_blocked_tag"]}), encoding="utf-8"
            )
            (out_dir / "tag_ids.json").write_text(
                json.dumps({"normal_tag": "1001"}), encoding="utf-8"
            )
            (out_dir / "tag_wave_state.json").write_text(
                json.dumps(
                    {
                        "waves_completed": 1,
                        "completed_tags": [],
                        "skipped_tags": {"jp_blocked_tag": "http_404_or_region_filtered"},
                    }
                ),
                encoding="utf-8",
            )
            state = PixaiRecoveryState(out_dir, shard_size=2)
            state.sync_catalog([{"id": "2002", "codeName": "umamusume"}])

            batch = state.next_batch(size=10, mode="priority")["batch"]
            slugs = [b["slug"] for b in batch]
            self.assertEqual(slugs[0], "umamusume")
            self.assertIn("jp_blocked_tag", slugs)
            self.assertEqual(slugs.index("jp_blocked_tag") < slugs.index("normal_tag"), True)

            res = state.ingest_batch(
                {
                    "completed": [
                        {
                            "slug": "jp_blocked_tag",
                            "pages": 1,
                            "items": [
                                {
                                    "id": "77001",
                                    "prompts": "jp shrine maidens",
                                    "tacks": [{"id": "3003", "codeName": "jp_blocked_tag"}],
                                    "media": {"publicUrl": "https://images-ng.pixai.art/images/orig/77001"},
                                }
                            ],
                        }
                    ]
                }
            )
            self.assertTrue(res["ok"])
            self.assertEqual(res["session_recovered_from_skipped"], 1)
            self.assertEqual(res["total_media"], 1)
            flushed = state.flush()
            self.assertEqual(len(flushed["flushed_shards"]), 1)
            records = _decode_jsonb_shard(Path(flushed["flushed_shards"][0]).read_bytes())
            self.assertEqual(records[0]["id"], "77001")
            self.assertEqual(records[0]["retrieval_tags"], ["jp_blocked_tag"])


if __name__ == "__main__":
    unittest.main()
