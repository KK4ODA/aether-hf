"""Generate PHY cross-validation vectors for the Rust core (roadmap P3-2).

    python tools/make_phy_vectors.py [--out core/aether-phy/tests/data/phy_vectors.json]

ADR-0001 requires the core to agree with the model. What "agree" means differs by layer, and
this file separates the two so the Rust tests can assert the right thing about each:

* **exact** — the mode table, frame layouts, constellation points and bit labels, the
  interleaver permutation, and the coded symbols a payload maps to. These are integer or
  exactly-representable quantities and any difference is a bug.
* **approximate** — LLR values, which are floating-point arithmetic over the same formula.
  Two correct implementations may differ in the last bits, so the Rust side asserts a
  tolerance rather than equality, and the tolerance it uses is recorded here.

Complex values are written as `[re, im]` pairs with full `repr` precision.
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path
from typing import Any

import numpy as np
from numpy.typing import NDArray

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "model"))

from aether_model.frame.codec import FrameCodec, coprime_stride, tone_codec
from aether_model.frame.modes import (
    CONTROL_MODE,
    DENSE,
    DENSE_MODES,
    GRID12,
    GRID_TWINS,
    LONG,
    MODES,
    NARROW,
    NARROW_CONTROL_MODE,
    NARROW_GRID,
    NARROW_LONG,
    NARROW_MODES,
    NARROW_SHORT,
    NARROW_TWINS,
    SHORT,
    TONE_CONTROL,
    TONE_DATA,
    TONE_FAST,
    TONE_NARROW,
    TONE_REPLY,
    WIDE,
    FrameLayout,
    Mode,
    ToneKind,
)
from aether_model.phy import tone
from aether_model.phy.constellation import constellation
from aether_model.phy.ofdm import OfdmDemodulator
from aether_model.phy.preamble import FrameHeader, FrameType
from aether_model.phy.rx import FrameReceiver
from aether_model.phy.sync import FrameSync
from aether_model.phy.tx import FrameTransmitter
from aether_model.waveform import NARROW_500, WIDE_2300, Modulation

MODULATIONS = [
    Modulation.BPSK,
    Modulation.QPSK,
    Modulation.PSK8,
    Modulation.QAM16,
    Modulation.QAM64,
    Modulation.QAM256,
]


def complex_list(values: np.ndarray) -> list[list[float]]:
    return [[float(v.real), float(v.imag)] for v in np.asarray(values)]


def pack(bits: np.ndarray) -> str:
    """Bits, MSB-first, as hex. Storing the *bits* a codec produces rather than the complex
    symbols keeps this file small and pins the quantity that has to be exact: mapping bits to
    points is a separate, separately tested step."""
    return np.packbits(np.asarray(bits, dtype=np.uint8)).tobytes().hex()


def waveform_case() -> dict:  # type: ignore[type-arg]
    p = WIDE_2300
    return {
        "fs_baseband": p.fs_baseband,
        "fft_size": p.fft_size,
        "cp_samples": p.cp_samples,
        "taper_samples": p.taper_samples,
        "centre_hz": p.centre_hz,
        "audio_rate": p.audio_rate,
        "subcarrier_spacing_hz": p.subcarrier_spacing_hz,
        "useful_symbol_s": p.useful_symbol_s,
        "symbol_samples": p.symbol_samples,
        "symbol_period_s": p.symbol_period_s,
        "symbol_rate_bd": p.symbol_rate_bd,
        "effective_cp_s": p.effective_cp_s,
        "n_carriers": p.n_carriers,
        "n_pilot_carriers": p.n_pilot_carriers,
        "n_data_carriers": p.n_data_carriers,
        "occupied_bandwidth_hz": p.occupied_bandwidth_hz,
        "resample_factor": p.resample_factor,
    }


def layout_cases() -> list[dict]:  # type: ignore[type-arg]
    return [
        {
            "name": layout.name,
            "data_symbols": layout.data_symbols,
            "total_symbols": layout.total_symbols,
            "duration_s": layout.duration_s,
            "samples": layout.samples,
            "qam_symbols": layout.qam_symbols,
            "pilot_symbol_indices": list(layout.pilot_symbol_indices),
            "n_payload_symbols": layout.n_payload_symbols,
        }
        for layout in (LONG, SHORT, DENSE, GRID12, NARROW_GRID)
    ]


def mode_cases() -> list[dict]:  # type: ignore[type-arg]
    return [
        {
            "index": m.index,
            "name": m.name,
            "bits_per_symbol": m.modulation.bits_per_symbol,
            "rate_num": m.code_rate.numerator,
            "rate_den": m.code_rate.denominator,
            "coded_bits": m.coded_bits(layout),
            "info_bits": m.info_bits(layout),
            "payload_bytes": m.payload_bytes(layout),
            "blocks": m.blocks(layout),
            "base_graph": m.base_graph(layout),
            "lifting_size": m.lifting_size(layout),
            "net_bit_rate": m.net_bit_rate(layout),
        }
        for modes, layout in (
            (MODES, LONG),
            (DENSE_MODES, DENSE),
            (GRID_TWINS, GRID12),
            (NARROW_TWINS, NARROW_GRID),
        )
        for m in modes
    ]


def constellation_cases() -> list[dict]:  # type: ignore[type-arg]
    out = []
    rng = np.random.default_rng(20260913)
    for mod in MODULATIONS:
        c = constellation(mod)
        m = mod.bits_per_symbol
        bits = rng.integers(0, 2, m * 48).astype(np.uint8)
        symbols = c.map(bits)
        noise = 0.35
        out.append(
            {
                "modulation": mod.name,
                "bits_per_symbol": m,
                "points": complex_list(c.points),
                "min_distance": float(c.min_distance),
                "bits": [int(b) for b in bits],
                "symbols": complex_list(symbols),
                "noise_var": noise,
                "llr": [float(v) for v in c.llr(symbols, noise)],
            }
        )
    return out


def interleaver_cases() -> list[dict]:  # type: ignore[type-arg]
    out = []
    for e in sorted({m.coded_bits(LONG) for m in MODES} | {CONTROL_MODE.coded_bits(SHORT)}):
        stride = coprime_stride(e)
        out.append(
            {
                "e": e,
                "stride": stride,
                "permutation_head": [(k * stride) % e for k in range(24)],
            }
        )
    return out


def codec_cases() -> list[dict]:  # type: ignore[type-arg]
    """Encoded symbols for every mode and redundancy version — the strongest exact check,
    since it exercises CRC, LDPC, rate matching, interleaving and mapping together."""
    out = []
    rng = np.random.default_rng(4242)

    def data_frames(modes: tuple[Mode, ...], layout: FrameLayout) -> None:
        for m in modes:
            codec = FrameCodec(m, layout)
            mapper = constellation(m.modulation)
            payload = rng.integers(0, 256, codec.payload_bytes, dtype=np.uint8).tobytes()
            for rv in range(4):
                symbols = codec.encode(payload, rv)
                out.append(
                    {
                        "mode": m.index,
                        "mode_name": m.name,
                        "layout": layout.name,
                        "rv": rv,
                        "payload": payload.hex(),
                        "n_symbols": len(symbols),
                        "coded_bits": int(m.coded_bits(layout)),
                        "interleaved_bits": pack(mapper.hard(symbols)),
                        "symbols_head": complex_list(symbols[:8]),
                    }
                )

    data_frames(MODES, LONG)
    control = FrameCodec(CONTROL_MODE, SHORT)
    mapper = constellation(CONTROL_MODE.modulation)
    payload = bytes(range(control.payload_bytes))
    symbols = control.encode(payload, 0)
    out.append(
        {
            "mode": CONTROL_MODE.index,
            "mode_name": CONTROL_MODE.name,
            "layout": "short",
            "rv": 0,
            "payload": payload.hex(),
            "n_symbols": len(symbols),
            "coded_bits": int(CONTROL_MODE.coded_bits(SHORT)),
            "interleaved_bits": pack(mapper.hard(symbols)),
            "symbols_head": complex_list(symbols[:8]),
        }
    )
    # the dense layout's (ADR-0164), last so the cases before keep their payloads
    data_frames(DENSE_MODES, DENSE)
    # the grid twins (ADR-0170), some of each air's, last again
    data_frames(tuple(GRID_TWINS[i] for i in (0, 5, 9)), GRID12)
    data_frames(tuple(NARROW_TWINS[i] for i in (0, 9, 10, 11)), NARROW_GRID)
    return out


def waveform_cases() -> list[dict]:  # type: ignore[type-arg]
    """Whole frames, compared at the carrier level rather than sample by sample.

    Demodulating the transmitter's own output checks the preamble, pilot placement, the mode
    and RV chips, the IFFT scaling and the windowing all at once, in a form small enough to
    commit. A strided set of time samples goes with it so a scaling or windowing error that
    somehow cancelled at the carriers would still show up.

    Every case is emitted twice, with ADR-0004 peak reduction off and on. The unreduced
    pass compares the modulator alone; the reduced one compares the clipper as well, and its
    recorded peak-to-average ratio is what says the two clippers reached the same place.
    """
    out = []
    rng = np.random.default_rng(31337)
    # the wide cases first, unchanged, so the wide vectors stay what they were; then the
    # narrow waveform's (P7-0), which the port must reproduce just as exactly
    cases = [
        (MODES[0], LONG, FrameType.DATA, 0),
        (MODES[4], LONG, FrameType.DATA, 1),
        (MODES[13], LONG, FrameType.DATA, 3),
        (CONTROL_MODE, SHORT, FrameType.CONTROL, 0),
        (NARROW_MODES[3], NARROW_LONG, FrameType.DATA, 0),
        (NARROW_MODES[7], NARROW_LONG, FrameType.DATA, 2),
        (NARROW_MODES[12], NARROW_LONG, FrameType.DATA, 1),
        (NARROW_CONTROL_MODE, NARROW_SHORT, FrameType.CONTROL, 0),
    ]
    # frames saying how many of their burst follow them (ADR-0041), last so the cases before
    # keep their payloads: the chips turned by one, two and three quarter turns
    counted = [
        (MODES[4], LONG, FrameType.DATA, 2, 3),
        (NARROW_MODES[7], NARROW_LONG, FrameType.DATA, 0, 1),
        (NARROW_MODES[3], NARROW_LONG, FrameType.DATA, 3, 2),
        # the dense layout (ADR-0164): one code block, and two at the clipper's 256-QAM target
        (DENSE_MODES[0], DENSE, FrameType.DATA, 1, 0),
        (DENSE_MODES[5], DENSE, FrameType.DATA, 3, 2),
        # the grid twins (ADR-0170): the chips on symbols 0 and 16
        (GRID_TWINS[0], GRID12, FrameType.DATA, 1, 2),
        (GRID_TWINS[9], GRID12, FrameType.DATA, 0, 0),
        (NARROW_TWINS[4], NARROW_GRID, FrameType.DATA, 2, 1),
        (NARROW_TWINS[11], NARROW_GRID, FrameType.DATA, 0, 3),
    ]
    transmitters_by_params: dict = {}
    for mode, layout, frame_type, rv, follows in [(*c, 0) for c in cases] + counted:
        params = layout.waveform
        if params not in transmitters_by_params:
            transmitters_by_params[params] = (
                {
                    False: FrameTransmitter(params, papr_reduction=False),
                    True: FrameTransmitter(params, papr_reduction=True),
                },
                OfdmDemodulator(params),
            )
        transmitters, dem = transmitters_by_params[params]
        period = params.symbol_samples
        codec = FrameCodec(mode, layout)
        payload = rng.integers(0, 256, codec.payload_bytes, dtype=np.uint8).tobytes()
        qam = codec.encode(payload, rv)
        header = (
            FrameHeader(FrameType.DATA, mode.index, rv, follows)
            if frame_type is FrameType.DATA
            else FrameHeader(FrameType.CONTROL)
        )
        for peak_reduced, tx in transmitters.items():
            waveform = tx.baseband(header, layout, qam)
            # carrier values of every symbol but the last (no successor to overlap)
            carriers = [
                complex_list(dem.carriers(waveform, i * period))
                for i in range(layout.total_symbols - 1)
            ]
            power = float(np.mean(np.abs(waveform) ** 2))
            peak = float(np.max(np.abs(waveform) ** 2))
            out.append(
                {
                    "bandwidth_hz": params.bandwidth.hz,
                    "mode": mode.index,
                    "mode_name": mode.name,
                    "layout": layout.name,
                    "frame_type": frame_type.name,
                    "rv": rv,
                    "follows": follows,
                    "peak_reduced": peak_reduced,
                    "payload": payload.hex(),
                    "n_samples": len(waveform),
                    "mean_power": power,
                    "papr_db": float(10 * np.log10(peak / power)),
                    "stride": 97,
                    "strided_samples": complex_list(waveform[::97]),
                    "carriers": carriers,
                }
            )
    return out


TONE_CASES = (
    (TONE_CONTROL, 0),
    (TONE_DATA[0], 0),
    (TONE_DATA[0], 2),
    (TONE_DATA[1], 1),
    # the fast kinds (ADR-0014), after the floor's so those cases keep their payloads
    (TONE_FAST[0], 0),
    (TONE_FAST[1], 3),
    (TONE_FAST[2], 1),
    (TONE_FAST[3], 0),
    # the 500 Hz air's middle kinds (ADR-0015), after the rest for the same reason
    (TONE_NARROW[0], 2),
    (TONE_NARROW[1], 0),
    # tone4x100-93 (ADR-0081), last again
    (TONE_NARROW[2], 3),
    # the reply frame R1 (ADR-0170), last again
    (TONE_REPLY, 0),
)


def tone_frame_cases() -> list[dict[str, object]]:
    """The tone floor's frames (ADR-0013): the data tones a payload maps to and the whole
    frame's tones are exact; the waveform — a phase accumulated over a raised-cosine
    frequency glide — is compared at a stride, to a tolerance."""
    out = []
    rng = np.random.default_rng(4242)
    for kind, rv in TONE_CASES:
        payload = rng.integers(0, 256, kind.payload_bytes, dtype=np.uint8).tobytes()
        data = tone_codec(kind).encode(payload, rv)
        frame = tone.frame_tones(kind, data, rv)
        x = tone.burst(kind, payload, rv)
        out.append(
            {
                "kind": kind.name,
                "rv": rv,
                "payload": payload.hex(),
                "data_tones": [int(t) for t in data],
                "frame_tones": [int(t) for t in frame],
                "n_samples": len(x),
                "mean_power": float(np.mean(np.abs(x) ** 2)),
                "stride": 53,
                "strided_samples": complex_list(x[::53]),
            }
        )
    return out


TONE_COUNT_CASES = (
    (TONE_DATA[0], 1, 3),
    (TONE_DATA[1], 2, 1),
    (TONE_FAST[1], 3, 2),
    (TONE_NARROW[0], 0, 3),
)
"""Tone data frames saying how many frames of their burst follow them (ADR-0068): kind,
redundancy version, count."""


def tone_counted_frame_cases() -> list[dict[str, object]]:
    """Tone frames carrying a count in their middle sync block (ADR-0068), as
    :func:`tone_frame_cases` pins the frames before it: the frame's tones exact, the waveform at
    a stride to a tolerance."""
    out = []
    rng = np.random.default_rng(6868)
    for kind, rv, follows in TONE_COUNT_CASES:
        payload = rng.integers(0, 256, kind.payload_bytes, dtype=np.uint8).tobytes()
        data = tone_codec(kind).encode(payload, rv)
        frame = tone.frame_tones(kind, data, rv, follows)
        x = tone.burst(kind, payload, rv, follows)
        out.append(
            {
                "kind": kind.name,
                "rv": rv,
                "follows": follows,
                "payload": payload.hex(),
                "frame_tones": [int(t) for t in frame],
                "n_samples": len(x),
                "stride": 53,
                "strided_samples": complex_list(x[::53]),
            }
        )
    return out


def tone_counted_receive_cases() -> list[dict[str, object]]:
    """Counted tone frames received as :func:`tone_receive_cases` receives the others, at RV 0
    so they decode: the detector's start, kind, redundancy version, middle block and count are
    exact, its offset and statistic to a tolerance, the payload exact."""
    out = []
    rng = np.random.default_rng(6969)
    detectors = {
        air.params.bandwidth.hz: tone.ToneDetector(
            (
                air.tone_control,
                *(() if air.tone_reply is None else (air.tone_reply,)),
                *air.tone_data,
            )
        )
        for air in (WIDE, NARROW)
    }
    for i, (kind, _, follows) in enumerate(TONE_COUNT_CASES):
        bandwidth = NARROW.params.bandwidth.hz if kind in TONE_NARROW else WIDE.params.bandwidth.hz
        det = detectors[bandwidth]
        payload = rng.integers(0, 256, kind.payload_bytes, dtype=np.uint8).tobytes()
        lead, cfo = 1700 + 199 * i, 31.25 - 17.5 * (i % 4)
        x = tone.burst(kind, payload, 0, follows)
        n = lead + len(x) + 2000
        y = np.zeros(n, dtype=np.complex128)
        y[lead : lead + len(x)] = x
        y *= np.exp(2j * np.pi * cfo * np.arange(n) / 8000.0)
        y += tone_interference(n)
        syncs = det.detect(y)
        assert len(syncs) == 1, (kind.name, syncs)
        sync = syncs[0]
        assert (sync.middle, sync.follows) == (follows, follows), (kind.name, sync)
        frame = tone.demodulate(y, sync.kind, sync.rv, sync.start, sync.cfo_hz, middle=sync.middle)
        decoded, _ = frame.decode()
        assert decoded == payload, kind.name
        out.append(
            {
                "kind": kind.name,
                "follows": follows,
                "bandwidth_hz": bandwidth,
                "payload": payload.hex(),
                "lead": lead,
                "cfo_hz": cfo,
                "n_samples": n,
                "start": sync.start,
                "detected_cfo_hz": sync.cfo_hz,
                "statistic": sync.statistic,
                "middle": sync.middle,
                "detected_follows": sync.follows,
            }
        )
    return out


def tone_interference(n: int) -> NDArray[np.complex128]:
    """A deterministic stand-in for noise under a tone frame: a spread of off-grid tones
    and a slow chirp, closed form so both languages build it identically."""
    k = np.arange(n)
    x = np.zeros(n, dtype=np.complex128)
    for i, f in enumerate((-243.1, -151.7, -63.3, 12.9, 97.7, 171.3, 238.9)):
        x += np.exp(1j * (2 * np.pi * f / 8000.0 * k + 0.37 * i))
    x += np.exp(1j * 2 * np.pi * (-180.0 * k / 8000.0 + 0.5 * 40.0 * (k / 8000.0) ** 2))
    return 0.1 * x


def tone_receive_cases() -> list[dict[str, object]]:
    """A tone frame received: delayed by ``lead`` samples, turned by ``cfo_hz``, with
    :func:`tone_interference` added — detected by its own air's detector (``bandwidth_hz``:
    the 2 300 Hz air's, which looks for the floor's and the fast kinds, or the 500 Hz air's,
    which looks for the floor's and the narrow middle ones), demodulated and decoded. The
    detector's start, kind and redundancy version are exact; its offset, statistic and the
    SNR to a tolerance; the soft bits to a tolerance; the payload exact."""
    out = []
    rng = np.random.default_rng(777)
    detectors = {
        air.params.bandwidth.hz: tone.ToneDetector(
            (
                air.tone_control,
                *(() if air.tone_reply is None else (air.tone_reply,)),
                *air.tone_data,
            )
        )
        for air in (WIDE, NARROW)
    }
    for i, (kind, rv) in enumerate(TONE_CASES):
        bandwidth = NARROW.params.bandwidth.hz if kind in TONE_NARROW else WIDE.params.bandwidth.hz
        det = detectors[bandwidth]
        payload = rng.integers(0, 256, kind.payload_bytes, dtype=np.uint8).tobytes()
        if rv:
            rv = 0  # a lone RV other than 0 is not decodable; the pattern search is exercised
        lead, cfo = 1500 + 211 * i, -37.5 + 23.25 * (i % 4)
        x = tone.burst(kind, payload, rv)
        n = lead + len(x) + 2000
        y = np.zeros(n, dtype=np.complex128)
        y[lead : lead + len(x)] = x
        y *= np.exp(2j * np.pi * cfo * np.arange(n) / 8000.0)
        y += tone_interference(n)
        syncs = det.detect(y)
        assert len(syncs) == 1, (kind.name, syncs)
        sync = syncs[0]
        frame = tone.demodulate(y, sync.kind, sync.rv, sync.start, sync.cfo_hz)
        decoded, _ = frame.decode()
        assert decoded == payload, kind.name
        out.append(
            {
                "kind": kind.name,
                "rv": rv,
                "bandwidth_hz": bandwidth,
                "payload": payload.hex(),
                "lead": lead,
                "cfo_hz": cfo,
                "n_samples": n,
                "start": sync.start,
                "detected_cfo_hz": sync.cfo_hz,
                "statistic": sync.statistic,
                "snr_db": frame.snr_db,
                "echo": frame.echo,
                "data_noise": _data_noise(frame),
                "llr": [float(v) for v in frame.llr],
            }
        )
    return out


def _data_noise(frame: tone.ToneFrame) -> list[float] | None:
    """A fast kind's noise on each data tone (ADR-0147 §8), or ``None``."""
    return None if frame.data_noise is None else [float(v) for v in frame.data_noise]


TONE_ECHO_CASES: tuple[tuple[ToneKind, int, float, float, tuple[int, float] | None], ...] = (
    (NARROW.tone_control, 56, 0.8, 0.9, None),
    (NARROW.tone_data[0], 40, 1.0, 2.1, None),
    (NARROW.tone_data[1], 16, 0.6, -1.3, None),
    (TONE_NARROW[0], 56, 0.8, 0.9, None),
    (NARROW.tone_control, 56, 0.8, 0.9, (11, 0.5)),
    (NARROW.tone_data[1], 0, 0.0, 0.0, (4, 0.5)),
)
"""A tone frame and its echo ``delay`` samples later (7, 5 and 2 ms at 8 kHz), ``amplitude``
times as strong and turned by ``phase``: the floor's own kinds read it (ADR-0087), a fast kind
reads none. The last two add a carrier on tone ``bin`` of ``carrier`` amplitude — a narrowband
signal in the span, whose bin the echo share leaves out (ADR-0087 §3)."""


def tone_echo_cases() -> list[dict[str, object]]:
    """A tone frame on two rays — itself and :data:`TONE_ECHO_CASES`'s echo — turned and with
    :func:`tone_interference` added, demodulated at its known start and offset: the echo share
    to a tolerance (``None`` for a fast kind), the SNR to a tolerance."""
    out = []
    rng = np.random.default_rng(87)
    for i, (kind, delay, amp, phase, carrier) in enumerate(TONE_ECHO_CASES):
        payload = rng.integers(0, 256, kind.payload_bytes, dtype=np.uint8).tobytes()
        lead, cfo = 1600 + 113 * i, 18.75 - 11.5 * i
        x = tone.burst(kind, payload, 0)
        n = lead + delay + len(x) + 2000
        y = np.zeros(n, dtype=np.complex128)
        y[lead : lead + len(x)] = x
        y[lead + delay : lead + delay + len(x)] += amp * np.exp(1j * phase) * x
        y *= np.exp(2j * np.pi * cfo * np.arange(n) / 8000.0)
        y += tone_interference(n)
        case: dict[str, object] = {}
        if carrier is not None:
            # on the bin's frequency as the receiver reads it, offset and all
            hz = float(kind.num.tone_hz(np.array([carrier[0]]))[0]) + cfo
            y += carrier[1] * np.exp(2j * np.pi * hz * np.arange(n) / 8000.0)
            case = {"carrier_hz": hz, "carrier_amplitude": carrier[1]}
            energies = tone.tone_energies(y, lead, cfo, kind.symbols, kind.num)
            layout = kind.layout(0)
            live = energies.max(axis=1) > 0
            tones = np.where(live, np.where(layout >= 0, layout, energies.argmax(axis=1)), -1)
            noise = tone.sync_noise(energies, layout, kind)
            held = tone.interfered_bins(energies, tones, noise)
            assert held[carrier[0]], (kind.name, held)
        frame = tone.demodulate(y, kind, 0, lead, cfo)
        if kind.speed == 1 and amp > 0:
            assert frame.echo is not None and frame.echo > 0.0, (kind.name, frame.echo)
        out.append(
            {
                "kind": kind.name,
                "payload": payload.hex(),
                "delay": delay,
                "amplitude": amp,
                "phase": phase,
                "lead": lead,
                "cfo_hz": cfo,
                "n_samples": n,
                **case,
                "snr_db": frame.snr_db,
                "echo": frame.echo,
            }
        )
    return out


TONE_FILTERED_CASES = (
    # (kind, filter delay in samples, filter phase): a null 250 Hz up for the floor's and the
    # four-tone kinds (their tones within ±200 Hz), 500 Hz up for a fast kind's (±400 Hz)
    (TONE_DATA[1], 10, -1.178),
    (TONE_NARROW[2], 10, -1.178),
    (TONE_FAST[1], 5, -1.178),
)
"""Tone frames through a receive filter, on signal and noise alike, then a chain floor
(ADR-0104): two taps whose null sits just above the frame's top tone, so its tones and their
noise fall about 14 dB from the bottom tone to the top — a shape the tones' own medians read
well over their scatter."""


def tone_filtered_cases() -> list[dict[str, object]]:
    """A tone frame turned by ``cfo_hz`` with :func:`pseudo_noise` added, all of it through the
    filter's rays (:func:`ofdm_rays`) and a chain floor of :func:`pseudo_noise` added,
    demodulated at its known start and offset: the soft bits and the SNR to a tolerance,
    whether the noise read tone by tone departs from one level, whether it decodes."""
    out = []
    rng = np.random.default_rng(104)
    for i, (kind, delay, phase) in enumerate(TONE_FILTERED_CASES):
        payload = rng.integers(0, 256, kind.payload_bytes, dtype=np.uint8).tobytes()
        lead, cfo = 1400 + 97 * i, -9.5 + 7.25 * i
        x = tone.burst(kind, payload, 0)
        n = lead + len(x) + 2000
        y = np.zeros(n, dtype=np.complex128)
        y[lead : lead + len(x)] = x
        y *= np.exp(2j * np.pi * cfo * np.arange(n) / 8000.0)
        y += 1.0 * pseudo_noise(n, 3000 + i)
        shaping = [[0.5, 0.0, 0.0, 0], [0.5, 0.0, phase, delay]]
        y = ofdm_rays(y, shaping) + 0.003 * pseudo_noise(n, 4000 + i)
        frame = tone.demodulate(y, kind, 0, lead, cfo)
        tone.NOISE_SHAPE = False
        try:
            flat = tone.demodulate(y, kind, 0, lead, cfo)
        finally:
            tone.NOISE_SHAPE = True
        shaped = bool(np.max(np.abs(frame.llr - flat.llr)) > 1e-9)
        assert shaped, kind.name
        decoded, _ = frame.decode()
        out.append(
            {
                "kind": kind.name,
                "payload": payload.hex(),
                "lead": lead,
                "cfo_hz": cfo,
                "n_samples": n,
                "noise": 1.0,
                "noise_seed": 3000 + i,
                "filter": shaping,
                "floor": 0.003,
                "floor_seed": 4000 + i,
                "noise_shaped": shaped,
                "snr_db": frame.snr_db,
                "data_noise": _data_noise(frame),
                "decoded": decoded == payload,
                "llr": [float(v) for v in frame.llr],
            }
        )
    return out


TONE_FADED_CASES = (
    (TONE_NARROW[2], {"kind": "rays", "rays": [[1.0, 0.0, 0.0], [0.9, 8.0, 0.0]]}),
    (
        TONE_NARROW[2],
        {"kind": "rays", "rays": [[1.0, 0.0, 0.0], [1.0, 8.0, 0.0], [1.0, 19.3, 1.0]]},
    ),
    (TONE_NARROW[1], {"kind": "gate", "floor": 0.1, "f_hz": 3.7, "above": 0.4}),
)
"""Four-tone frames under an envelope that moves within a sync block (ADR-0080 §2.4): two and
three rays beating at 8 and 19.3 Hz, and an on-off gate at 3.7 Hz — Nakagami orders 3, 2 and 1
of the metric for a channel that fades faster than the levels read from the data follow."""


def tone_envelope(spec: dict[str, Any], n: int) -> NDArray[np.complex128]:
    """A deterministic fading envelope, closed form so both languages build it identically:
    a sum of rays ``amplitude · exp(j(2π·f·k/8000 + phase))``, or a gate of ``floor`` plus one
    where ``cos(2π·f·k/8000)`` is above ``above``."""
    k = np.arange(n)
    if spec["kind"] == "rays":
        env = np.zeros(n, dtype=np.complex128)
        for amp, f, phase in spec["rays"]:
            env += amp * np.exp(1j * (2 * np.pi * f * k / 8000.0 + phase))
        return env
    on = np.cos(2 * np.pi * float(spec["f_hz"]) * k / 8000.0) > float(spec["above"])
    return np.asarray(float(spec["floor"]) + on, dtype=np.complex128)


def tone_faded_cases() -> list[dict[str, object]]:
    """A four-tone frame under :func:`tone_envelope`, turned and with :func:`tone_interference`
    added, demodulated at its known start and offset: the wobble the sync blocks read
    (:func:`~aether_model.phy.tone.fade_wobble`) and the soft bits to a tolerance, whether it
    decodes exact."""
    out = []
    rng = np.random.default_rng(2024)
    for i, (kind, spec) in enumerate(TONE_FADED_CASES):
        payload = rng.integers(0, 256, kind.payload_bytes, dtype=np.uint8).tobytes()
        lead, cfo = 1700 + 97 * i, 12.5 - 9.75 * i
        x = tone.burst(kind, payload, 0)
        n = lead + len(x) + 2000
        y = np.zeros(n, dtype=np.complex128)
        y[lead : lead + len(x)] = x
        y *= tone_envelope(spec, n) * np.exp(2j * np.pi * cfo * np.arange(n) / 8000.0)
        y += tone_interference(n)
        layout = kind.layout(0, 0)
        energies = tone.tone_energies(y, lead, cfo, kind.symbols, kind.num)
        wobble = tone.fade_wobble(energies / tone.sync_noise(energies, layout, kind), layout)
        assert wobble * (tone.FADE_ORDER_MAX + 0.5) > tone.FADE_SCALE, (kind.name, wobble)
        frame = tone.demodulate(y, kind, 0, lead, cfo)
        decoded, _ = frame.decode()
        out.append(
            {
                "kind": kind.name,
                "payload": payload.hex(),
                "envelope": spec,
                "lead": lead,
                "cfo_hz": cfo,
                "n_samples": n,
                "wobble": wobble,
                "decoded": decoded == payload,
                "llr": [float(v) for v in frame.llr],
            }
        )
    return out


def tone_after_silence_cases() -> list[dict[str, object]]:
    """A tone-36 frame straight after exact silence — a receiver's own transmission, muted —
    with :func:`tone_interference` after it: the hypothesis a block-spacing early (first
    block in the silence, middle block on the frame's first) and what the detector makes of
    it, then what it finds. Block hits and the verdict are exact; so is the start found."""
    out = []
    kind = TONE_DATA[1]
    det = tone.ToneDetector()
    n_sym = kind.num.symbol_samples
    for seed in (192, 7, 31):
        rng = np.random.default_rng(seed)
        payload = rng.integers(0, 256, kind.payload_bytes, dtype=np.uint8).tobytes()
        lead = 30000
        x = tone.burst(kind, payload, 0)
        n = lead + len(x) + 4000
        y = np.zeros(n, dtype=np.complex128)
        y[lead : lead + len(x)] = x
        y[lead:] += tone_interference(n)[lead:]
        early = lead - kind.block_offsets[1] * n_sym
        hits = det.block_hits(y, kind, 0, early, 0.0)
        confirmed = det.confirmed(y, tone.ToneSync(early, 0.0, kind, 0, 0.0))
        found = det.detect(y)
        assert [(s.kind, s.rv) for s in found] == [(kind, 0)], (seed, found)
        out.append(
            {
                "payload": payload.hex(),
                "lead": lead,
                "n_samples": n,
                "early_start": early,
                "early_block_hits": hits,
                "early_confirmed": confirmed,
                "start": found[0].start,
            }
        )
    return out


MASK64 = (1 << 64) - 1


def pseudo_noise(n: int, seed: int) -> NDArray[np.complex128]:
    """Noise, closed form so both languages build it identically: SplitMix64 draws mapped to
    ``[−1, 1)``, real then imaginary — uniform in a square, which a receiver's estimators
    take as they take Gaussian noise."""
    state = seed & MASK64
    draws = np.empty(2 * n)
    for i in range(2 * n):
        state = (state + 0x9E3779B97F4A7C15) & MASK64
        z = state
        z = ((z ^ (z >> 30)) * 0xBF58476D1CE4E5B9) & MASK64
        z = ((z ^ (z >> 27)) * 0x94D049BB133111EB) & MASK64
        z ^= z >> 31
        draws[i] = (z >> 11) * 2.0**-53 * 2.0 - 1.0
    return draws[0::2] + 1j * draws[1::2]


def ofdm_rays(x: NDArray[np.complex128], rays: list[list[float]]) -> NDArray[np.complex128]:
    """``Σ amplitude · x[k − delay] · exp(j(2π·f·k/8000 + phase))`` over ``[amplitude, f,
    phase, delay]`` rays: a channel that is steady, two paths, or two paths whose Doppler
    shifts beat — closed form, so both languages build it identically."""
    k = np.arange(len(x))
    y = np.zeros(len(x), dtype=np.complex128)
    for amp, f, phase, delay in rays:
        d = int(delay)
        shifted = np.concatenate((np.zeros(d, dtype=np.complex128), x[: len(x) - d]))
        y += amp * shifted * np.exp(1j * (2 * np.pi * f * k / 8000.0 + phase))
    return y


OFDM_RECEIVE_CASES = (
    # (waveform, mode index or None for the control frame, rv, follows, rays, noise)
    (NARROW_500, 3, 0, 0, [[1.0, 0.0, 0.0, 0]], 0.04),
    (NARROW_500, 7, 0, 1, [[1.0, 0.0, 0.0, 0], [0.9, 9.0, 0.3, 0]], 0.02),
    (NARROW_500, None, 0, 0, [[1.0, 3.0, 0.0, 0], [0.8, -9.0, 1.1, 4]], 0.02),
    (WIDE_2300, 4, 1, 0, [[1.0, 0.0, 0.0, 0], [0.7, 0.2, 0.5, 8]], 0.03),
    (WIDE_2300, 9, 0, 2, [[1.0, -4.0, 0.0, 0], [1.0, 6.0, 0.7, 4]], 0.01),
    (WIDE_2300, None, 0, 0, [[1.0, 0.0, 0.0, 0]], 0.03),
)
"""OFDM frames received at a known start (ADR-0082): a steady channel, where the comb pilots
are averaged a third each as they always were, and two paths whose Doppler shifts beat at 9–12
Hz — a channel that moves within the frame, followed with a lighter weight — on both airs."""
OFDM_SLOPE_CASES = (
    (WIDE_2300, 9, 0, 0, [[1.0, 0.0, 0.0, 8]], 0.02),
    (NARROW_500, 7, 0, 0, [[0.6, 0.0, 0.0, 6], [0.8, 0.0, 0.4, 10]], 0.02),
)
"""Frames whose channel is centred about a millisecond (eight samples) after the receiver's
timing, so its phase turns across the carriers and the slope is taken out before the pilots are
interpolated (ADR-0131). Last in the list, so the cases before keep their noise."""
OFDM_DENSE_CASES = (
    (WIDE_2300, 14, 0, 3, [[1.0, 0.0, 0.0, 0]], 0.02),
    (WIDE_2300, 16, 2, 0, [[0.8, 0.0, 0.0, 0], [0.6, 0.6, 0.5, 9]], 0.008),
    (WIDE_2300, 17, 0, 1, [[0.8, -0.3, 0.0, 4], [0.5, 0.3, 1.5, 28]], 0.004),
    (WIDE_2300, 19, 3, 0, [[1.0, 0.0, 0.0, 6]], 0.003),
)
"""Dense frames (ADR-0164) on one ray and on two that beat slowly, their echoes short and long,
so the receiver settles on more than one delay window. After the slope's, for the same reason."""
OFDM_GRID_CASES = (
    (WIDE_2300, 24, 0, 1, [[1.0, 0.0, 0.0, 0]], 0.02),
    (WIDE_2300, 29, 2, 0, [[0.8, 0.0, 0.0, 0], [0.6, 0.4, 0.5, 9]], 0.008),
    (NARROW_500, 17, 0, 0, [[1.0, 0.0, 0.0, 0]], 0.02),
    (NARROW_500, 24, 0, 2, [[1.0, 0.0, 0.0, 3]], 0.003),
)
"""Grid twins (ADR-0170) named from their two chipped pilot symbols, on both airs. After the
dense cases, for the same reason."""
OFDM_FILTERED_CASES = (
    # (waveform, mode index, rv, follows, rays, noise, filter, floor)
    (
        WIDE_2300,
        9,
        0,
        0,
        [[1.0, 0.0, 0.0, 0]],
        0.02,
        [[0.5, 0.0, 0.0, 0], [0.5, 0.0, 0.0, 3]],
        2e-4,
    ),
    (
        NARROW_500,
        7,
        0,
        0,
        [[1.0, 0.0, 0.0, 0]],
        0.02,
        [[0.5, 0.0, 0.0, 0], [0.5, 0.0, 0.0, 12]],
        2e-4,
    ),
)
"""OFDM frames through a receive filter, on signal and noise alike, and then a chain floor
(ADR-0104): two taps ``delay`` samples apart, which take the 2300 Hz signal's edges 13 dB down
and the 500 Hz signal's 7 dB — a shape the pilots read well over their scatter, so the
receiver's noise across the carriers is not flat."""


def ofdm_receive_cases() -> list[dict[str, object]]:
    """An OFDM frame (peak-reduced, as the modem sends it) through :func:`ofdm_rays`, turned by
    ``cfo_hz``, with :func:`pseudo_noise` added — and for :data:`OFDM_FILTERED_CASES` all of it
    through the receive filter's rays and a chain floor of :func:`pseudo_noise` added — received
    at its start with a preamble estimate 0.8 Hz off: the residual offset, the mode, RV and
    count, the motion weight, the SNR and every equalised symbol and noise variance to a
    tolerance, whether the noise read across the carriers departs from flat (ADR-0104), and
    whether it decodes."""
    out = []
    rng = np.random.default_rng(4242)
    cases = (
        [(*case, None, 0.0) for case in OFDM_RECEIVE_CASES]
        + list(OFDM_FILTERED_CASES)
        + [(*case, None, 0.0) for case in OFDM_SLOPE_CASES]
        + [(*case, None, 0.0) for case in OFDM_DENSE_CASES]
        + [(*case, None, 0.0) for case in OFDM_GRID_CASES]
    )
    for i, (params, mode_index, rv, follows, rays, noise, shaping, floor) in enumerate(cases):
        air = NARROW if params is NARROW_500 else WIDE
        control = mode_index is None
        mode = air.control_mode if control else air.mode(mode_index)
        layout = air.short if control else air.mode_layout(mode)
        codec = FrameCodec(mode, layout)
        payload = rng.integers(0, 256, codec.payload_bytes, dtype=np.uint8).tobytes()
        header = (
            FrameHeader(FrameType.CONTROL)
            if control
            else FrameHeader(FrameType.DATA, mode_index, rv, follows)
        )
        x = FrameTransmitter(params).baseband(header, layout, codec.encode(payload, rv))
        lead, cfo = 700 + 53 * i, 11.5 - 6.25 * i
        n = lead + len(x) + 900
        y = np.zeros(n, dtype=np.complex128)
        y[lead : lead + len(x)] = x
        y = ofdm_rays(y, rays) * np.exp(2j * np.pi * cfo * np.arange(n) / 8000.0)
        y += noise * pseudo_noise(n, 1000 + i)
        filtered: dict[str, object] = {}
        if shaping is not None:
            y = ofdm_rays(y, shaping) + floor * pseudo_noise(n, 2000 + i)
            filtered = {"filter": shaping, "floor": floor, "floor_seed": 2000 + i}
        sync = FrameSync(lead, cfo - 0.8, header, 0.0, 1.0, 1.0)
        frame = FrameReceiver(params).receive(y, sync)
        decoded, _ = codec.decode(frame.symbols, frame.noise_var, rv=frame.rv)
        flat_rx = FrameReceiver(params)
        flat_rx.noise_shape = False
        flat = flat_rx.receive(y, sync).noise_var
        shaped = bool(np.max(np.abs(np.log(frame.noise_var / flat))) > 1e-9)
        if shaping is not None:
            assert shaped, (params.bandwidth, mode_index)
        out.append(
            {
                **filtered,
                "noise_shaped": shaped,
                "bandwidth_hz": params.bandwidth.hz,
                "mode": -1 if control else mode_index,
                "rv": rv,
                "follows": follows,
                "payload": payload.hex(),
                "rays": rays,
                "noise": noise,
                "noise_seed": 1000 + i,
                "lead": lead,
                "cfo_hz": cfo,
                "n_samples": n,
                "received_cfo_hz": frame.cfo_hz,
                "received_mode": frame.mode,
                "received_rv": frame.rv,
                "received_follows": frame.follows,
                "motion_weight": frame.motion_weight,
                "doppler_hz": frame.doppler_hz,
                "snr_carrier_db": frame.snr_carrier_db,
                "snr_3k_db": frame.snr_3k_db,
                "symbols": complex_list(frame.symbols),
                "noise_var": [float(v) for v in frame.noise_var],
                "decoded": decoded == payload,
            }
        )
    return out


def passband_input(n: int) -> NDArray[np.complex128]:
    """A deterministic multi-tone test signal, defined so both languages build it identically.

    No RNG: a vector file that recorded only every k-th sample could not tell the Rust side
    what the other samples were, and a filter's output at one sample depends on many."""
    k = np.arange(n)
    real = np.cos(2 * np.pi * 0.037 * k) + 0.5 * np.cos(2 * np.pi * 0.011 * k + 0.7)
    imag = np.sin(2 * np.pi * 0.023 * k) - 0.3 * np.sin(2 * np.pi * 0.005 * k)
    return 0.3 * (real + 1j * imag)


# an offset no carrier spacing divides, so a mixer that rounds it is caught
MOVED_OFFSET_HZ = 73.25


def passband_case() -> dict[str, object]:
    """Filter taps and a round trip through the audio front end.

    The taps are a design, not a measurement: two implementations of the same window method
    either agree to the last bit or one of them is wrong, so they are compared in full."""
    from aether_model.phy.passband import (
        AudioToBaseband,
        BasebandToAudio,
        band_limit_taps,
        interpolation_taps,
    )

    n = 2048
    baseband = passband_input(n)
    audio = BasebandToAudio(WIDE_2300).process(baseband)
    back = AudioToBaseband(WIDE_2300).process(audio)
    # the receive mixer moved to a peer's offset partway through (ADR-0079)
    moved = AudioToBaseband(WIDE_2300)
    half = len(audio) // 2
    first = moved.process(audio[:half])
    moved.offset_hz = MOVED_OFFSET_HZ
    back_moved = np.concatenate((first, moved.process(audio[half:])))
    return {
        "band_limit_taps": [float(x) for x in band_limit_taps(WIDE_2300)],
        "resample_taps": [float(x) for x in interpolation_taps(WIDE_2300)],
        "tx_delay_samples": BasebandToAudio(WIDE_2300).tx_delay_samples,
        "rx_delay_samples": AudioToBaseband(WIDE_2300).rx_delay_samples,
        "n_samples": n,
        "stride": 37,
        "audio_out": [float(x) for x in audio[::37]],
        "baseband_back": complex_list(back[::37]),
        "moved_after_audio": half,
        "moved_offset_hz": MOVED_OFFSET_HZ,
        "baseband_moved": complex_list(back_moved[::37]),
    }


def blanker_input(n: int) -> NDArray[np.complex128]:
    """A deterministic test signal for the blanker: silence, then a burst with peaks, with
    impulses of known size dropped into both.

    Closed form rather than random, so the Rust side can build the same samples. The burst
    has a peaky envelope on purpose — the blanker's whole job is to tell a peak that belongs
    to the signal from one that does not."""
    k = np.arange(n)
    envelope = np.where(k < n // 4, 0.02, 1.0)  # an abrupt onset, as a burst on a quiet band
    phase = 2 * np.pi * (0.031 * k + 0.7 * np.sin(2 * np.pi * 0.0013 * k))
    peaks = 1.0 + 0.8 * np.cos(2 * np.pi * 0.0071 * k) + 0.5 * np.cos(2 * np.pi * 0.017 * k)
    x = envelope * peaks * np.exp(1j * phase)
    for index, size in ((n // 8, 30.0), (n // 2, 50.0), (3 * n // 4, 8.0)):
        x[index] = size * np.exp(1j * index)
    return np.asarray(x, dtype=np.complex128)


def blanker_case() -> dict[str, object]:
    """The impulse blanker, offline and streaming.

    The blanker decides which samples to throw away, so what matters is *which* — an
    implementation that blanks a different set is a different receiver. The blanked indices
    are therefore compared exactly, and the envelope estimate behind them to a tolerance."""
    from aether_model.phy.blanker import NoiseBlanker, StreamingBlanker

    n = 8192
    x = blanker_input(n)
    blanker = NoiseBlanker()
    result = blanker.process(x)

    streamed: dict[str, object] = {}
    for block in (683, 4096):
        sb = StreamingBlanker()
        pieces = [sb.process(x[i : i + block]) for i in range(0, n, block)]
        out = np.concatenate([*pieces, sb.flush()])
        streamed[str(block)] = {
            "latency_samples": sb.latency_samples,
            "blanked": [int(i) for i in np.flatnonzero(out == 0)],
        }

    return {
        "threshold_sigma": blanker.threshold_sigma,
        "window": blanker.window,
        "segment_span": blanker.segment_span,
        "robust_span_samples": blanker.robust_span_samples,
        "n_samples": n,
        "stride": 53,
        "envelope_rms": [float(v) for v in blanker.envelope_rms(x)[::53]],
        "blanked": [int(i) for i in np.flatnonzero(result.blanked)],
        "streaming": streamed,
    }


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--out", default="core/aether-phy/tests/data/phy_vectors.json")
    args = ap.parse_args()

    document = {
        "note": "Generated by tools/make_phy_vectors.py from the Python reference model. "
        "Integer-valued fields are exact; LLRs are floating point and are compared to a "
        "tolerance by the Rust side.",
        "llr_tolerance": 1e-9,
        "symbol_tolerance": 1e-12,
        "waveform": waveform_case(),
        "layouts": layout_cases(),
        "modes": mode_cases(),
        "constellations": constellation_cases(),
        "interleaver": interleaver_cases(),
        "codec": codec_cases(),
        "waveform_frames": waveform_cases(),
        "passband": passband_case(),
        "blanker": blanker_case(),
        "tone_frames": tone_frame_cases(),
        "tone_receive": tone_receive_cases(),
        "tone_faded": tone_faded_cases(),
        "tone_filtered": tone_filtered_cases(),
        "tone_echo": tone_echo_cases(),
        "tone_counted_frames": tone_counted_frame_cases(),
        "tone_counted_receive": tone_counted_receive_cases(),
        "tone_after_silence": tone_after_silence_cases(),
        "ofdm_receive": ofdm_receive_cases(),
        "ofdm_receive_tolerance": 1e-9,
        "tone_sample_tolerance": 1e-9,
        "tone_llr_tolerance": 1e-6,
    }
    out = Path(args.out)
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps(document, indent=1) + "\n", encoding="utf-8", newline="\n")
    counts = {k: len(v) for k, v in document.items() if isinstance(v, list)}
    print(f"wrote {out} ({counts})")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
