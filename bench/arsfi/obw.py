"""The 99 % occupied bandwidth of everything Aether keys, for ARSFI's Section 4 (Part A).

ARSFI's standard asks the developer to "report measured 99% occupied bandwidth and test
conditions for each proposed bandwidth and the widest transmit state", against "a proposed
2.4 kHz occupied-bandwidth ceiling for the qualification configuration". The qualification
configuration is the 2300 Hz air, so the pass line here is: every transmit state of the
2300 Hz air at 2,400 Hz or less. The 500 Hz air is reported with no line of ARSFI's.

The measure is the ITU's (Radio Regulations 1.153) and 47 CFR 2.202(a)'s: the band outside
which 0.5 % of the total mean power lies on each side. It is not the FCC's 26 dB bandwidth
that ``tools/make_occupancy.py`` writes for the regulatory gate.

What is measured, at the modem's audio output (48 kHz, the daemon's transmit chain
``BasebandToAudio``, which the port is held to bit for bit by the vector files):

* every rung of both airs, eight frames of random payload a rung, RV 0 to 3 in turn;
* both control frames (the ordinary one and the tone floor's), which also carry the data
  identifier (an identification frame is a control frame, ADR-0127);
* the Morse identifier (``KK4ODA`` at 20 wpm, the US cap, 1500 Hz) and the tuner tone (10 s),
  rendered as ``core/aetherd/src/cwid.rs`` renders them: a sine gated by a 5 ms raised cosine.

A beacon is a rung-0 frame (tone-24) and is counted there. Each frame is keyed on its own,
with 0.25 s of silence either side, so the burst's start and end count as a transmission's
do. The spectrum is Welch's, Hann window, 8192 points (5.86 Hz), and the edges are read off
its cumulative power.

Run it against the build under test by putting that tree's model first on the path::

    git worktree add /tmp/aether-b26 v0.3.0-beta.26
    PYTHONPATH=/tmp/aether-b26/model python bench/arsfi/obw.py --out obw-beta26.json

The output names the model it imported, so a result says which build made it.
"""

from __future__ import annotations

import argparse
import json
import subprocess
from pathlib import Path
from typing import Any

import numpy as np
from scipy import signal

import aether_model
from aether_model.phy.passband import BasebandToAudio
from aether_model.phy.pipeline import Modem
from aether_model.waveform import NARROW_500, WIDE_2300, WaveformParams

FS = 48_000
NPERSEG = 8192
FRAMES = 8
GAP_S = 0.25
"""Silence either side of each frame: each is keyed alone, so its edges count."""
OUTSIDE = 0.005
"""Each side's share of the power outside the band (99 % in all)."""
CEILING_HZ = 2400.0
"""ARSFI's proposed ceiling for the qualification configuration (2300 Hz)."""

MORSE = {
    "A": ".-", "D": "-..", "K": "-.-", "O": "---", "T": "-", "4": "....-",
}  # fmt: skip
"""Only the characters this measurement sends."""
EDGE_S = 0.005
"""``cwid.rs``'s rise and fall."""
TONE_HZ = 1500.0


def edges(audio: np.ndarray) -> dict[str, float]:
    """The 99 % band of ``audio``: lower and upper edge in audio hertz, and its width."""
    f, p = signal.welch(audio, fs=FS, nperseg=NPERSEG, window="hann", scaling="density")
    c = np.cumsum(p) / float(p.sum())
    lo = float(f[np.searchsorted(c, OUTSIDE)])
    hi = float(f[np.searchsorted(c, 1 - OUTSIDE)])
    return {"lower_hz": round(lo, 1), "upper_hz": round(hi, 1), "width_hz": round(hi - lo, 1)}


def keyed(bursts: list[np.ndarray], params: WaveformParams) -> np.ndarray:
    """Each burst through the transmit chain, alone, with silence either side."""
    gap = np.zeros(int(GAP_S * FS))
    parts = []
    for b in bursts:
        tx = BasebandToAudio(params)
        flush = np.zeros(4096, complex)
        parts += [gap, tx.process(b), tx.process(flush), gap]
    return np.concatenate(parts)


def tone(seconds: float, start: int) -> np.ndarray:
    """One Morse element as ``cwid.rs`` renders it."""
    count = round(seconds * FS)
    edge = max(min(round(EDGE_S * FS), count // 2), 1)
    index = np.arange(count)
    env = np.ones(count)
    env[:edge] = 0.5 * (1 - np.cos(np.pi * index[:edge] / edge))
    back = count - 1 - index[count - edge :]
    env[count - edge :] = 0.5 * (1 - np.cos(np.pi * back / edge))
    return env * np.sin(2 * np.pi * TONE_HZ * (start + index) / FS)


def morse(text: str, wpm: float) -> np.ndarray:
    """``text`` in Morse at ``wpm`` by the PARIS standard, as ``cwid.rs`` keys it."""
    dit = 1.2 / wpm
    out: list[np.ndarray] = []
    length = 0
    for i, ch in enumerate(text):
        if i:
            out.append(np.zeros(round(3 * dit * FS)))
            length += len(out[-1])
        for j, el in enumerate(MORSE[ch]):
            if j:
                out.append(np.zeros(round(dit * FS)))
                length += len(out[-1])
            out.append(tone(dit if el == "." else 3 * dit, length))
            length += len(out[-1])
    gap = np.zeros(int(GAP_S * FS))
    return np.concatenate([gap, *out, gap])


def air(params: WaveformParams, seed: int) -> dict[str, Any]:
    rng = np.random.default_rng(seed)
    modem = Modem(params, blank_impulses=False)

    def payload(n: int) -> bytes:
        return rng.integers(0, 256, n, dtype=np.uint8).tobytes()

    states = []
    for index, rung in enumerate(modem.air.ladder):
        size = modem.rung_payload_bytes(index)
        bursts = [modem.rung_burst(payload(size), index, rv % 4) for rv in range(FRAMES)]
        states.append(
            {
                "state": f"rung {index}",
                "name": rung.name,
                "family": "tone" if rung.tone is not None else "ofdm",
                **edges(keyed(bursts, params)),
            }
        )
    for family, floor in (("ordinary", False), ("floor", True)):
        bursts = [modem.control_burst(payload(7), 0, floor) for _ in range(FRAMES)]
        states.append(
            {
                "state": f"control, {family}",
                "name": "control frame (also the data identifier)",
                "family": "tone" if floor else "ofdm",
                **edges(keyed(bursts, params)),
            }
        )
    states.append(
        {
            "state": "Morse identifier",
            "name": "KK4ODA at 20 wpm",
            "family": "cw",
            **edges(morse("KK4ODA", 20.0)),
        }
    )
    states.append(
        {
            "state": "tuner tone",
            "name": "10 s at 1500 Hz",
            "family": "cw",
            **edges(morse("T", 1.2 / (10.0 / 3.0))),
        }
    )
    widest = max(states, key=lambda s: s["width_hz"])
    return {
        "centre_hz": params.centre_hz,
        "states": states,
        "widest": {"state": widest["state"], "width_hz": widest["width_hz"]},
    }


def describe(path: Path) -> str:
    try:
        out = subprocess.run(
            ["git", "-C", str(path), "describe", "--tags", "--always"],
            capture_output=True,
            text=True,
            check=True,
        )
        return out.stdout.strip()
    except (OSError, subprocess.CalledProcessError):
        return "unknown"


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    model = Path(aether_model.__file__).resolve().parent
    result = {
        "generator": "bench/arsfi/obw.py",
        "model": str(model),
        "build": describe(model),
        "definition": "99 % occupied bandwidth, 0.5 % of the power outside each edge",
        "resolution_hz": FS / NPERSEG,
        "frames_per_state": FRAMES,
        "gap_s": GAP_S,
        "ceiling_hz": CEILING_HZ,
        "airs": {"2300": air(WIDE_2300, 1), "500": air(NARROW_500, 2)},
    }
    wide = result["airs"]["2300"]["states"]
    over = [s["state"] for s in wide if s["width_hz"] > CEILING_HZ]
    result["verdict"] = "pass" if not over else f"fail: {', '.join(over)}"
    args.out.write_text(json.dumps(result, indent=1) + "\n", encoding="utf-8", newline="\n")
    print(f"model {model} ({result['build']})")
    for bw, a in result["airs"].items():
        print(f"{bw} Hz air, widest: {a['widest']['state']} {a['widest']['width_hz']} Hz")
        for s in a["states"]:
            print(
                f"  {s['state']:<20} {s['name']:<28} {s['lower_hz']:7.1f} "
                f"{s['upper_hz']:7.1f} {s['width_hz']:7.1f}"
            )
    print(f"verdict (2300 Hz at or under {CEILING_HZ:.0f} Hz): {result['verdict']}")


if __name__ == "__main__":
    main()
