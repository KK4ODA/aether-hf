# SPDX-License-Identifier: MIT OR Apache-2.0
"""Put the operator's manual and the licences where every build carries them.

    python tools/stage_docs.py [--no-manual]

Writes `app/ui/docs/`: `manual.pdf` (`tools/manual/build.py pdf`), `LICENSE-MIT.txt` and
`LICENSE-APACHE.txt` (the repository's), and `THIRD-PARTY-LICENSES.txt`
(`tools/third_party_licenses.py`). The panel's folder is what the desktop installers bundle
and the gateway tarballs copy, and the daemon serves it, so the panel opens these at `/docs/`
and the desktop shell's Help menu opens the manual from the installed files: no Internet
needed. The folder is not in git. The release builds it once (its `docs` job, on Linux, where
the schematics' font is installed) and every build job takes it from there.

A manual that does not build is reported and left out, as the release page has always done: the
licences are not optional, and a failure there stops the run. `--no-manual` skips the manual
(a checkout without Chrome).
"""

from __future__ import annotations

import argparse
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
DOCS = ROOT / "app" / "ui" / "docs"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--no-manual", action="store_true", help="leave the manual out")
    args = parser.parse_args()

    if DOCS.exists():
        shutil.rmtree(DOCS)
    DOCS.mkdir(parents=True)
    for name in ("LICENSE-MIT", "LICENSE-APACHE"):
        shutil.copyfile(ROOT / name, DOCS / f"{name}.txt")
    subprocess.run(
        [
            sys.executable,
            str(ROOT / "tools" / "third_party_licenses.py"),
            str(DOCS / "THIRD-PARTY-LICENSES.txt"),
        ],
        check=True,
    )
    if not args.no_manual:
        built = subprocess.run(
            [
                sys.executable,
                str(ROOT / "tools" / "manual" / "build.py"),
                "pdf",
                str(DOCS / "manual.pdf"),
            ]
        )
        if built.returncode != 0:
            print("the manual did not build: these files go without it", file=sys.stderr)
    for path in sorted(DOCS.iterdir()):
        print(f"{path.relative_to(ROOT).as_posix()}: {path.stat().st_size:,} bytes")
    return 0


if __name__ == "__main__":
    sys.exit(main())
