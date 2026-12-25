"""The 99 % occupied bandwidth at the radio's RF output, for ARSFI's Section 4 (Part B).

Part A (``obw.py``) measured the modem's audio. Part B measures what the transmitter makes
of it: a radio keyed into a dummy load, heard by a second receiver, the receiver's audio
recorded and measured here. The pass line is Part A's: every 2300 Hz transmit state at
2,400 Hz or less, by the ITU's measure (0.5 % of the power outside each edge).

Two steps, the procedure in ``OBW-PART-B.md``:

``make`` writes the sequence to play into the transmitter (48 kHz, 16-bit mono WAV): 5 s of
silence, a 1 s marker tone at 1000 Hz, 2 s of silence, then for each OFDM rung of the
2300 Hz air (rungs 6 to 25, the widest state at 2,261.7 Hz in Part A) a burst of four frames
of random payload followed by 1 s of silence, then the tone floor's fastest kind (rung 5)
the same way. The OFDM frames sit at -16 dBFS RMS. ``--layout`` writes where each part
starts, which ``measure`` reads.

``measure`` reads the receiver's recording. The noise reference is the receiver's own noise
with the transmitter unkeyed: the recording starts before the key, and the stretch before
the marker (less a second either side) is taken. The marker's onset places the layout; each
burst's power spectrum (Welch, Hann, 8192 points) has the noise spectrum taken off, and its
edges are read off the cumulative power. The transmitter's own noise and distortion while
keyed belong to its emission and stay in. A burst whose in-band signal-to-noise ratio is
under 30 dB, or whose edge lies where the receiver's own filter has cut the noise by 6 dB,
is flagged: the receiver, not the transmitter, would then set the width.

Run it with the submitted build's model first on the path::

    git worktree add /tmp/aether-b26 v0.3.0-beta.26
    PYTHONPATH=/tmp/aether-b26/model python bench/arsfi/obw_rf.py make --out obw-rf.wav
    python bench/arsfi/obw_rf.py measure rec.wav --layout obw-rf.json --out obw-rf-beta26.json
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path
from typing import Any

import numpy as np
from scipy import ndimage, signal
from scipy.io import wavfile

import aether_model
from aether_model.phy.passband import BasebandToAudio
from aether_model.phy.pipeline import Modem
from aether_model.waveform import WIDE_2300

FS = 48_000
NPERSEG = 8192
OUTSIDE = 0.005
CEILING_HZ = 2400.0
LEAD_S = 5.0
MARKER_S = 1.0
MARKER_HZ = 1000.0
AFTER_MARKER_S = 2.0
GAP_S = 1.0
FRAMES = 4
LEVEL_DBFS = -16.0
"""The OFDM frames' RMS: their peaks stay under full scale."""
MIN_SNR_DB = 30.0
FILTER_DROP_DB = 6.0
"""Where the receiver's passband is said to end, for the report."""
FLAT_DB = 1.0
"""The receiver's noise must stay within this of its in-band median from 100 Hz below a
burst's lower edge to 100 Hz above its upper one, or the receiver's filter may be what
sets the width."""
EDGE_GUARD_HZ = 100.0


def make(out: Path) -> None:
    rng = np.random.default_rng(7)
    modem = Modem(WIDE_2300, blank_impulses=False)
    rungs = [i for i, r in enumerate(modem.air.ladder) if r.tone is None]
    rungs.append(max(i for i, r in enumerate(modem.air.ladder) if r.tone is not None))
    bursts = []
    for index in rungs:
        size = modem.rung_payload_bytes(index)
        tx = BasebandToAudio(WIDE_2300)
        frames = [
            modem.rung_burst(rng.integers(0, 256, size, dtype=np.uint8).tobytes(), index, 0)
            for _ in range(FRAMES)
        ]
        tail = tx.process(np.zeros(4096, complex))
        audio = np.concatenate([tx.process(f) for f in frames] + [tail])
        bursts.append((index, modem.air.ladder[index].name, audio))
    ofdm_rms = np.sqrt(np.mean(np.concatenate([a for i, _, a in bursts[:-1]]) ** 2))
    gain = 10 ** (LEVEL_DBFS / 20) / ofdm_rms
    t = np.arange(round(MARKER_S * FS)) / FS
    ramp = np.minimum(1.0, np.minimum(t, MARKER_S - t) / 0.005)
    marker = 10 ** (LEVEL_DBFS / 20) * np.sqrt(2) * ramp * np.sin(2 * np.pi * MARKER_HZ * t)
    parts = [np.zeros(round(LEAD_S * FS)), marker, np.zeros(round(AFTER_MARKER_S * FS))]
    layout = []
    at = sum(len(p) for p in parts)
    for index, name, audio in bursts:
        scaled = gain * audio
        layout.append({"rung": index, "name": name, "start": at, "length": len(scaled)})
        parts += [scaled, np.zeros(round(GAP_S * FS))]
        at += len(scaled) + round(GAP_S * FS)
    whole = np.concatenate(parts)
    peak = float(np.max(np.abs(whole)))
    if peak >= 1.0:
        raise SystemExit(f"peak {peak:.3f} reaches full scale: lower LEVEL_DBFS")
    wavfile.write(out, FS, np.round(whole * 32767).astype(np.int16))
    meta = {
        "generator": "bench/arsfi/obw_rf.py make",
        "model": str(Path(aether_model.__file__).resolve().parent),
        "fs": FS,
        "marker_start": round(LEAD_S * FS),
        "seconds": round(len(whole) / FS, 1),
        "peak_dbfs": round(20 * np.log10(peak), 1),
        "bursts": layout,
    }
    out.with_suffix(".json").write_text(json.dumps(meta, indent=1) + "\n", encoding="utf-8")
    print(f"{out}: {meta['seconds']} s, peak {meta['peak_dbfs']} dBFS, {len(layout)} bursts")


def psd(x: np.ndarray) -> tuple[np.ndarray, np.ndarray]:
    return signal.welch(x, fs=FS, nperseg=NPERSEG, window="hann", scaling="density")


def onset(x: np.ndarray, start: int) -> int:
    """Where the marker tone begins, searching from ``start``: the first 10 ms block whose
    power at 1000 Hz stands 20 dB over the first two seconds' (the receiver's noise) and
    holds over half the block's power. The second test keeps an OFDM burst, which has
    energy at 1000 Hz too but spread over the band, from passing for the marker."""
    block = FS // 100
    n = (len(x) - start) // block
    t = np.arange(block) / FS
    ref = np.exp(-2j * np.pi * MARKER_HZ * t)
    blocks = [x[start + k * block : start + (k + 1) * block] for k in range(n)]
    tone = np.array([abs(np.dot(b, ref)) ** 2 * 2 / block for b in blocks])
    total = np.array([float(np.dot(b, b)) for b in blocks]) + 1e-30
    floor = np.median(tone[:200]) + 1e-30
    hits = np.flatnonzero((tone > floor * 100) & (tone > 0.5 * total))
    if not len(hits):
        raise SystemExit("no marker tone found")
    return start + int(hits[0]) * block


def edges(f: np.ndarray, p: np.ndarray) -> tuple[float, float]:
    c = np.cumsum(p) / float(p.sum())
    return float(f[np.searchsorted(c, OUTSIDE)]), float(f[np.searchsorted(c, 1 - OUTSIDE)])


def measure(rec: Path, layout_path: Path, out: Path) -> None:
    fs, raw = wavfile.read(rec)
    if fs != FS:
        raise SystemExit(f"{rec} is at {fs} Hz; record at 48 kHz")
    x = raw.astype(np.float64)
    if x.ndim > 1:
        x = x[:, 0]
    x /= float(np.iinfo(raw.dtype).max) if np.issubdtype(raw.dtype, np.integer) else 1.0
    layout = json.loads(layout_path.read_text(encoding="utf-8"))
    mark = onset(x, 0)
    shift = mark - layout["marker_start"]
    if mark < 3 * FS:
        raise SystemExit("under 3 s of recording before the marker: no noise reference")
    f, noise = psd(x[FS : mark - FS])
    band = (f >= 300) & (f <= 2700)
    noise_band = float(np.median(noise[band]))
    # A 100 Hz running median steadies the few seconds of noise reference bin to bin.
    smooth = ndimage.median_filter(noise, size=round(EDGE_GUARD_HZ / (FS / NPERSEG)) | 1)
    above = 10 * np.log10(smooth / noise_band + 1e-30)
    passband = f[above > -FILTER_DROP_DB]
    rx_lo, rx_hi = (float(passband.min()), float(passband.max())) if len(passband) else (0.0, 0.0)
    rows: list[dict[str, Any]] = []
    for b in layout["bursts"]:
        seg = x[b["start"] + shift : b["start"] + shift + b["length"]]
        _, p = psd(seg)
        clean = np.clip(p - noise, 0, None)
        lo, hi = edges(f, clean)
        inside = (f >= lo) & (f <= hi)
        snr = 10 * np.log10(clean[inside].sum() / (noise[inside].sum() + 1e-30))
        flags = []
        if snr < MIN_SNR_DB:
            flags.append(f"in-band S:N {snr:.1f} dB under {MIN_SNR_DB:.0f}")
        near = (f >= lo - EDGE_GUARD_HZ) & (f <= hi + EDGE_GUARD_HZ)
        if np.min(above[near]) < -FLAT_DB:
            flags.append("the receiver's filter falls inside or near an edge")
        rows.append(
            {
                "rung": b["rung"],
                "name": b["name"],
                "lower_hz": round(lo, 1),
                "upper_hz": round(hi, 1),
                "width_hz": round(hi - lo, 1),
                "snr_db": round(snr, 1),
                "flags": flags,
            }
        )
    valid = [r for r in rows if not r["flags"]]
    ofdm = [r for r in valid if r["rung"] >= 6]
    widest = max(valid, key=lambda r: r["width_hz"]) if valid else None
    if not ofdm:
        verdict = "no valid OFDM burst: see flags"
    elif widest and widest["width_hz"] > CEILING_HZ:
        verdict = f"fail: rung {widest['rung']} at {widest['width_hz']} Hz"
    else:
        verdict = "pass"
    result = {
        "generator": "bench/arsfi/obw_rf.py measure",
        "recording": rec.name,
        "definition": "99 % occupied bandwidth, 0.5 % of the power outside each edge",
        "resolution_hz": FS / NPERSEG,
        "receiver_passband_hz": [round(rx_lo, 1), round(rx_hi, 1)],
        "ceiling_hz": CEILING_HZ,
        "bursts": rows,
        "widest": widest,
        "verdict": verdict,
    }
    out.write_text(json.dumps(result, indent=1) + "\n", encoding="utf-8", newline="\n")
    print(f"receiver passband (noise within {FILTER_DROP_DB:.0f} dB): {rx_lo:.0f}-{rx_hi:.0f} Hz")
    for r in rows:
        note = "; ".join(r["flags"])
        print(
            f"  rung {r['rung']:>2} {r['name']:<16} {r['lower_hz']:7.1f} {r['upper_hz']:7.1f} "
            f"{r['width_hz']:7.1f} Hz  S:N {r['snr_db']:5.1f} dB  {note}"
        )
    print(f"verdict (at or under {CEILING_HZ:.0f} Hz): {verdict}")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    sub = parser.add_subparsers(dest="command", required=True)
    m = sub.add_parser("make")
    m.add_argument("--out", type=Path, required=True)
    r = sub.add_parser("measure")
    r.add_argument("recording", type=Path)
    r.add_argument("--layout", type=Path, required=True)
    r.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    if args.command == "make":
        make(args.out)
    else:
        measure(args.recording, args.layout, args.out)


if __name__ == "__main__":
    main()
