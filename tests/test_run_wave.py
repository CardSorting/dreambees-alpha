"""Unit tests for the modular hardened autoroll.wave package."""

import json
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parent.parent
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from autoroll.wave.runner import run_single_wave, run_subprocess_bounded
from autoroll.wave.storage import WaveLock, load_state, save_state


class TestWaveHardening(unittest.TestCase):
    def test_wave_lock_prevents_concurrent_access(self):
        with tempfile.TemporaryDirectory() as tmp:
            lock_path = Path(tmp) / ".wave.lock"
            with WaveLock(lock_path):
                with self.assertRaises(BlockingIOError):
                    with WaveLock(lock_path):
                        pass

    def test_atomic_save_and_bak_recovery(self):
        with tempfile.TemporaryDirectory() as tmp:
            state_path = Path(tmp) / "state.json"
            save_state(state_path, {"active_phase": 7, "accounts": []})
            save_state(state_path, {"active_phase": 8, "accounts": []})
            # Corrupt primary state.json and verify fallback to state.json.bak (phase 7)
            state_path.write_text("{corrupt-json", encoding="utf-8")
            recovered = load_state(state_path)
            self.assertEqual(recovered["active_phase"], 7)

    def test_bounded_subprocess_timeout(self):
        with self.assertRaises(RuntimeError) as ctx:
            run_subprocess_bounded(
                [sys.executable, "-c", "import time; time.sleep(2)"],
                cwd=ROOT,
                timeout_secs=1,
            )
        self.assertIn("timed out", str(ctx.exception))

    def test_stage_resume_skips_crawl_and_ingest_for_ingested_accounts(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "autoroll").mkdir(parents=True)
            state_path = root / "autoroll" / "state.json"
            save_state(
                state_path,
                {
                    "active_phase": 10,
                    "accounts": [
                        {
                            "username": "ResumeUser",
                            "uid": "uid123",
                            "status": "ingested",
                            "posts_crawled": 5,
                            "media_recovered": 5,
                            "shards_written": 1,
                        }
                    ],
                },
            )

            fake_backup_stdout = json.dumps(
                {
                    "shard_count": 256,
                    "total_records": 5,
                    "total_bytes": 1000,
                    "total_raw_bytes": 3500,
                }
            )
            fake_proc = mock.Mock(returncode=0, stdout=fake_backup_stdout, stderr="")

            with mock.patch("autoroll.wave.runner.run_subprocess_bounded", return_value=fake_proc) as m_run:
                summary = run_single_wave(
                    root=root,
                    bin_path=Path("/bin/echo"),
                    wave_size=10,
                    workers=2,
                    max_retries=3,
                    crawl_timeout=10,
                    ingest_timeout=10,
                    backup_timeout=10,
                    compact_d1=False,
                )
                # Only lookup-backup-shards --no-compact should be called (no crawl, no ingest).
                self.assertEqual(m_run.call_count, 1)
                called_cmd = m_run.call_args[0][0]
                self.assertIn("lookup-backup-shards", called_cmd)
                self.assertIn("--no-compact", called_cmd)
                self.assertEqual(summary["accounts_completed"], 1)
                self.assertEqual(summary["compression_ratio"], 3.5)


if __name__ == "__main__":
    unittest.main()
