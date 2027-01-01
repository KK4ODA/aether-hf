# SPDX-License-Identifier: MIT OR Apache-2.0
"""Calibrate the software IONOS channel for ARSFI's Appendix A screen (A2).

    python bench/arsfi/calibrate.py [--out bench/arsfi/calibration.json]

Two numbers the screen's noise is set from, measured through the helper itself
(``bench/arsfi/ionos-stream``) and A2's 300–3300 Hz band-pass:

* each channel's mean gain on a signal shaped like Aether's 2300 Hz air (Gaussian noise in
  350–2650 Hz), averaged over an ensemble of seeds and minutes, noise off: IONOS's multipath
  channels run about 1 dB above WGN on average (the port's own note), and A2 measures the
  signal with its fading;
* the share of the firmware's 3 kHz noise that the band-pass keeps.

The screen sets each trial's noise to (the sender's mean square × the channel's gain) less the
S:N wanted, and then measures what each receiver met; this file records the starting point.
"""

from __future__ import annotations

import argparse
import json
import subprocess
import sys
from pathlib import Path

import numpy as np
from scipy.signal import butter, sosfilt

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.path.insert(0, str(ROOT / "tools"))

from channel_server import ARSFI_PASSBAND_HZ, IONOS_DELAY, IONOS_STREAM, TICK  # noqa: E402

RATE = 48_000


def through(mode: str, seed: int, x: np.ndarray, noise: float | None) -> tuple[np.ndarray, ...]:
    """``x`` through the helper; the faded signal and the noise, each band-passed."""
    n = len(x) - len(x) % TICK
    args = [str(IONOS_STREAM), "--mode", mode, "--seed", str(seed), "--block", str(TICK)]
    if noise is not None:
        args += ["--noise", repr(noise)]
    out = subprocess.run(
        args, input=x[:n].astype("<f4").tobytes(), capture_output=True, check=True
    ).stdout
    y = np.frombuffer(out, dtype="<f4").reshape(-1, 2, TICK).astype(np.float64)
    band = butter(8, list(ARSFI_PASSBAND_HZ), btype="bandpass", fs=RATE, output="sos")
    sig = sosfilt(band, y[:, 0].ravel())[IONOS_DELAY:]
    noi = sosfilt(band, y[:, 1].ravel())[IONOS_DELAY:]
    return sig, noi


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--out", type=Path, default=HERE / "calibration.json")
    ap.add_argument("--seeds", type=int, default=24)
    ap.add_argument("--seconds", type=float, default=120.0)
    args = ap.parse_args()
    rng = np.random.default_rng(20261222)
    shape = butter(8, [350.0, 2650.0], btype="bandpass", fs=RATE, output="sos")
    n = int(args.seconds * RATE)
    result: dict[str, object] = {
        "helper": "bench/arsfi/ionos-stream",
        "ion_hf_commit": "f063c1b64881f3649b461c533176a9c30ed0794e",
        "passband_hz": list(ARSFI_PASSBAND_HZ),
        "seeds": args.seeds,
        "seconds_each": args.seconds,
    }
    gains: dict[str, dict[str, float]] = {}
    for mode in ("WGN", "MPG", "MPP", "MPM"):  # MPM last: the draws of the first three stay
        ratios = []
        for seed in range(1, args.seeds + 1):
            x = sosfilt(shape, rng.standard_normal(n))
            x *= 0.1 / np.sqrt(np.mean(x**2))
            sig, _ = through(mode, seed, x, None)
            ratios.append(float(np.mean(sig[RATE:] ** 2) / np.mean(x[RATE:] ** 2)))
            if mode == "WGN":
                break
        r = np.array(ratios)
        gains[mode] = {
            "gain_db": round(10 * np.log10(r.mean()), 3),
            "spread_db": round(10 * np.log10(r.max() / r.min()), 2) if len(r) > 1 else 0.0,
        }
        print(mode, gains[mode], flush=True)
    result["gain"] = gains
    sig, noi = through("WGN", 1, np.zeros(60 * RATE), 1.0e-4)
    share = float(np.mean(noi[RATE:] ** 2) / 1.0e-4)
    result["noise_in_band"] = round(share, 4)
    print("noise in band", share)
    args.out.write_text(json.dumps(result, indent=1) + "\n", encoding="utf-8")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
