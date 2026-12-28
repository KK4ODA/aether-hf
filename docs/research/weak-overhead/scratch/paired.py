# SPDX-License-Identifier: MIT OR Apache-2.0
"""Study 2: today's frames through the arms' receivers on W0's own coarse seeds (02-overhead.md §4a).

    python -I paired.py POINTS.json OUT.jsonl [--jobs 4]

The same seed gives the same payloads, channel and noise, so a difference from W0's coarse row is
the receiver's alone."""

from __future__ import annotations

import json
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import coarse  # noqa: E402


def main() -> None:
    pts = json.loads(Path(sys.argv[1]).read_text())
    out = Path(sys.argv[2])
    jobs = int(sys.argv[sys.argv.index("--jobs") + 1]) if "--jobs" in sys.argv else 4
    done = set()
    if out.exists():
        done = {tuple(json.loads(x)["point"]) for x in out.read_text().splitlines()
                if "error" not in json.loads(x)}
    todo = [p for p in pts if coarse.key(p) not in done]
    print(f"{len(todo)} points to run", flush=True)
    with ThreadPoolExecutor(jobs) as pool, out.open("a") as f:
        for row in pool.map(coarse.one, todo):
            f.write(json.dumps(row) + "\n")
            f.flush()


if __name__ == "__main__":
    main()
