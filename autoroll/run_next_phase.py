#!/usr/bin/env python3
# [LAYER: UI]
"""Single-phase compatibility wrapper delegating to the hardened `autoroll.wave` runner.

Preserves single-account phase execution while gaining OS-level `.wave.lock` mutual exclusion,
host RAM/disk resource guards, process-group RSS watchdogs, atomic state persistence, and
release-binary streaming ingestion/compaction.
"""

import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from autoroll.wave.runner import main as run_wave_main


def main() -> None:
    # Delegate single-account phase with auto-discover and end-of-phase compaction.
    run_wave_main(
        [
            "run",
            "--wave-size",
            "1",
            "--workers",
            "1",
            "--max-waves",
            "1",
            "--compact-every",
            "1",
            "--auto-discover",
            *sys.argv[1:],
        ]
    )


if __name__ == "__main__":
    main()
