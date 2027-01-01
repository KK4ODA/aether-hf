"""ARSFI's IONOS channel between virtual audio cables in real time, for sound-card modems.

    python bench/ab/ionos_cable.py --a-tx "CABLE-A Output" --b-rx "CABLE-B Input"
                                   --b-tx "CABLE-C Output" --a-rx "CABLE-D Input"
                                   --profile MPG --snr 20 --signal-dbfs -15
                                   [--seed 1] [--duration 0] [--report run.json]

The scripted ARSFI screen (``bench/arsfi/``) runs the IONOS firmware inside the scenario
harness, in lockstep with two Aether daemons. VARA HF and ARDOP take their audio from sound
cards, so this runs the same firmware, through the same helper (``bench/arsfi/ionos-stream``,
``cargo build --release`` in its folder) and the same path class (``channel_server.IonosPath``),
between four virtual cables in real time: what modem A plays into its transmit cable comes out
faded and noisy in modem B's receive cable, each direction with its own seed.

The noise is set once, from the sender's expected level: its mean square at the cable
(``--signal-dbfs``, RMS in dBFS) times the profile's calibrated mean gain
(``bench/arsfi/calibration.json``) over the S:N asked. Each direction then measures what its
receiver met as Appendix A2 does (the signal with the noise off, over the blocks the sender
radiated whole, and the noise with the signal muted, both through 300-3300 Hz), and prints it;
``--report`` writes it as JSON. How each modem's level is found is the method's business, not
this tool's.
"""

from __future__ import annotations

import argparse
import json
import sys
import time
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))

from channel_cable import AUDIO_RATE, Direction, find_device, list_devices  # noqa: E402
from channel_server import TICK, IonosPath  # noqa: E402

sys.path.insert(0, str(ROOT / "bench" / "open"))
from txstats import TxStats  # noqa: E402

CALIBRATION = ROOT / "bench" / "arsfi" / "calibration.json"


class IonosCable:
    """``IonosPath`` with the attributes ``channel_cable.Direction`` reads for its status line."""

    def __init__(self, profile: str, noise_power: float | None, seed: int) -> None:
        path: dict[str, object] = {"ionos": profile}
        if noise_power is not None:
            path["noise_power"] = noise_power
        self.path = IonosPath(path, seed)
        self.noise_dbfs_3k = self.path.noise_dbfs_3k
        self.reference_dbfs = float("nan")
        self.last_input_power = 0.0
        self.last_output_peak = 0.0
        self.tx_sum = 0.0
        self.tx_n = 0
        self.tx_peak = 0.0
        self.stats = TxStats()

    def process(self, audio: np.ndarray) -> np.ndarray:
        if len(audio) != TICK:
            raise ValueError(f"blocks of {TICK} samples only")
        self.last_input_power = float(np.mean(np.square(audio))) / 2.0
        self.stats.feed(audio)
        if self.last_input_power > TX_ACTIVE:
            self.tx_sum += float(np.dot(audio, audio))
            self.tx_n += len(audio)
            self.tx_peak = max(self.tx_peak, float(np.max(np.abs(audio))))
        out = self.path.process(audio)
        self.last_output_peak = float(np.max(np.abs(out)))
        return out

    def sent(self) -> dict:
        """The sender's audio at the cable, before the channel: its peak and its mean square
        over the blocks it was on (above ``TX_ACTIVE``), so a trial can be read at equal peak
        power as well as at A2's mean-square S:N."""
        if not self.tx_n:
            return {
                "tx_peak_dbfs": None,
                "tx_rms_dbfs": None,
                "tx_papr_db": None,
                "open_benchmark": self.stats.summary(),
            }
        rms = 10 * np.log10(self.tx_sum / self.tx_n)
        peak = 20 * np.log10(self.tx_peak) if self.tx_peak > 0 else float("-inf")
        return {
            "tx_peak_dbfs": round(float(peak), 2),
            "tx_rms_dbfs": round(float(rms), 2),
            "tx_papr_db": round(float(peak - rms), 2),
            "open_benchmark": self.stats.summary(),
        }


TX_ACTIVE = 1e-6
"""A block whose mean square is over -60 dBFS counts as the sender being on."""


def noise_for(profile: str, snr_db: float, signal_dbfs: float) -> float:
    """The noise's mean square in 300-3300 Hz that puts the faded signal ``snr_db`` above it."""
    gain_db = json.loads(CALIBRATION.read_text(encoding="utf-8"))["gain"][profile]["gain_db"]
    return 10.0 ** ((signal_dbfs + gain_db - snr_db) / 10.0)


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--list-devices", action="store_true")
    ap.add_argument("--a-tx", help="capture device: what modem A transmits into")
    ap.add_argument("--a-rx", help="playback device: what modem A receives from")
    ap.add_argument("--b-tx", help="capture device: what modem B transmits into")
    ap.add_argument("--b-rx", help="playback device: what modem B receives from")
    ap.add_argument("--profile", choices=("WGN", "MPG", "MPM", "MPP"), default="WGN")
    ap.add_argument("--snr", type=float, help="dB, A2's S:N; leave out for no noise")
    ap.add_argument("--signal-dbfs", type=float, default=-15.0, help="the senders' RMS")
    ap.add_argument("--seed", type=int, default=1)
    ap.add_argument("--return-seed", type=int, help="B to A's seed; default --seed + 1000")
    ap.add_argument("--duration", type=float, default=0.0, help="seconds; 0 runs until Ctrl-C")
    ap.add_argument("--report", type=Path, help="write each direction's measured S:N here")
    ap.add_argument("--stop-file", type=Path, help="end, and write the report, when it appears")
    args = ap.parse_args()

    if args.list_devices:
        list_devices()
        return 0
    if None in (args.a_tx, args.a_rx, args.b_tx, args.b_rx):
        sys.exit("all four devices are needed: --a-tx --a-rx --b-tx --b-rx")
    noise = None if args.snr is None else noise_for(args.profile, args.snr, args.signal_dbfs)
    a_to_b = Direction(
        "A to B",
        find_device(args.a_tx, "input"),
        find_device(args.b_rx, "output"),
        IonosCable(args.profile, noise, args.seed),  # type: ignore[arg-type]
    )
    b_to_a = Direction(
        "B to A",
        find_device(args.b_tx, "input"),
        find_device(args.a_rx, "output"),
        IonosCable(
            args.profile, noise, args.seed + 1000 if args.return_seed is None else args.return_seed
        ),  # type: ignore[arg-type]
    )
    print(
        f"IONOS {args.profile}, S:N {'off' if noise is None else f'{args.snr:+.1f} dB'}, "
        f"senders at {args.signal_dbfs:.1f} dBFS RMS, {TICK / AUDIO_RATE * 1000:.0f} ms blocks",
        flush=True,
    )
    started = time.monotonic()
    a_to_b.start(TICK)
    b_to_a.start(TICK)
    try:
        while True:
            time.sleep(1.0)
            elapsed = time.monotonic() - started
            for d in (a_to_b, b_to_a):
                m = d.channel.path.measured()  # type: ignore[attr-defined]
                print(
                    f"{elapsed:6.0f} s  {d.label}: S:N met {m['snr_db']} dB over "
                    f"{m['signal_s']} s  over/under {d.overflows}/{d.underflows}",
                    flush=True,
                )
            if args.duration and elapsed >= args.duration:
                break
            if args.stop_file and args.stop_file.exists():
                break
    except KeyboardInterrupt:
        pass
    finally:
        a_to_b.stop()
        b_to_a.stop()
    report = {
        "profile": args.profile,
        "snr_asked_db": args.snr,
        "signal_dbfs": args.signal_dbfs,
        "seed": args.seed,
        "seconds": round(time.monotonic() - started, 1),
        "a_to_b": {**a_to_b.channel.path.measured(), **a_to_b.channel.sent()},  # type: ignore[attr-defined]
        "b_to_a": {**b_to_a.channel.path.measured(), **b_to_a.channel.sent()},  # type: ignore[attr-defined]
        "over_under": [a_to_b.overflows, a_to_b.underflows, b_to_a.overflows, b_to_a.underflows],
    }
    for d in (a_to_b, b_to_a):
        d.channel.path.proc.kill()  # type: ignore[attr-defined]
    if args.report:
        args.report.write_text(json.dumps(report, indent=1) + "\n", encoding="utf-8")
    print(json.dumps(report), flush=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
