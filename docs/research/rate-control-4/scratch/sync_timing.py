# SPDX-License-Identifier: MIT OR Apache-2.0
"""Where each sync block of a tone frame sits, against where the start block says it should:
a timing slip in the sender's audio (or the receiver's capture) moves the later blocks.

    python -I sync_timing.py synth PATH SNR N
    python -I sync_timing.py field WAV SIDECAR
"""

from __future__ import annotations

import json
import sys
import wave
from pathlib import Path

import numpy as np

REPO = Path(__file__).resolve().parents[4]
sys.path.insert(0, str(REPO / "tools"))
sys.path.insert(0, str(REPO / "model"))

import bench_echo as B  # noqa: E402
from aether_model.channel import make_channel  # noqa: E402
from aether_model.frame.modes import SYNC_SYMBOLS  # noqa: E402
from aether_model.phy import tone as T  # noqa: E402
from aether_model.phy.passband import AudioToBaseband  # noqa: E402

AIR = B.AIRS[2300]
FS = AIR.params.fs_baseband
SPAN = 64  # samples either side, 8 ms


def block_offsets(x, s):
    """For each of the three sync blocks, the offset (ms) that maximises its known tones'
    energy, and the peak's prominence over the block's mean energy."""
    kind, rv, start, cfo, middle = s.kind, s.rv, s.start, s.cfo_hz, s.middle
    num = kind.num
    n = num.symbol_samples
    layout = kind.layout(rv, middle)
    sync = np.flatnonzero(layout >= 0)
    blocks = [sync[i * SYNC_SYMBOLS : (i + 1) * SYNC_SYMBOLS] for i in range(3)]
    out = []
    for b in blocks:
        best, at, vals = -1.0, 0, []
        first = int(b[0])
        for d in range(-SPAN, SPAN + 1, 2):
            s = start + first * n + d
            if s < 0 or s + SYNC_SYMBOLS * n > len(x):
                vals.append(0.0)
                continue
            e = T.tone_energies(x, s, cfo, SYNC_SYMBOLS, num)
            v = float(sum(e[i, layout[first + i]] for i in range(SYNC_SYMBOLS)))
            vals.append(v)
            if v > best:
                best, at = v, d
        vals = np.array(vals)
        out.append((at / FS * 1e3, best / max(np.median(vals), 1e-12)))
    return out


def report(tag, offs):
    (a, pa), (m, pm), (e, pe) = offs
    print(
        f"{tag}  start {a:+6.2f}  middle {m - a:+6.2f}  end {e - a:+6.2f} ms",
        f"  (peaks x{pa:.1f} x{pm:.1f} x{pe:.1f})",
    )


def synth(path, snr, n):
    rng = np.random.default_rng(3)
    for m in (1, 4, 5):
        kind = AIR.ladder[m].tone
        det = T.ToneDetector((AIR.tone_control, *AIR.tone_data))
        for _ in range(n):
            payload = rng.integers(0, 256, AIR.ladder[m].payload_bytes, dtype=np.uint8).tobytes()
            x = T.burst(kind, payload, 0)
            buf = np.concatenate((np.zeros(2000, complex), x, np.zeros(2500, complex)))
            ch = make_channel(
                B.profile(path),
                snr_db=snr,
                fs=FS,
                seed=int(rng.integers(0, 2**31)),
                signal_power=1.0,
                cfo_hz=0.0,
            )
            y = ch.process(buf)
            found = [s for s in det.detect(y, max_frames=2) if s.kind == kind]
            if found:
                s = found[0]
                report(
                    f"{path} {snr:+.0f} r{m}",
                    block_offsets(y, s),
                )


def field(wav, side):
    with wave.open(wav) as w:
        audio = np.frombuffer(w.readframes(w.getnframes()), dtype=np.int16) / 32768.0
    conv = AudioToBaseband(AIR.params)
    y = conv.process(audio)
    delay = conv.rx_delay_samples / (AIR.params.audio_rate / FS)
    det = T.ToneDetector((AIR.tone_control, *AIR.tone_data))
    doc = json.loads(Path(side).read_text())
    for f in doc.get("frames", []):
        if f.get("start_s") is None or f.get("kind") not in ("data", "control"):
            continue
        a = int((float(f["start_s"]) - 0.6) * FS + delay)
        b = int((float(f["end_s"]) + 0.6) * FS + delay)
        seg = y[max(a, 0) : b]
        found = det.detect(seg, max_frames=3)
        if not found:
            live = "ok " if f.get("decoded") else "bad"
            print(f"{f['start_s']:7.2f} {f['kind']:7s} r{f.get('mode')} {live}: not found")
            continue
        s = max(found, key=lambda c: c.statistic if hasattr(c, "statistic") else 0)
        live = "ok " if f.get("decoded") else "bad"
        snr = f.get("snr_3k_db") or float("nan")
        what = f"{f['kind']:7s} r{f.get('mode')} {s.kind.name:12s}"
        tag = f"{f['start_s']:7.2f} {what} {live} snr {snr:6.1f}"
        try:
            report(tag, block_offsets(seg, s))
        except Exception as e:
            print(tag, "error", e)


if __name__ == "__main__":
    if sys.argv[1] == "synth":
        synth(sys.argv[2], float(sys.argv[3]), int(sys.argv[4]))
    else:
        field(sys.argv[2], sys.argv[3])
