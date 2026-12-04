# SPDX-License-Identifier: MIT OR Apache-2.0
"""The tone-24 frame's echo reading at low SNR, frame by frame (the start review, Gate 0).

    PYTHONHASHSEED=0 python low_snr.py PATHS SNRS FRAMES OUT.csv
    PYTHONHASHSEED=0 python low_snr.py awgn,moderate,poor,nvis,good,3@1,5@1,7@1 \
        -15,-12,-9,-6,-3,0 48 echo_low.csv

Each frame goes through its own fade as in ``tools/bench_echo.py``'s ``run`` (whose paths it
takes), and the tone receiver's ``echo`` (``tone.echo_share``) is written with whether the frame
decoded. ``bench/baselines/echo.csv`` has the percentiles at 10 and 20 dB only.
"""

from __future__ import annotations

import csv
import sys
import time
from pathlib import Path

import numpy as np

REPO = Path(__file__).resolve().parents[4]
sys.path.insert(0, str(REPO / "tools"))
sys.path.insert(0, str(REPO / "model"))

import bench_echo as B  # noqa: E402
from aether_model.channel import make_channel  # noqa: E402
from aether_model.phy import tone as T  # noqa: E402


def frames(path: str, snr: float, n: int, seed: int) -> list[tuple[float | None, bool]]:
    air = B.AIRS[2300]
    kind = air.ladder[0].tone
    det = T.ToneDetector((air.tone_control, *air.tone_data))
    rng = np.random.default_rng(seed)
    out: list[tuple[float | None, bool]] = []
    for _ in range(n):
        payload = rng.integers(0, 256, air.ladder[0].payload_bytes, dtype=np.uint8).tobytes()
        x = T.burst(kind, payload, 0)
        lead = int(rng.integers(1500, 2500))
        buf = np.concatenate((np.zeros(lead, complex), x, np.zeros(2500, complex)))
        ch = make_channel(
            B.profile(path),
            snr_db=snr,
            fs=air.params.fs_baseband,
            seed=int(rng.integers(0, 2**31)),
            signal_power=1.0,
            cfo_hz=float(rng.uniform(-50, 50)),
        )
        y = ch.process(buf)
        found = [s for s in det.detect(y, max_frames=2) if s.kind == kind]
        if not found:
            out.append((None, False))
            continue
        s = found[0]
        frame = T.demodulate(y, kind, s.rv, s.start, s.cfo_hz, middle=s.middle)
        got, _ = frame.decode()
        out.append((frame.echo, got == payload))
    return out


def main() -> None:
    paths = sys.argv[1].split(",")
    snrs = [float(s) for s in sys.argv[2].split(",")]
    n, dest = int(sys.argv[3]), Path(sys.argv[4])
    new = not dest.exists()
    with dest.open("a", newline="", encoding="utf-8") as fh:
        w = csv.writer(fh, lineterminator="\n")
        if new:
            w.writerow(["path", "snr", "i", "echo", "snr_read", "decoded"])
        for p in paths:
            for snr in snrs:
                t = time.time()
                rows = frames(p, snr, n, abs(hash((p, snr))) % 2**31)
                for i, (e, d) in enumerate(rows):
                    w.writerow([p, snr, i, "" if e is None else f"{e:.6f}", "", int(d)])
                fh.flush()
                es = [e for e, _ in rows if e is not None]
                p50 = round(float(np.median(es)), 5) if es else None
                print(p, snr, f"{len(es)}/{n}", "p50", p50, f"{time.time() - t:.0f}s", flush=True)


if __name__ == "__main__":
    main()
