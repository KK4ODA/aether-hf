"""1200 baud AFSK (Bell 202): mark 1200 Hz, space 2200 Hz, NRZI, as AX.25 packet uses it.

The transmitter is a continuous-phase oscillator switched between the two tones at the bit
times. The receiver is the textbook noncoherent FSK detector (each tone's energy over one bit,
compared), behind a band filter, with these choices of its own:

- It runs at 12 kHz, ten samples a bit. Input at a multiple of that is low-pass filtered and
  decimated.
- It compares the tones at several weights of the space tone (`SLICER_DB`). A transmitter's
  pre-emphasis or a receiver's de-emphasis tilts one tone 5 to 6 dB against the other, and one
  weight will be near right. A frame any slicer decodes counts once.
- Each slicer has its own clock: a phase advancing a tenth of a bit a sample, nudged toward each
  transition, read between samples by linear interpolation of the decision's zero crossing.

Every filter is a Hamming-windowed sinc computed here, so the port computes the same taps.
"""

from __future__ import annotations

import math
from dataclasses import dataclass

import numpy as np
from numpy.typing import NDArray

from . import fx25, hdlc, il2p

BAUD = 1200.0
MARK_HZ = 1200.0
SPACE_HZ = 2200.0
#: The receiver's own rate, ten samples a bit.
DEMOD_RATE = 12_000
#: The decimation filter's cutoff and length, at the input rate.
DECIM_CUTOFF_HZ = 4_500.0
DECIM_TAPS = 63
#: The band filter ahead of the tone detectors, at the receiver's rate.
BAND_HZ = (900.0, 2_500.0)
BAND_TAPS = 49
#: The space tone's weight in each slicer, dB.
SLICER_DB = (-6.0, -3.0, 0.0, 3.0, 6.0, 9.0, 12.0)
#: How far a transition pulls the clock toward it.
PLL_PULL = 0.3
#: The samples after which both tones' oscillators repeat at the receiver's rate.
OSC_PERIOD = 60
#: The receiver's samples a bit.
BIT_SAMPLES = round(DEMOD_RATE / BAUD)
#: Frames from two slicers ending within this many receiver samples are one.
SAME_FRAME_SAMPLES = 40


def hamming(n: int) -> NDArray[np.float64]:
    k = np.arange(n, dtype=np.float64)
    return 0.54 - 0.46 * np.cos(2.0 * math.pi * k / (n - 1))


def lowpass_taps(cutoff_hz: float, rate: float, n: int) -> NDArray[np.float64]:
    """A windowed-sinc low-pass of `n` taps (odd), unit gain at DC."""
    m = np.arange(n, dtype=np.float64) - (n - 1) / 2.0
    fc = cutoff_hz / rate
    h = np.where(
        m == 0.0, 2.0 * fc, np.sin(2.0 * math.pi * fc * m) / (math.pi * np.where(m == 0, 1, m))
    )
    h = h * hamming(n)
    return h / h.sum()


def bandpass_taps(band: tuple[float, float], rate: float, n: int) -> NDArray[np.float64]:
    """A windowed-sinc band-pass of `n` taps: the difference of two low-passes before
    windowing, unit gain at the band's centre."""
    m = np.arange(n, dtype=np.float64) - (n - 1) / 2.0
    safe = np.where(m == 0, 1.0, m)

    def ideal(f: float) -> NDArray[np.float64]:
        fc = f / rate
        return np.where(m == 0.0, 2.0 * fc, np.sin(2.0 * math.pi * fc * m) / (math.pi * safe))

    h = (ideal(band[1]) - ideal(band[0])) * hamming(n)
    centre = (band[0] + band[1]) / 2.0
    gain = abs(np.sum(h * np.exp(-2j * math.pi * centre / rate * np.arange(n))))
    return h / gain


def fir(x: NDArray[np.float64], h: NDArray[np.float64]) -> NDArray[np.float64]:
    """Causal FIR filtering, the output as long as the input."""
    return np.convolve(x, h)[: len(x)]


# ── transmitter ─────────────────────────────────────────────────────────


def modulate(
    frames: list[bytes], rate: int, preamble: int = 32, postamble: int = 2, amplitude: float = 0.5
) -> NDArray[np.float64]:
    """The audio of one transmission: `preamble` flags, the frames, `postamble` flags."""
    return tones(hdlc.nrzi_encode(hdlc.frame_bits(frames, preamble, postamble)), rate, amplitude)


def modulate_il2p(
    frames: list[bytes], rate: int, preamble: int = 64, crc: bool = True, amplitude: float = 0.5
) -> NDArray[np.float64]:
    """The audio of one IL2P transmission: `preamble` alternating bits, then each frame's sync
    word and packet. Mark is 1, with no differential encoding (IL2P draft 0.6)."""
    return tones(il2p.packet_bits(frames, preamble, crc), rate, amplitude)


def modulate_fx25(
    frames: list[bytes],
    rate: int,
    *,
    preamble: int = 32,
    postamble: int = 2,
    check: int = 16,
    amplitude: float = 0.5,
) -> NDArray[np.float64]:
    """The audio of one FX.25 transmission: as `modulate`, each frame in an FX.25 block with
    `check` parity bytes."""
    return tones(
        hdlc.nrzi_encode(fx25.frame_bits(frames, preamble, postamble, check)), rate, amplitude
    )


def tones(levels: list[int], rate: int, amplitude: float) -> NDArray[np.float64]:
    """Line levels as Bell 202 tones, mark 1, a continuous-phase sine of `amplitude`."""
    per_bit = rate / BAUD
    out = np.empty(math.ceil(len(levels) * per_bit), dtype=np.float64)
    phase = 0.0
    n = 0
    for i, level in enumerate(levels):
        step = 2.0 * math.pi * (MARK_HZ if level else SPACE_HZ) / rate
        end = math.ceil((i + 1) * per_bit)
        while n < end and n < len(out):
            out[n] = amplitude * math.sin(phase)
            phase += step
            if phase > 2.0 * math.pi:
                phase -= 2.0 * math.pi
            n += 1
    return out[:n]


# ── receiver ────────────────────────────────────────────────────────────


@dataclass(frozen=True)
class Heard:
    """A frame decoded: its bytes without the FCS, and where it ended (input samples)."""

    frame: bytes
    end: int


def front_end(audio: NDArray[np.float64], rate: int) -> NDArray[np.float64]:
    """The audio at the receiver's rate, band-filtered."""
    if rate % DEMOD_RATE:
        raise ValueError(f"the receiver takes a multiple of {DEMOD_RATE} Hz, not {rate}")
    x = np.asarray(audio, dtype=np.float64)
    decim = rate // DEMOD_RATE
    if decim > 1:
        x = fir(x, lowpass_taps(DECIM_CUTOFF_HZ, rate, DECIM_TAPS))[::decim]
    return fir(x, bandpass_taps(BAND_HZ, DEMOD_RATE, BAND_TAPS))


def tone_envelopes(x: NDArray[np.float64]) -> tuple[NDArray[np.float64], NDArray[np.float64]]:
    """Each tone's magnitude over the last bit: the signal mixed down and summed over ten
    samples."""
    # the phase repeats every 60 samples for both tones (1200 Hz every 10, 2200 Hz every 60), so
    # the oscillators are taken at the sample count modulo 60: no drift on a long stream
    n = (np.arange(len(x)) % OSC_PERIOD).astype(np.float64)
    width = int(DEMOD_RATE / BAUD)
    box = np.ones(width)

    def env(f: float) -> NDArray[np.float64]:
        w = 2.0 * math.pi * f / DEMOD_RATE
        i = fir(x * np.cos(w * n), box)
        q = fir(x * np.sin(w * n), box)
        return np.sqrt(i * i + q * q)

    return env(MARK_HZ), env(SPACE_HZ)


def slice_bits(d: NDArray[np.float64]) -> list[tuple[int, int]]:
    """The NRZI-decoded bits of one slicer's decision signal, each with the receiver sample it
    was read at. Positive is mark."""
    out: list[tuple[int, int]] = []
    last_level = 1
    for level, n in slice_levels(d):
        out.append((1 if level == last_level else 0, n))
        last_level = level
    return out


def slice_levels(d: NDArray[np.float64]) -> list[tuple[int, int]]:
    """The line levels one slicer reads from its decision signal (mark 1), each with the
    receiver sample it was read at."""
    step = BAUD / DEMOD_RATE
    phase = 0.0
    prev = 0.0
    out: list[tuple[int, int]] = []
    for n in range(len(d)):
        v = float(d[n])
        before = phase
        phase += step
        if (v > 0.0) != (prev > 0.0) and n > 0:
            # where the crossing fell between the samples, and the clock phase there
            frac = prev / (prev - v) if prev != v else 0.5
            at = before + step * frac
            err = at - 1.0 if at >= 0.5 else at
            phase -= PLL_PULL * err
        if before < 0.5 <= phase:
            out.append((1 if v > 0.0 else 0, n))
        if phase >= 1.0:
            phase -= 1.0
        prev = v
    return out


def demodulate(audio: NDArray[np.float64], rate: int) -> list[Heard]:
    """Every frame in `audio` whose FCS checks, or which came in FX.25 or IL2P and decoded, once
    each, in the order they ended.

    Frames are judged in the order a stream meets them (by the sample they ended at, then by
    slicer), so a streaming receiver keeps the same copy of each."""
    x = front_end(audio, rate)
    mark, space = tone_envelopes(x)
    decim = rate // DEMOD_RATE
    # (receiver sample, slicer, frame, how many receiver samples sooner a copy may have ended)
    candidates: list[tuple[int, int, bytes, int]] = []
    for k, db in enumerate(SLICER_DB):
        gain = 10.0 ** (db / 20.0)
        deframer = hdlc.Deframer()
        fx25_deframer = fx25.Deframer()
        il2p_deframer = il2p.Deframer()
        last_level = 1
        for level, n in slice_levels(mark - gain * space):
            bit = 1 if level == last_level else 0
            last_level = level
            frame = deframer.push(bit)
            if frame is not None:
                candidates.append((n, k, frame, 0))
            frame = fx25_deframer.push(bit)
            if frame is not None:
                candidates.append((n, k, frame, fx25_deframer.tail * BIT_SAMPLES))
            frame = il2p_deframer.push(level)
            if frame is not None:
                candidates.append((n, k, frame, 0))
    candidates.sort(key=lambda c: (c[0], c[1]))
    found: list[Heard] = []
    for n, _, frame, reach in candidates:
        end = n * decim
        window = (SAME_FRAME_SAMPLES + reach) * decim
        if not any(h.frame == frame and end - h.end <= window for h in found):
            found.append(Heard(frame, end))
    return found
