# [LAYER: UI]
"""Unit and regression tests for the hardened `autoroll.wave` runner, resource guards,
OS lock metadata preservation, doctor/repair workflow, and Mage crawler checkpoints."""

import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parent.parent
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from autoroll.wave.resources import (
    GIB,
    ResourceBudget,
    ResourceSnapshot,
    SubprocessMemoryLimitError,
    evaluate_resource_guard,
    run_subprocess_guarded,
)
from autoroll.wave.runner import (
    retry_failed_accounts,
    run_doctor,
    run_single_wave,
    run_subprocess_bounded,
)
from autoroll.wave.storage import (
    WaveLock,
    WaveLockError,
    inspect_wave_lock,
    load_state,
    save_state,
)


class TestWaveHardening(unittest.TestCase):
    def test_wave_lock_prevents_concurrent_access_and_preserves_holder_metadata(self):
        with tempfile.TemporaryDirectory() as tmp:
            lock_path = Path(tmp) / ".wave.lock"
            with WaveLock(lock_path, label="owner_test"):
                info_before = inspect_wave_lock(lock_path)
                self.assertTrue(info_before["locked"])
                self.assertEqual(info_before["holder"]["pid"], os.getpid())

                with self.assertRaises(WaveLockError) as ctx:
                    with WaveLock(lock_path, label="contender"):
                        pass
                # Contender must NOT truncate active holder metadata
                self.assertIsNotNone(ctx.exception.holder)
                self.assertEqual(ctx.exception.holder["pid"], os.getpid())
                info_after = inspect_wave_lock(lock_path)
                self.assertTrue(info_after["locked"])
                self.assertEqual(info_after["holder"]["label"], "owner_test")

            self.assertFalse(inspect_wave_lock(lock_path)["locked"])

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
                [sys.executable, "-c", "import time; time.sleep(5)"],
                cwd=ROOT,
                timeout_secs=1,
            )
        self.assertIn("timed out", str(ctx.exception))

    def test_guarded_subprocess_caps_output_and_enforces_rss_watchdog(self):
        res = run_subprocess_guarded(
            [sys.executable, "-c", "print('A' * 50000)"],
            cwd=ROOT,
            timeout_secs=5,
            max_capture_bytes=2048,
        )
        self.assertEqual(res.returncode, 0)
        self.assertTrue(res.truncated_output)
        self.assertLessEqual(len(res.stdout), 2048)

        # Allocate ~64 MiB while RSS watchdog cap is 16 MiB
        with self.assertRaises(SubprocessMemoryLimitError):
            run_subprocess_guarded(
                [
                    sys.executable,
                    "-c",
                    "import time; buf = bytearray(64 * 1024 * 1024); buf[:] = b'x' * len(buf); time.sleep(5)",
                ],
                cwd=ROOT,
                timeout_secs=10,
                max_rss_mb=16,
                poll_interval=0.05,
            )

    def test_resource_guard_halts_on_low_disk_and_degrades_on_pressure(self):
        low_disk = ResourceSnapshot(
            disk_path="/tmp",
            disk_total_bytes=100 * GIB,
            disk_free_bytes=int(0.5 * GIB),
            disk_used_pct=99.5,
            mem_total_bytes=16 * GIB,
            mem_available_bytes=6 * GIB,
            mem_pressure_level=1,
        )
        dec_low = evaluate_resource_guard(Path("/tmp"), budget=ResourceBudget(), snapshot=low_disk)
        self.assertFalse(dec_low.ok)
        self.assertTrue(any("free disk" in r for r in dec_low.reasons))

        warn_mem = ResourceSnapshot(
            disk_path="/tmp",
            disk_total_bytes=100 * GIB,
            disk_free_bytes=50 * GIB,
            disk_used_pct=50.0,
            mem_total_bytes=16 * GIB,
            mem_available_bytes=3 * GIB,
            mem_pressure_level=2,
        )
        dec_warn = evaluate_resource_guard(Path("/tmp"), budget=ResourceBudget(), snapshot=warn_mem)
        self.assertTrue(dec_warn.ok)
        self.assertTrue(dec_warn.degraded)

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
            fake_proc = mock.Mock(returncode=0, stdout=fake_backup_stdout, stderr="", peak_rss_mb=42.0)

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
                    resource_budget=ResourceBudget(min_free_disk_gb=0.0, max_disk_used_pct=100.0, min_avail_mem_gb=0.0),
                )
                # Only lookup-backup-shards --no-compact should be called (no crawl, no ingest).
                self.assertEqual(m_run.call_count, 1)
                called_cmd = m_run.call_args[0][0]
                self.assertIn("lookup-backup-shards", called_cmd)
                self.assertIn("--no-compact", called_cmd)
                self.assertEqual(summary["accounts_completed"], 1)
                self.assertEqual(summary["compression_ratio"], 3.5)

    def test_skip_empty_backup_avoids_redundant_r2_export(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "autoroll").mkdir(parents=True)
            save_state(
                root / "autoroll" / "state.json",
                {
                    "active_phase": 11,
                    "accounts": [
                        {
                            "username": "EmptyUser",
                            "uid": "uid000",
                            "status": "ingested",
                            "posts_crawled": 0,
                            "media_recovered": 0,
                            "shards_written": 0,
                        }
                    ],
                },
            )
            with mock.patch("autoroll.wave.runner.run_subprocess_bounded") as m_run:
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
                    resource_budget=ResourceBudget(min_free_disk_gb=0.0, max_disk_used_pct=100.0, min_avail_mem_gb=0.0),
                )
                self.assertEqual(m_run.call_count, 0)
                self.assertTrue(summary["backup_skipped"])
                self.assertEqual(summary["accounts_completed"], 1)

    def test_doctor_detects_and_repairs_orphan_temps_and_stuck_accounts(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "autoroll").mkdir(parents=True)
            (root / ".dreambees-local" / "d1").mkdir(parents=True)
            save_state(
                root / "autoroll" / "state.json",
                {
                    "active_phase": 3,
                    "accounts": [
                        {"username": "StuckUser", "uid": "u1", "status": "crawling"},
                        {"username": "FailedUser", "uid": "u2", "status": "failed", "attempts": 3},
                    ],
                },
            )
            orphan = root / "autoroll" / ".state.json.tmp.9999"
            orphan.write_text("partial", encoding="utf-8")

            report = run_doctor(root=root, bin_path=root / "missing-bin", repair=False)
            self.assertFalse(report["healthy"])
            self.assertTrue(any("orphan temp" in i for i in report["issues"]))
            self.assertTrue(any("interrupted account" in i for i in report["issues"]))

            repaired = run_doctor(root=root, bin_path=root / "missing-bin", repair=True)
            self.assertFalse(orphan.exists())
            self.assertTrue(any("re-queued 1 interrupted" in a for a in repaired["actions_taken"]))
            state_after = load_state(root / "autoroll" / "state.json")
            self.assertEqual(state_after["accounts"][0]["status"], "pending")

            retried = retry_failed_accounts(root=root)
            self.assertEqual(retried["requeued_count"], 1)
            self.assertEqual(retried["requeued_accounts"], ["FailedUser"])

    def test_crawl_mage_completed_checkpoint_no_name_error(self):
        with tempfile.TemporaryDirectory() as tmp:
            out_dir = Path(tmp) / "acct"
            out_dir.mkdir(parents=True)
            (out_dir / "checkpoint.json").write_text(
                json.dumps(
                    {
                        "username": "DoneUser",
                        "uid": "u999",
                        "next_offset": 40,
                        "next_shard_idx": 1,
                        "total_posts": 10,
                        "total_media": 12,
                        "completed": True,
                    }
                ),
                encoding="utf-8",
            )
            proc = subprocess.run(
                [
                    sys.executable,
                    str(ROOT / "bin" / "crawl-mage-jsonb.py"),
                    "--username",
                    "DoneUser",
                    "--uid",
                    "u999",
                    "--out-dir",
                    str(out_dir),
                ],
                cwd=ROOT,
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(proc.returncode, 0, msg=proc.stderr)
            payload = json.loads(proc.stdout)
            self.assertTrue(payload["completed"])
            self.assertEqual(payload["skipped_duplicates"], 0)

    def test_cli_status_resolves_repo_root(self):
        proc = subprocess.run(
            [sys.executable, str(ROOT / "autoroll" / "run_wave.py"), "status"],
            cwd=ROOT,
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(proc.returncode, 0, msg=proc.stderr)
        payload = json.loads(proc.stdout)
        self.assertTrue(payload["state"]["present"])
        self.assertTrue(payload["state"]["valid"])


if __name__ == "__main__":
    unittest.main()
