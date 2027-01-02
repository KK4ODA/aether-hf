"""Generate the trace vectors that check the port of protocol 8's engine (ADR-0069 step 2).

    python tools/make_granted_vectors.py [--out core/aether-link/tests/data/granted_vectors.json]

The model's :class:`~aether_model.link.granted.GrantedEngine` runs sessions through
:class:`~aether_model.link.sim.TwoStationSim` — clean and weak, both airs, fading, outages,
false detections, late decodes and late keying, aborts, probes, identifiers, the Test's ladder —
and every input each engine is handed is recorded: the commands, the ticks, every frame with
every decode the engine asked of it, and every action it drained. ``tests/granted_vectors.rs``
hands the Rust engine the same inputs, answers its decodes from the record, and compares every
action and, after every input, what the engine says of itself. The engine's random draws are
the same in both (``granted.Draws``), so nothing is left to chance.

Floats are written as Python writes them, the shortest text that reads back as the same double,
and the Rust side parses them exactly (``serde_json``'s ``float_roundtrip``): an input a hair off
could tip a comparison the engine makes to a microsecond. Every payload is written once, in a
table, and referred to by its place in it. Regenerate only for a deliberate change to the model
engine; a mismatch otherwise is a bug in the port. ``tools/check_vectors.py`` compares a fresh
file with the committed one within a float tolerance: the fading pipe and the station model's
latencies go through a C library's ``log`` and ``exp``, whose last bit differs between platforms.
"""

from __future__ import annotations

import argparse
import json
import math
import random
import sys
from collections.abc import Callable
from dataclasses import replace
from pathlib import Path
from typing import Any

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "model"))

from aether_model.fm import air as fm_air
from aether_model.frame.modes import NARROW, WIDE, AirInterface
from aether_model.link import bpsk_air
from aether_model.link.fading import FadingPipe
from aether_model.link.frames import (
    CAP_CHAT,
    CAP_FAST,
    PROTOCOL_VERSION,
    DataKind,
    GrantFrame,
    GrantKind,
    IdentFrame,
    decode_data,
    identification_frames,
    is_identification,
)
from aether_model.link.granted import Deliver, Event, GrantConfig, GrantedEngine, State, Transmit
from aether_model.link.harness import bandwidth_capabilities, phy_timing
from aether_model.link.phy import Container, PhyTiming, TxFrame
from aether_model.link.sim import SimFrame, TwoStationSim
from aether_model.waveform import WaveformParams


def bits(x: float | None) -> float | None:
    """A float as the file holds it; ``None`` stays ``None``."""
    return None if x is None else float(x)


class Blobs:
    """Every payload once: a transmitted frame's bytes come back as the other station's decode,
    and a session's data as its delivery."""

    def __init__(self) -> None:
        self.table: list[str] = []
        self._index: dict[bytes, int] = {}

    def __call__(self, data: bytes) -> int:
        data = bytes(data)
        if data not in self._index:
            self._index[data] = len(self.table)
            self.table.append(data.hex())
        return self._index[data]


BLOBS = Blobs()


def timing_doc(t: PhyTiming) -> dict[str, Any]:
    caps = t.data_capacity or {}
    thresholds = t.mode_threshold_db or {}
    controls = t.control_threshold_db
    echo = t.echo_limit or {}
    return {
        "data_frame_s": bits(t.data_frame_s),
        "control_frame_s": bits(t.control_frame_s),
        "turnaround_s": bits(t.turnaround_s),
        "detect_latency_s": bits(t.detect_latency_s),
        "tx_latency_s": bits(t.tx_latency_s),
        "preamble_detect_s": bits(t.preamble_detect_s),
        "data_capacity": [caps[m] for m in sorted(caps)],
        "mode_threshold_db": [bits(thresholds[m]) for m in sorted(thresholds)],
        "floor_data_frame_s": bits(t.floor_data_frame_s),
        "floor_control_frame_s": bits(t.floor_control_frame_s),
        "floor_modes": t.floor_modes,
        "control_threshold_db": None
        if controls is None
        else [bits(controls[False]), bits(controls[True])],
        "floor_preamble_detect_s": bits(t.floor_preamble_detect_s),
        # FM's level ladder before a call and an acceptance (ADR-0117); HF's is not written
        **({"call_lead_s": bits(t.call_lead_s)} if t.call_lead_s else {}),
        "echo_limit": [bits(echo.get(m)) for m in sorted(thresholds)] if echo else [],
        # how many rungs every station of the air has (ADR-0165); the 500 Hz air's is not written
        **({} if t.common_modes is None else {"common_modes": t.common_modes}),
        # the grid twins' capacities and R1's length (ADR-0170); an air without them writes none
        **(
            {"grid_capacity": [t.grid_capacity.get(m, 0) for m in sorted(thresholds)]}
            if t.grid_capacity
            else {}
        ),
        **({} if t.reply_control_s is None else {"reply_control_s": bits(t.reply_control_s)}),
    }


def config_doc(c: GrantConfig) -> dict[str, Any]:
    if c.rate:
        raise ValueError("the vectors use the rate controller's defaults")
    doc = {
        "max_data_frames": c.max_data_frames,
        "max_burst_s": bits(c.max_burst_s),
        "max_retries": c.max_retries,
        "call_tries": c.call_tries,
        "quick_first_tries": c.quick_first_tries,
        "call_pause_s": bits(c.call_pause_s),
        "call_jitter_s": bits(c.call_jitter_s),
        "call_answer_margin_db": bits(c.call_answer_margin_db),
        "disc_retries": c.disc_retries,
        "disc_patience_exchanges": bits(c.disc_patience_exchanges),
        "disc_patience_s": bits(c.disc_patience_s),
        "disc_drain_s": bits(c.disc_drain_s),
        "leave_repeats": c.leave_repeats,
        "reply_wait_s": bits(c.reply_wait_s),
        "reply_quiet_s": bits(c.reply_quiet_s),
        "answer_floor_margin_db": bits(c.answer_floor_margin_db),
        "family_readings": c.family_readings,
        "link_timeout_s": bits(c.link_timeout_s),
        "link_timeout_exchanges": bits(c.link_timeout_exchanges),
        "unheard_caller_s": bits(c.unheard_caller_s),
        "unheard_caller_exchanges": bits(c.unheard_caller_exchanges),
        "initial_mode": c.initial_mode,
        "max_mode": c.max_mode,
        "ceiling": c.ceiling,
        "silence_step": c.silence_step,
        "max_combines": c.max_combines,
        "reencode_early_after": c.reencode_early_after,
        "reencode_hopeless_db": bits(c.reencode_hopeless_db),
        "capabilities": c.capabilities,
        # an FM air's own protocol (ADR-0119 §2.4); HF's is not written, so its sessions stay
        # byte for byte
        **({} if c.protocol == PROTOCOL_VERSION else {"protocol": c.protocol}),
        "first_grant": c.first_grant,
        "first_grant_predicted": c.first_grant_predicted,
        "window_doublings": c.window_doublings,
        "elide": c.elide,
        "header_above_recommendation": c.header_above_recommendation,
        "turnaround_s": bits(c.turnaround_s),
        "identifier_s": bits(c.identifier_s),
        "identifiers": {call: bits(s) for call, s in sorted(c.identifiers.items())},
        # ADR-0127: said only when not Morse, so the sessions before it stay byte for byte
        **({} if c.identify_by == "morse" else {"identify_by": c.identify_by}),
        "answer_gap_s": bits(c.answer_gap_s),
        "floor_answer_memory": c.floor_answer_memory,
        "hold_unknown": bool(c.hold_unknown),
        "decode_budget_s": [bits(x) for x in c.decode_budget_s],
        "key_s": bits(c.key_s),
        "guard_s": bits(c.guard_s),
        "slack_s": bits(c.slack_s),
        "levels_s": [bits(x) for x in c.levels_s],
        "open_window_s": [bits(x) for x in c.open_window_s],
        "keepalive_s": bits(c.keepalive_s),
        "silence_levels_after": c.silence_levels_after,
        "on_time_to_lower": c.on_time_to_lower,
        "need_ease_after": c.need_ease_after,
    }
    return doc


def tx_frame_doc(f: TxFrame) -> dict[str, Any]:
    return {
        "control": f.container is Container.CONTROL,
        "payload": BLOBS(f.payload),
        "mode": f.mode,
        "rv": f.rv,
        "floor": f.floor,
        "follows": f.follows,
        # a level only where one was set (ADR-0117): HF's frames all go at the drive level, and
        # their documents stay as they were
        **({"level_qdb": f.level_qdb} if f.level_qdb else {}),
        # a digipeater's relay (ADR-0152) only where it is one
        **({"relay": True} if f.relay else {}),
        # protocol 14's (ADR-0170) only where set: a grid twin, the reply frame R1
        **({"grid": True} if f.grid else {}),
        **({"r1": True} if f.r1 else {}),
    }


def action_doc(a: object) -> dict[str, Any]:
    if isinstance(a, Transmit):
        return {
            "transmit": [tx_frame_doc(f) for f in a.frames],
            "duration_s": bits(a.duration_s),
            "cause": getattr(a, "cause", ""),
            "not_after": bits(getattr(a, "not_after", None)),
            "not_before": bits(getattr(a, "not_before", None)),
            "identifier_s": bits(getattr(a, "identifier_s", 0.0)),
            **({"ident_frames": a.ident_frames} if getattr(a, "ident_frames", 0) else {}),
            **({"lead_s": bits(a.lead_s)} if getattr(a, "lead_s", 0.0) else {}),
            "listen_first": bool(getattr(a, "listen_first", False)),
        }
    if isinstance(a, Deliver):
        return {"deliver": BLOBS(a.data)}
    if isinstance(a, Event):
        return {"event": a.name, "detail": a.detail}
    raise TypeError(f"unknown action {a!r}")


def digest(e: GrantedEngine) -> dict[str, Any]:
    """What the engine says of itself — compared after every input, so a port that goes wrong
    is caught at the input it went wrong on."""
    out = {
        "state": e.state.value,
        "role": e.role.value,
        "session": e.session,
        "level": e.level,
        "current_mode": e.current_mode,
        "tx_pending": e.tx_pending_bytes,
        "tx_undelivered": e.tx_undelivered_bytes,
        # what the last session ended without delivering (ADR-0135 §7)
        "ended_undelivered": e.ended_undelivered,
        # the session's rate and how long the queue would take at it (ADR-0134 §6, ADR-0135)
        "session_rate": bits(e.session_rate),
        "queue_finish_s": bits(e.queue_finish_s),
        "next_deadline": bits(e.next_deadline()),
        "connect_tries": e.connect_tries,
        "probing": e.probing,
        "peer_snr_db": bits(e.peer_snr_db),
        "echo": bits(e.echo),
        "identifier_owed": e.identifier_owed,
        "measuring": e.measuring,
        "last_data": None if e.last_data is None else vars(e.last_data),
        "stats": dict(vars(e.stats)),
    }
    # the families the rate controller prices exchanges by, as the engine last told it, and how
    # many frames of its last transmission the other station said it never detected (ADR-0099)
    out["families"] = None if e.rate.families is None else list(e.rate.families)
    out["peer_missed"] = e.peer_missed
    if e.call_held is not None:
        out["call_held"] = e.call_held  # a call waiting for the last session's sign-off
    if e.signing_off:
        out["signing_off"] = True
    if e.relayed:
        out["relayed"] = True  # a session through a digipeater (ADR-0152)
    if e.peer_capabilities & CAP_CHAT:
        out["peer_chat"] = True  # the other station speaks Aether Chat (ADR-0155)
    if e.expects_grid or e.grid_tx:
        # what the station asked for and what it sends in (ADR-0170)
        out["grid"] = [e.expects_grid, e.grid_tx]
    return out


class _Proxy:
    """A frame handed to the engine, its every decode recorded."""

    def __init__(self, frame: Any, calls: list[dict[str, Any]]) -> None:
        self._frame = frame
        self._calls = calls
        for name in ("container", "mode", "rv", "snr_db", "trusted", "t_start", "t_end", "floor"):
            setattr(self, name, getattr(frame, name))
        self.follows = getattr(frame, "follows", None)
        self.echo = getattr(frame, "echo", None)
        self.relay = getattr(frame, "relay", False)
        self.grid = getattr(frame, "grid", False)
        self.doppler_hz = getattr(frame, "doppler_hz", None)

    def decode(self, buffer: object | None = None) -> tuple[bytes | None, object]:
        payload, out = self._frame.decode(buffer)
        self._calls.append(
            {
                "in": None if buffer is None else bits(float(buffer)),  # type: ignore[arg-type]
                "payload": None if payload is None else BLOBS(payload),
                "out": bits(float(out)),  # type: ignore[arg-type]
            }
        )
        return payload, out


class Recorder:
    """Every input of one engine, and every action it drained, in order."""

    def __init__(self, engine: GrantedEngine, seed: int) -> None:
        self.engine = engine
        self.seed = seed
        self.call = engine.my_call
        self.timing = timing_doc(engine.timing)
        self.config = config_doc(engine.cfg)
        self.trace: list[dict[str, Any]] = []
        self._said: dict[str, Any] | None = None
        for name, encode in INPUTS.items():
            self._wrap(name, encode)
        drain = engine.drain

        def drained() -> list[Any]:
            out = drain()
            if out:
                self.trace.append({"drain": [action_doc(a) for a in out]})
            return out

        engine.drain = drained  # type: ignore[method-assign]

    def _wrap(self, name: str, encode: Callable[..., dict[str, Any]]) -> None:
        method = getattr(self.engine, name)

        def wrapped(*args: Any, **kw: Any) -> Any:
            entry: dict[str, Any] = {"in": name}
            if name == "on_frame":
                frame, now = args
                calls: list[dict[str, Any]] = []
                entry["frame"] = frame_doc(frame, calls)
                entry["now"] = bits(now)
                result = method(_Proxy(frame, calls), now)
            else:
                entry.update(encode(*args, **kw))
                result = method(*args, **kw)
            if name == "take_ladder":
                entry["rungs"] = [
                    {
                        "mode": r.mode,
                        "frames": r.frames,
                        "decoded": r.decoded,
                        "snr_db": bits(r.snr_db),
                    }
                    for r in result
                ]
            # what the engine says of itself, written when it changes: the replay compares it
            # after every input, the last one written standing until the next
            said = digest(self.engine)
            if said != self._said:
                entry["after"] = said
                self._said = said
            self.trace.append(entry)
            return result

        setattr(self.engine, name, wrapped)

    def doc(self) -> dict[str, Any]:
        return {
            "call": self.call,
            "seed": self.seed,
            "timing": self.timing,
            "config": self.config,
            "trace": self.trace,
        }


class DigiRecorder:
    """Every input of a digipeater (ADR-0152), and every action it drained, in order: the
    replay of `granted_vectors.rs` hands the port the same and compares."""

    INPUTS = ("tick", "on_frame", "on_preamble", "on_tx_done", "on_tx_cut_unread", "on_tx_dropped")

    def __init__(self, digi: Any) -> None:
        self.digi = digi
        self.call = digi.my_call
        self.timing = timing_doc(digi.timing)
        self.config = config_doc(digi.cfg)
        self.trace: list[dict[str, Any]] = []
        self._depth = 0
        self._said: dict[str, Any] | None = None
        for name in self.INPUTS:
            self._wrap(name)
        drain = digi.drain

        def drained() -> list[Any]:
            out = drain()
            if out:
                self.trace.append({"drain": [self._action(a) for a in out]})
            return out

        digi.drain = drained

    def _wrap(self, name: str) -> None:
        method = getattr(self.digi, name)

        def wrapped(*args: Any) -> Any:
            if self._depth:
                return method(*args)  # the digipeater calling itself: not an input
            entry: dict[str, Any] = {"in": name}
            self._depth += 1
            try:
                if name == "on_frame":
                    frame, now = args
                    calls: list[dict[str, Any]] = []
                    entry["frame"] = frame_doc(frame, calls)
                    entry["now"] = bits(now)
                    result = method(_Proxy(frame, calls), now)
                else:
                    entry["now"] = bits(args[0])
                    if name == "on_preamble":
                        entry["t_start"] = bits(args[0])
                        entry["now"] = bits(args[1])
                    result = method(*args)
            finally:
                self._depth -= 1
            said = {
                "relayed": self.digi.relayed,
                "dropped": self.digi.dropped,
                "next_deadline": bits(self.digi.next_deadline()),
            }
            if said != self._said:
                entry["after"] = said
                self._said = said
            self.trace.append(entry)
            return result

        setattr(self.digi, name, wrapped)

    @staticmethod
    def _action(a: Any) -> dict[str, Any]:
        if isinstance(a, Event):
            return {"event": a.name, "detail": a.detail}
        return {
            "relay": [tx_frame_doc(f) for f in a.frames],
            "offsets": [bits(o) for o in a.offsets],
            "duration_s": bits(a.duration_s),
            "not_before": bits(a.not_before),
            "not_after": bits(a.not_after),
            "lead_s": bits(a.lead_s),
        }

    def doc(self) -> dict[str, Any]:
        return {
            "call": self.call,
            "digipeater": True,
            "timing": self.timing,
            "config": self.config,
            "trace": self.trace,
        }


def frame_doc(frame: Any, calls: list[dict[str, Any]]) -> dict[str, Any]:
    return {
        "control": frame.container is Container.CONTROL,
        "mode": frame.mode,
        "floor": frame.floor,
        "rv": frame.rv,
        "snr_db": bits(frame.snr_db),
        "trusted": frame.trusted,
        "follows": getattr(frame, "follows", None),
        "echo": bits(getattr(frame, "echo", None)),
        "t_start": bits(frame.t_start),
        "t_end": bits(frame.t_end),
        **({"relay": True} if getattr(frame, "relay", False) else {}),
        **({"grid": True} if getattr(frame, "grid", False) else {}),
        **(
            {}
            if getattr(frame, "doppler_hz", None) is None
            else {"doppler_hz": bits(frame.doppler_hz)}
        ),
        "decodes": calls,
    }


INPUTS: dict[str, Callable[..., dict[str, Any]]] = {
    "connect": lambda remote, as_call=None, heard_db=None, call_s=None, tries=None, via=None: {
        "remote": remote,
        "as": as_call,
        **({} if heard_db is None else {"heard": bits(heard_db)}),
        **({} if call_s is None else {"call_s": bits(call_s)}),
        **({} if tries is None else {"tries": tries}),
        **({} if via is None else {"via": via}),
    },
    "probe": lambda remote, as_call=None: {"remote": remote, "as": as_call},
    "disconnect": lambda drain_s=None: {"drain_s": bits(drain_s)},
    "abort": lambda: {},
    "send": lambda data: {"data": BLOBS(data)},
    "set_callsigns": lambda calls: {"calls": list(calls)},
    "set_identifier_s": lambda seconds: {"seconds": bits(seconds)},
    "set_identifiers": lambda lengths: {
        "lengths": {call: bits(s) for call, s in sorted(lengths.items())}
    },
    "set_answer_gap": lambda seconds: {"seconds": bits(seconds)},
    "pin_mode": lambda mode, body_bytes=None: {"mode": mode, "body": body_bytes},
    "set_data_level": lambda level_qdb: {"level_qdb": level_qdb},
    "measure": lambda mode, frames: {"mode": mode, "frames": frames},
    "take_ladder": lambda: {},
    "set_ceiling": lambda rung: {"rung": rung},
    "set_max_burst_s": lambda seconds: {"seconds": bits(seconds)},
    "set_max_mode": lambda rung: {"rung": rung},
    "tick": lambda now: {"now": bits(now)},
    "on_frame": lambda frame, now: {},  # handled in the wrapper
    "on_preamble": lambda t_start, now, frame_s=None: {
        "t_start": bits(t_start),
        "now": bits(now),
        "frame_s": bits(frame_s),
    },
    "on_tx_done": lambda now, frames_end=None: {"now": bits(now), "frames_end": bits(frames_end)},
    "on_tx_dropped": lambda now: {"now": bits(now)},
    "on_tx_cut_unread": lambda now: {"now": bits(now)},
    "on_tx_delayed": lambda seconds: {"seconds": bits(seconds)},
}


# ── the sessions ──────────────────────────────────────────────────────


def common_capabilities(params: WaveformParams) -> int:
    """A station's capability byte without the fast session (ADR-0165): what the sessions from
    before it run with, so that their every action stays what it was and shows what a station of
    this version does with an earlier one."""
    return bandwidth_capabilities(params) & ~CAP_FAST


def _pair(
    air: AirInterface,
    *,
    latency: float = 0.0,
    seeds: tuple[int, int] = (11, 12),
    sender: dict[str, Any] | None = None,
    fast: tuple[bool, bool] = (False, False),
    **cfg: Any,
) -> tuple[GrantedEngine, GrantedEngine, Recorder, Recorder]:
    """Two stations on ``air``, configured alike but for ``sender``: the caller's own; ``fast``:
    whether the caller, the called station, offers the fast session (ADR-0165)."""
    timing = replace(phy_timing(air.params), tx_latency_s=latency)

    def config(offers: bool, **own: Any) -> GrantConfig:
        return GrantConfig(
            capabilities=(bandwidth_capabilities if offers else common_capabilities)(air.params),
            max_mode=air.n_rungs - 1,
            max_burst_s=26.0,
            **{**cfg, **own},
        )

    a = GrantedEngine("W4ODA", timing, config(fast[0], **(sender or {})), seed=seeds[0])
    b = GrantedEngine("KK4XYZ", timing, config(fast[1]), seed=seeds[1])
    return a, b, Recorder(a, seeds[0]), Recorder(b, seeds[1])


def _message(rng: random.Random, n: int) -> bytes:
    return bytes(rng.randrange(256) for _ in range(n))


def _station_model(rng: random.Random, timing: PhyTiming) -> dict[str, Any]:
    def latency(_rx: int, _frame: TxFrame, _end: float) -> float:
        return 0.12 + rng.expovariate(1.0 / 0.08)

    return {
        "key_lead": lambda _who: rng.uniform(0.0, 0.35),
        "decode_latency": latency,
        "rx_recovery_s": (0.1, 0.1),
        "phantoms_per_min": 3.0,
        "phantom_trusted": 0.1,
    }


def _exchange(
    sim: TwoStationSim,
    a: GrantedEngine,
    b: GrantedEngine,
    to_b: bytes,
    to_a: bytes,
    until: float = 900.0,
    during: Callable[[float], None] | None = None,
) -> None:
    a.connect(b.my_call)
    a.send(to_b)
    b.send(to_a)
    done = False
    t = 0.0
    while t < until:
        t += 5.0
        sim.run(until=t)
        if during is not None:
            during(t)
        if not done and sim.delivered(1) == to_b and sim.delivered(0) == to_a:
            done = True
            a.disconnect()
        idle = a.state.value == "idle" and b.state.value == "idle"
        if done and idle and not (a.identifier_owed or b.identifier_owed):
            sim.run(until=t + 15.0)  # the closing identifiers go on the air
            break


def _fading(air: AirInterface, channel: str, seed: int) -> FadingPipe:
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    from bench_link import FADING_CSV, fading_pipe

    return fading_pipe(Path(FADING_CSV), air, channel, seed)


def clean_wide() -> list[Recorder]:
    a, b, ra, rb = _pair(WIDE)
    rng = random.Random(1)
    sim = TwoStationSim(a, b, snr_db=12.0, seed=1)
    _exchange(sim, a, b, _message(rng, 3000), _message(rng, 600))
    return [ra, rb]


def chat_capability(caller: bool, called: bool, seed: int) -> Callable[[], list[Recorder]]:
    """The chat capability (ADR-0155): bit 6 of the call's capability byte and bit 0 of the
    acceptance's byte 1, each station learning the other's from the frame it decoded."""

    def run() -> list[Recorder]:
        timing = phy_timing(WIDE.params)

        def config(chat: bool) -> GrantConfig:
            return GrantConfig(
                capabilities=common_capabilities(WIDE.params) | (CAP_CHAT if chat else 0),
                max_mode=WIDE.n_rungs - 1,
                max_burst_s=26.0,
            )

        a = GrantedEngine("W4ODA", timing, config(caller), seed=seed)
        b = GrantedEngine("KK4XYZ", timing, config(called), seed=seed + 1)
        ra, rb = Recorder(a, seed), Recorder(b, seed + 1)
        rng = random.Random(seed)
        sim = TwoStationSim(a, b, snr_db=8.0, seed=seed)
        _exchange(sim, a, b, _message(rng, 400), _message(rng, 100))
        return [ra, rb]

    return run


def fast_session(
    offers: tuple[bool, bool],
    snr: float,
    seed: int,
    to_b: int,
    to_a: int,
    channel: str | None = None,
) -> Callable[[], list[Recorder]]:
    """The fast session (ADR-0165): the dense rungs and transmissions of twelve frames between
    two stations that both offer them, and neither with one that does not."""

    def run() -> list[Recorder]:
        a, b, ra, rb = _pair(WIDE, latency=0.35, seeds=(seed, seed + 1), fast=offers)
        rng = random.Random(seed)
        fading = None if channel is None else _fading(WIDE, channel, seed)
        sim = TwoStationSim(a, b, snr_db=snr, seed=seed, fading=fading)
        _exchange(sim, a, b, _message(rng, to_b), _message(rng, to_a))
        return [ra, rb]

    return run


def grid_session(
    air: AirInterface, snr: float, doppler: float, seed: int, to_b: int, to_a: int
) -> Callable[[], list[Recorder]]:
    """Protocol 14's grid (ADR-0170): two fast stations whose LONG data frames read a Doppler
    pick of ``doppler``; at 3 Hz or less each asks for the grid, and the other sends its rungs
    with a twin there (and at 500 Hz may climb to the two rungs only the grid has)."""

    def run() -> list[Recorder]:
        a, b, ra, rb = _pair(air, latency=0.35, seeds=(seed, seed + 1), fast=(True, True))
        rng = random.Random(seed)
        sim = TwoStationSim(a, b, snr_db=snr, seed=seed, doppler_hz=doppler)
        _exchange(sim, a, b, _message(rng, to_b), _message(rng, to_a))
        return [ra, rb]

    return run


def weak_narrow() -> list[Recorder]:
    a, b, ra, rb = _pair(NARROW)
    rng = random.Random(2)
    sim = TwoStationSim(a, b, snr_db=-3.0, seed=2)
    _exchange(sim, a, b, _message(rng, 600), _message(rng, 150))
    return [ra, rb]


def fading_field(
    air: AirInterface, channel: str, snr: float, seed: int, size: int
) -> Callable[[], list[Recorder]]:
    def run() -> list[Recorder]:
        a, b, ra, rb = _pair(air, latency=0.35)
        rng = random.Random(seed)
        sim = TwoStationSim(
            a,
            b,
            snr_db=snr,
            seed=seed,
            fading=_fading(air, channel, seed),
            **_station_model(rng, a.timing),
        )
        _exchange(sim, a, b, _message(rng, size), _message(rng, size // 4))
        return [ra, rb]

    return run


def outage() -> list[Recorder]:
    a, b, ra, rb = _pair(WIDE)
    rng = random.Random(4)

    def schedule(t: float) -> float:
        return -60.0 if 30.0 <= t < 70.0 else 6.0

    sim = TwoStationSim(a, b, snr_schedule=schedule, seed=4)
    _exchange(sim, a, b, _message(rng, 4000), _message(rng, 800))
    return [ra, rb]


def dead_path() -> list[Recorder]:
    """A session whose path dies: no response at the master, a link timeout at the slave —
    each closing identifier on its own, the slave's listening first (ADR-0075)."""
    a, b, ra, rb = _pair(NARROW, identifier_s=4.0)

    def schedule(t: float) -> float:
        return 6.0 if t < 40.0 else -60.0

    sim = TwoStationSim(a, b, snr_schedule=schedule, seed=5)
    a.connect("KK4XYZ")
    a.send(b"z" * 3000)
    sim.run(until=1200.0)
    return [ra, rb]


def floor_memory() -> list[Recorder]:
    """The slave's short ordinary answers killed two times in three, its floor ones spared — a
    PACTOR station's bursts (10-step-3.md §3.4) — and the master asking for floor answers while
    any of its last four slots went silent."""
    a, b, ra, rb = _pair(NARROW, floor_answer_memory=4, hold_unknown=True)
    rng = random.Random(23)
    hits = random.Random(24)

    def bursts(frame: TxFrame) -> float:
        # a third of every frame lost, and two in three of the slave's ordinary answers
        if (
            frame.container is Container.CONTROL
            and not frame.floor
            and GrantFrame.decode(frame.payload).kind is GrantKind.ANSWER
        ):
            return -40.0 if hits.random() < 2 / 3 else 0.0
        return -40.0 if hits.random() < 1 / 3 else 0.0

    sim = TwoStationSim(a, b, snr_db=8.0, seed=23, frame_snr_offset=bursts)
    _exchange(sim, a, b, _message(rng, 2000), _message(rng, 300))
    return [ra, rb]


def cut_header() -> list[Recorder]:
    """The master's transmission cut a tenth into its header (10-step-3.md §3.6), then the
    abort: nothing was granted, and the DISC follows the cut. Then a watchdog-like cut of a
    header in a session that goes on: the master keys again at once."""
    a, b, ra, rb = _pair(WIDE)
    rng = random.Random(21)
    sim = TwoStationSim(a, b, snr_db=8.0, seed=21)
    a.connect("KK4XYZ")
    a.send(_message(rng, 6000))
    st = sim.st[0]

    def header_begun() -> None:
        t = start = sim.t
        while t < start + 200.0:
            t += 0.02
            sim.run(until=t)
            sim.t = max(sim.t, t)
            first = st.first_frame
            if (
                first is not None
                and first[2]
                and first[0] <= t < first[0] + 0.1 * (first[1] - first[0])
                and st.tx_end - t > 2.0
            ):
                return
        raise RuntimeError("no transmission with a header first")

    header_begun()
    sim.cut(0)
    sim.run(until=sim.t + 10.0)
    a.send(_message(rng, 6000))
    header_begun()
    sim.cut(0)
    a.abort()
    sim.run(until=sim.t + 60.0)
    return [ra, rb]


def aborts() -> list[Recorder]:
    """The master aborts mid-transfer and calls again; then the slave aborts, and the master
    closes the session for it. Both identify (ADR-0075)."""
    a, b, ra, rb = _pair(WIDE, identifier_s=5.0)
    rng = random.Random(6)
    sim = TwoStationSim(a, b, snr_db=8.0, seed=6)
    a.connect("KK4XYZ")
    a.send(_message(rng, 6000))
    sim.run(until=25.0)
    a.abort()
    sim.run(until=60.0)
    a.connect("KK4XYZ")
    a.send(_message(rng, 1000))
    b.send(_message(rng, 4000))
    sim.run(until=110.0)
    b.abort()
    sim.run(until=400.0)
    return [ra, rb]


def leaving() -> list[Recorder]:
    """Mid-transfer, the slave asks to close: its last words go, the master's queue does not;
    then, in a second session, both ask at once. Both identify at each end."""
    a, b, ra, rb = _pair(NARROW, identifier_s=3.5)
    rng = random.Random(41)
    sim = TwoStationSim(a, b, snr_db=2.0, seed=41)
    a.connect("KK4XYZ")
    sim.run(until=40.0)
    a.send(_message(rng, 3000))
    sim.run(until=70.0)
    b.send(_message(rng, 30))
    b.disconnect()
    sim.run(until=200.0)
    a.connect("KK4XYZ")
    sim.run(until=240.0)
    a.send(_message(rng, 3000))
    sim.run(until=270.0)
    a.disconnect()
    b.disconnect()
    sim.run(until=400.0)
    return [ra, rb]


def slow_drain() -> list[Recorder]:
    """A disconnect on a slow path with more queued than a minute carries (ADR-0072): the
    master's own, then — in a second session — the slave's, which the master's limit counts
    from the answer it read the request in. Each closes with what it left said."""
    a, b, ra, rb = _pair(NARROW)
    rng = random.Random(43)
    sim = TwoStationSim(a, b, snr_db=0.0, seed=43)
    a.connect("KK4XYZ")
    sim.run(until=40.0)
    a.send(_message(rng, 12000))
    sim.run(until=80.0)
    a.disconnect()
    sim.run(until=260.0)
    a.connect("KK4XYZ")
    sim.run(until=300.0)
    b.send(_message(rng, 12000))
    sim.run(until=340.0)
    b.disconnect()
    sim.run(until=560.0)
    return [ra, rb]


def probes() -> list[Recorder]:
    """Probes answered, across bandwidths, and unanswered; a call to nobody."""
    timing = phy_timing(WIDE.params)
    narrow = phy_timing(NARROW.params)
    a = GrantedEngine(
        "W4ODA",
        timing,
        GrantConfig(capabilities=common_capabilities(WIDE.params), max_mode=WIDE.n_rungs - 1),
        seed=21,
    )
    b = GrantedEngine(
        "KK4XYZ",
        narrow,
        GrantConfig(
            capabilities=bandwidth_capabilities(NARROW.params), max_mode=NARROW.n_rungs - 1
        ),
        seed=22,
    )
    ra, rb = Recorder(a, 21), Recorder(b, 22)
    sim = TwoStationSim(a, b, snr_db=4.0, seed=7)
    a.probe("KK4XYZ")
    sim.run(until=40.0)
    b.probe("W4ODA")
    sim.run(until=80.0)
    a.probe("N0BODY")
    sim.run(until=130.0)
    a.connect("KK4XYZ")  # another bandwidth: ignored, and said
    sim.run(until=400.0)
    return [ra, rb]


def identifiers() -> list[Recorder]:
    """Both stations identify (ADR-0075): a close the master asks for, one the slave asks for,
    a DISC_ACK lost once and then every time, and a call to another station while the last
    session's identifier is still owed — it goes first. Never an identifier inside a session."""
    a, b, ra, rb = _pair(WIDE, identifier_s=4.5, turnaround_s=0.3)
    rng = random.Random(8)
    lost = {"n": 0, "every": False}

    def disc_acks(frame: TxFrame) -> float:
        if frame.container is not Container.CONTROL:
            return 0.0
        if GrantFrame.decode(frame.payload).kind is not GrantKind.DISC_ACK:
            return 0.0
        lost["n"] += 1
        return -60.0 if lost["every"] or lost["n"] == 3 else 0.0

    sim = TwoStationSim(a, b, snr_db=10.0, seed=8, frame_snr_offset=disc_acks)
    a.connect("KK4XYZ")
    a.send(_message(rng, 2500))
    b.send(_message(rng, 2500))
    sim.run(until=90.0)
    a.disconnect()
    t = sim.t
    while t < 150.0 and b.state.value != "idle":
        t += 0.05
        sim.run(until=t)
    b.probe("W4ODA")  # at once: it waits out the master's identifier, behind its own
    sim.run(until=180.0)
    a.connect("KK4XYZ")
    sim.run(until=210.0)
    b.disconnect()
    sim.run(until=260.0)
    a.connect("KK4XYZ")  # its first DISC_ACK lost: the DISC said again
    sim.run(until=300.0)
    a.disconnect()
    sim.run(until=390.0)
    lost["every"] = True
    a.connect("KK4XYZ")  # every DISC_ACK lost: the master gives up
    sim.run(until=420.0)
    a.disconnect()
    sim.run(until=520.0)
    lost["every"] = False
    a.connect("KK4XYZ")
    sim.run(until=550.0)
    a.disconnect()
    t = sim.t
    while t < 700.0 and not (a.state.value == "idle" and a.identifier_owed):
        t += 0.05
        sim.run(until=t)
    assert a.identifier_owed, "the call to another station must find the identifier owed"
    a.connect("N0BODY")  # another station: the identifier still owed goes ahead of the call
    sim.run(until=1000.0)
    return [ra, rb]


def ladder() -> list[Recorder]:
    """The Test's ladder: the master measures rung by rung (ADR-0077), the last measurement with
    data queued behind it, which waits for the report; the slave measures once; then a
    floor-only ceiling."""
    a, b, ra, rb = _pair(WIDE)
    rng = random.Random(9)
    sim = TwoStationSim(a, b, snr_db=14.0, seed=9)
    a.connect("KK4XYZ")
    sim.run(until=15.0)
    t = 15.0
    for rung in (4, 8, 12, 16, 19):
        a.measure(rung, 4)
        if rung == 19:
            a.send(_message(rng, 200))
        t += 25.0
        sim.run(until=t)
        a.take_ladder()
    b.measure(10, 3)
    b.send(_message(rng, 120))
    t += 40.0
    sim.run(until=t)
    b.take_ladder()
    a.set_ceiling(1)
    b.send(_message(rng, 300))
    a.send(_message(rng, 300))
    t += 120.0
    sim.run(until=t)
    a.set_ceiling(None)
    a.disconnect()
    sim.run(until=t + 200.0)
    return [ra, rb]


def _lose_around_measurement(kind: GrantKind) -> Callable[[TxFrame], float]:
    """A frame offset that loses one control frame around a measurement: its own header, or the
    first answer after its frames."""
    state = {"armed": False, "lost": False}

    def offset(frame: TxFrame) -> float:
        if state["lost"]:
            return 0.0
        if frame.container is Container.DATA:
            state["armed"] |= decode_data(frame.payload)[0].kind is DataKind.MEASURE
            return 0.0
        ctl = GrantFrame.decode(frame.payload)
        header = kind is GrantKind.HEADER and ctl.kind is kind and ctl.measure and ctl.count > 0
        answer = kind is GrantKind.ANSWER and ctl.kind is kind and state["armed"]
        if header or answer:
            state["lost"] = True
            return -60.0
        return 0.0

    return offset


def ladder_unheard() -> list[Recorder]:
    """A ladder rung measured above what the path carries, its answer lost — and then, a second
    pair, its header lost too: the slot is silent, and the master measures the rung again
    (15-wc4y-2300-beta120.md §6); the slave, which kept to combine what it could not decode,
    drops it and reports the repeat. The data queued behind it goes after the report, and each
    Test closes with nothing left to drain (``disconnect(drain_s=0)``)."""
    recorders: list[Recorder] = []
    for lose, seeds in ((GrantKind.ANSWER, (51, 52)), (GrantKind.HEADER, (53, 54))):
        a, b, ra, rb = _pair(WIDE, seeds=seeds)
        rng = random.Random(seeds[0])
        offset = _lose_around_measurement(lose)
        sim = TwoStationSim(a, b, snr_db=6.0, seed=seeds[0], frame_snr_offset=offset)
        a.connect("KK4XYZ")
        a.send(_message(rng, 600))
        sim.run(until=90.0)
        a.measure(WIDE.common_rungs - 1, 4)
        a.send(_message(rng, 40))
        sim.run(until=150.0)
        a.take_ladder()
        a.disconnect(drain_s=0.0)
        sim.run(until=260.0)
        recorders += [ra, rb]
    return recorders


def measure_silent() -> list[Recorder]:
    """A rung of the ladder the slave reads nothing of, twice: every header of its measurement
    lost and its frames above what the path carries. The first silent slot measures it again;
    the second records it with nothing decoded and no SNR, and the data queued behind it goes
    (15-wc4y-2300-beta120.md §6)."""
    a, b, ra, rb = _pair(WIDE, seeds=(55, 56))
    rng = random.Random(55)

    def offset(frame: TxFrame) -> float:
        if frame.container is Container.DATA:
            return -60.0 if decode_data(frame.payload)[0].kind is DataKind.MEASURE else 0.0
        ctl = GrantFrame.decode(frame.payload)
        header = ctl.kind is GrantKind.HEADER and ctl.measure and ctl.count > 0
        return -60.0 if header else 0.0

    sim = TwoStationSim(a, b, snr_db=6.0, seed=55, frame_snr_offset=offset)
    a.connect("KK4XYZ")
    a.send(_message(rng, 600))
    sim.run(until=90.0)
    a.measure(WIDE.common_rungs - 1, 4)
    a.send(_message(rng, 40))
    sim.run(until=200.0)
    a.take_ladder()
    a.disconnect(drain_s=0.0)
    sim.run(until=300.0)
    return [ra, rb]


def measure_unread() -> list[Recorder]:
    """A measurement at the rung the data goes at, its header lost and its frames failed, while
    the slave's own data keeps it answering: it cannot tell the frames from data and keeps them
    to combine, under the sequence numbers the master's next data takes. The master's poll says
    it still waits for the report, the slave drops what it kept, and the data's first copies,
    failed too, combine with nothing of the measurement's (ADR-0077)."""
    a, b, ra, rb = _pair(WIDE, seeds=(55, 56))
    rng = random.Random(55)
    state = {"phase": 0, "data": 0}
    masters: set[int] = set()
    alive: list[TxFrame] = []  # so no other frame is given one of their ids

    def offset(frame: TxFrame) -> float:
        if id(frame) not in masters:
            return 0.0
        if frame.container is Container.CONTROL:
            ctl = GrantFrame.decode(frame.payload)
            if state["phase"] == 0 and ctl.kind is GrantKind.HEADER and ctl.measure and ctl.count:
                state["phase"] = 1
                return -60.0
            return 0.0
        kind = decode_data(frame.payload)[0].kind
        if kind is DataKind.MEASURE:
            return -8.0
        if state["phase"] == 1 and kind is DataKind.DATA and state["data"] < 4:
            state["data"] += 1
            return -8.0
        return 0.0

    sim = TwoStationSim(a, b, snr_db=10.0, seed=55, frame_snr_offset=offset)
    launch = sim._launch

    def launched(who: int, at: float, tx: Any) -> None:
        if who == 0:
            alive.extend(tx.frames)
            masters.update(id(f) for f in tx.frames)
        launch(who, at, tx)

    sim._launch = launched  # type: ignore[method-assign]
    a.connect("KK4XYZ")
    a.send(_message(rng, 600))
    sim.run(until=60.0)
    b.send(_message(rng, 6000))
    sim.run(until=75.0)
    a.measure(a.current_mode, 4)
    a.send(_message(rng, 400))
    sim.run(until=200.0)
    a.take_ladder()
    a.disconnect()
    sim.run(until=400.0)
    return [ra, rb]


def late_station() -> list[Recorder]:
    """A slave whose receiver reports every frame a second late and whose keying is often past
    the slack: levels asked for, slots forfeited, transmissions dropped by the gate — its first
    DISC_ACK among them, so its identifier is owed again and goes behind the next (ADR-0075)."""
    a, b, ra, rb = _pair(WIDE, identifier_s=4.0)
    rng = random.Random(10)
    closing = {"disc_acks": 0}

    def latency(rx: int, _frame: TxFrame, _end: float) -> float:
        return 1.0 if rx == 1 else 0.1

    def lead(who: int) -> float:
        if who == 1 and b.state.value == "idle" and closing["disc_acks"] == 0:
            closing["disc_acks"] += 1
            return 0.6  # the first DISC_ACK keyed past its slack
        return rng.choice([0.0, 0.2, 0.6]) if who == 1 else 0.05

    sim = TwoStationSim(a, b, snr_db=9.0, seed=10, decode_latency=latency, key_lead=lead)

    def measure(t: float) -> None:
        # the slave measures again and again: a measurement the gate drops is asked for again
        b.take_ladder()
        if t <= 60.0 and not b.measuring and b.state.value == "connected":
            b.measure(8, 3)

    _exchange(sim, a, b, _message(rng, 2000), _message(rng, 1500), during=measure)
    return [ra, rb]


def simultaneous() -> list[Recorder]:
    """Both stations call each other at once."""
    a, b, ra, rb = _pair(NARROW)
    sim = TwoStationSim(a, b, snr_db=6.0, seed=11)
    a.connect("KK4XYZ")
    b.connect("W4ODA")
    a.send(b"a" * 300)
    sim.run(until=300.0)
    return [ra, rb]


def called_again() -> list[Recorder]:
    """The caller loses the session (aborts unheard) and calls again: the old session ends and
    the new call is answered, with no identifier between the sessions (ADR-0055 §4); a delayed
    transmission moves the master's waits."""
    a, b, ra, rb = _pair(WIDE, identifier_s=4.5)
    rng = random.Random(12)

    def unheard(rx: int, container: Container, t0: float) -> bool:
        return rx == 1 and 30.0 <= t0 < 45.0  # the abort's DISCs never reach the slave

    sim = TwoStationSim(a, b, snr_db=7.0, seed=12, unheard=unheard)
    a.connect("KK4XYZ")
    a.send(_message(rng, 5000))
    sim.run(until=30.0)
    a.abort()
    sim.run(until=46.0)
    a.connect("KK4XYZ")
    a.send(_message(rng, 800))
    sim.run(until=60.0)
    a.on_tx_delayed(0.4)
    sim.run(until=300.0)
    return [ra, rb]


def phantom_storm() -> list[Recorder]:
    """Thirty false detections a minute at both stations, a fifth of them trusted: frames near
    the data's slots and between them."""
    a, b, ra, rb = _pair(WIDE, latency=0.35)
    rng = random.Random(13)
    model = _station_model(rng, a.timing)
    model["phantoms_per_min"] = 30.0
    model["phantom_trusted"] = 0.2
    sim = TwoStationSim(a, b, snr_db=6.0, seed=13, **model)
    _exchange(sim, a, b, _message(rng, 1500), _message(rng, 600))
    return [ra, rb]


def ramp() -> list[Recorder]:
    """A path that sinks from +14 to -4 dB and comes back: rungs mixed in one transmission,
    re-encoded frames, combining."""
    a, b, ra, rb = _pair(WIDE)
    rng = random.Random(14)

    def schedule(t: float) -> float:
        phase = t % 160.0
        return 14.0 - 18.0 * phase / 80.0 if phase < 80.0 else -4.0 + 18.0 * (phase - 80.0) / 80.0

    sim = TwoStationSim(a, b, snr_schedule=schedule, seed=14)
    _exchange(sim, a, b, _message(rng, 5000), _message(rng, 2500), until=700.0)
    return [ra, rb]


def stranded() -> list[Recorder]:
    """The master's data pinned far above what the path carries: every copy fails, the
    receiver combines up to its limit and starts over, and the frames, whose bodies fit no rung
    up to the recommendation, go in pieces (ADR-0086)."""
    a, b, ra, rb = _pair(WIDE)
    rng = random.Random(15)
    sim = TwoStationSim(a, b, snr_db=4.0, seed=15)
    a.connect("KK4XYZ")
    sim.run(until=15.0)
    a.pin_mode(18, 60)
    a.send(_message(rng, 240))
    sim.run(until=120.0)
    a.pin_mode(None)
    sim.run(until=300.0)
    a.disconnect()
    sim.run(until=500.0)
    return [ra, rb]


def split() -> list[Recorder]:
    """A 500 Hz path that carries the floor's rungs 0-2 and nothing faster, as ITU NVIS did on
    80m-agc-carrier-outside-500: frames stranded where no rung below fits their bodies go in
    pieces, transmissions of their own; a block's first piece is lost at any rung but the
    slowest, so blocks are split again at other boundaries (ADR-0086)."""
    a, b, ra, rb = _pair(NARROW)
    rng = random.Random(19)

    def refused(frame: TxFrame) -> float:
        if frame.container is not Container.DATA:
            return 0.0
        header = decode_data(frame.payload)[0]
        first_piece = header.fragment and header.offset == 0 and frame.mode >= 1
        return -40.0 if frame.mode >= 3 or first_piece else 0.0

    sim = TwoStationSim(a, b, snr_db=10.0, seed=30, frame_snr_offset=refused)
    a.connect("KK4XYZ")
    a.send(_message(rng, 1000))
    sim.run(until=700.0)
    a.disconnect()
    sim.run(until=850.0)
    return [ra, rb]


def echo_path() -> list[Recorder]:
    """A 500 Hz path whose echo breaks rungs 3 and up, the floor's frames reading it: the call
    and the acceptance tell both stations, the session starts and stays below the rungs the
    echo breaks, and data goes both ways (ADR-0087)."""
    a, b, ra, rb = _pair(NARROW)
    rng = random.Random(20)

    def refused(frame: TxFrame) -> float:
        return -40.0 if frame.container is Container.DATA and frame.mode >= 3 else 0.0

    sim = TwoStationSim(a, b, snr_db=-3.0, seed=31, frame_snr_offset=refused, echo=0.01)
    _exchange(sim, a, b, _message(rng, 700), _message(rng, 120))
    return [ra, rb]


def harq_limit() -> list[Recorder]:
    """Full frames pinned at the top rung, where nothing slower can carry them whole: a block
    goes again and again at its rung, combined until the receiver's limit and started over,
    and only then in pieces — the sender gives a frame twice the copies the receiver combines
    before it counts it stranded (ADR-0086)."""
    a, b, ra, rb = _pair(WIDE, sender={"max_combines": 8})
    rng = random.Random(18)
    sim = TwoStationSim(a, b, snr_db=9.0, seed=18)
    a.connect("KK4XYZ")
    sim.run(until=15.0)
    a.pin_mode(WIDE.common_rungs - 1)
    a.send(_message(rng, 3000))
    sim.run(until=200.0)
    a.abort()
    sim.run(until=300.0)
    return [ra, rb]


def rescued_count() -> list[Recorder]:
    """Both stations' data pinned a little above the 500 Hz path: frames fail alone and are
    rescued by HARQ, headers are left out, and every rescued copy's count reads as none to
    follow (``count_misread``); half the slave's answers are lost, so the master too has only
    the slave's data to go by. Neither station believes such a count (10-step-3.md §6)."""
    a, b, ra, rb = _pair(NARROW)
    rng = random.Random(21)
    hits = random.Random(22)
    snr = 4.0
    table = a.timing.mode_threshold_db
    pin = min((th, mode) for mode, th in table.items() if th >= snr + 1.5)[1]

    def answers_lost(frame: TxFrame) -> float:
        if frame.container is not Container.CONTROL:
            return 0.0
        if GrantFrame.decode(frame.payload).kind is not GrantKind.ANSWER:
            return 0.0
        return -40.0 if hits.random() < 0.5 else 0.0

    sim = TwoStationSim(a, b, snr_db=snr, seed=21, count_misread=1.0, frame_snr_offset=answers_lost)
    a.connect("KK4XYZ")
    sim.run(until=30.0)
    a.pin_mode(pin)
    b.pin_mode(pin)
    a.send(_message(rng, 1500))
    b.send(_message(rng, 600))
    sim.run(until=400.0)
    a.disconnect()
    sim.run(until=550.0)
    return [ra, rb]


def vox() -> list[Recorder]:
    """Radios keyed by VOX: each station declares a turnaround longer than the decode budget,
    and keys 0.1 s after its engine asks."""
    a, b, ra, rb = _pair(NARROW, latency=0.1, turnaround_s=1.2)
    rng = random.Random(16)
    sim = TwoStationSim(a, b, snr_db=5.0, seed=16, key_lead=lambda _who: 0.1)
    _exchange(sim, a, b, _message(rng, 500), _message(rng, 300))
    return [ra, rb]


def answer_gap() -> list[Recorder]:
    """Radios that hold their transmitter after the audio and declare nothing, and an answer gap
    at each end that covers them: the master keys the gap after the slave's frames, the slave
    asks for the level that starts its slots the gap after the master's."""
    a, b, ra, rb = _pair(NARROW)
    a.set_answer_gap(1.3)
    b.set_answer_gap(1.3)
    rng = random.Random(17)
    sim = TwoStationSim(a, b, snr_db=6.0, seed=17, rx_recovery_s=(1.1, 1.1))
    _exchange(sim, a, b, _message(rng, 600), _message(rng, 300))
    return [ra, rb]


def idle_identifier() -> list[Recorder]:
    """Identifiers by callsign: the master calls as its second callsign, whose identifier is
    longer, and the slave sends none; an idle link's open windows; the slave asks to leave from
    one, and the master's identifier is the only one."""
    a, b, ra, rb = _pair(WIDE, identifier_s=3.0)
    a.set_callsigns(["W4ODA", "W4ODA-12"])
    a.set_identifiers({"W4ODA": 3.0, "W4ODA-12": 5.5})
    b.set_identifiers({"KK4XYZ": 0.0})
    sim = TwoStationSim(a, b, snr_db=10.0, seed=17)
    a.connect("KK4XYZ", "W4ODA-12")
    sim.run(until=30.0)
    b.send(b"a line typed at the slave")
    sim.run(until=70.0)
    b.disconnect()
    sim.run(until=300.0)
    return [ra, rb]


def left_header() -> list[Recorder]:
    """A session whose path dies, then a header of another pair's session that carries its
    number: the station that was its slave answers with a DISC (ADR-0052), the station that was
    its master with nothing — only a master sends headers (ADR-0098)."""
    a, b, ra, rb = _pair(NARROW)
    sim = TwoStationSim(a, b, snr_schedule=lambda t: 10.0 if t < 30.0 else -60.0, seed=5)
    a.connect("KK4XYZ")
    a.send(b"z" * 3000)
    sim.run(until=200.0)  # no response at the master, a link timeout at the slave
    header = GrantFrame(GrantKind.HEADER, a.session & 0x7F, fam=True, snr_db=10.0, n=1)
    length = a.timing.control_frame_s_for(True)
    now = sim.t
    for engine in (a, b):
        heard = SimFrame(
            Container.CONTROL, 0, 0, 10.0, now, now + length, header.encode(), 0.0, floor=True
        )
        engine.on_frame(heard, now + length)
        engine.tick(now + 30.0)
        engine.drain()
    return [ra, rb]


# ── the data identifier (ADR-0127) ────────────────────────────────


def _ident(text: str, more: bool = False) -> bytes:
    return IdentFrame(text, more).encode()


def data_identifiers() -> list[Recorder]:
    """ADR-0075's closings with the identifier in the data signal: the master asks, the slave
    asks, a DISC_ACK lost once (the identifier said again behind the next), every DISC_ACK lost
    (the master's alone, listening first), and a call to another station while the last
    identifier is owed — on the wide air, strong and then weak enough for the floor."""
    a, b, ra, rb = _pair(WIDE, identifier_s=4.5, turnaround_s=0.3, identify_by="data")
    rng = random.Random(51)
    lost = {"n": 0, "every": False}
    snr = {"db": 10.0}

    def disc_acks(frame: TxFrame) -> float:
        if frame.container is not Container.CONTROL or is_identification(frame.payload):
            return 0.0
        if GrantFrame.decode(frame.payload).kind is not GrantKind.DISC_ACK:
            return 0.0
        lost["n"] += 1
        return -60.0 if lost["every"] or lost["n"] == 3 else 0.0

    sim = TwoStationSim(
        a, b, snr_schedule=lambda _t: snr["db"], seed=51, frame_snr_offset=disc_acks
    )
    a.connect("KK4XYZ")
    a.send(_message(rng, 2500))
    b.send(_message(rng, 2500))
    sim.run(until=90.0)
    a.disconnect()
    sim.run(until=150.0)
    a.connect("KK4XYZ")
    sim.run(until=180.0)
    b.disconnect()
    sim.run(until=240.0)
    a.connect("KK4XYZ")  # its first DISC_ACK lost: the DISC said again
    sim.run(until=280.0)
    a.disconnect()
    sim.run(until=360.0)
    snr["db"] = -7.0
    a.connect("KK4XYZ")  # on the floor
    a.send(_message(rng, 200))
    sim.run(until=520.0)
    a.disconnect()
    sim.run(until=640.0)
    lost["every"] = True
    snr["db"] = 10.0
    a.connect("KK4XYZ")  # every DISC_ACK lost: the master gives up
    sim.run(until=680.0)
    a.disconnect()
    sim.run(until=780.0)
    a.connect("N0CALL")  # nobody: the call ends, and the owed identifier went first
    sim.run(until=900.0)
    return [ra, rb]


def data_identifier_ends() -> list[Recorder]:
    """The narrow air: a long callsign (two frames back to back), the master's abort and then
    the slave's, and a path that dies — each identifier alone, listening first."""
    a, b, ra, rb = _pair(NARROW, identifier_s=3.5, identify_by="data")
    a.set_callsigns(["W4/G4ABC", "W4ODA"])
    rng = random.Random(52)
    snr = {"db": 6.0}
    sim = TwoStationSim(a, b, snr_schedule=lambda _t: snr["db"], seed=52)
    a.connect("KK4XYZ")
    a.send(_message(rng, 1500))
    sim.run(until=60.0)
    a.abort()
    sim.run(until=150.0)
    a.connect("KK4XYZ", "W4ODA")
    a.send(_message(rng, 1500))
    sim.run(until=200.0)
    b.abort()
    sim.run(until=320.0)
    a.connect("KK4XYZ")
    a.send(_message(rng, 3000))
    sim.run(until=360.0)
    snr["db"] = -60.0
    sim.run(until=1300.0)
    return [ra, rb]


def ident_heard() -> list[Recorder]:
    """Another station's identification frames — one frame, then two back to back — heard in a
    session, while calling, idle, and after leaving a session: each is reported and changes
    nothing (ADR-0127 §2.4, C4)."""
    a, b, ra, rb = _pair(NARROW, identifier_s=3.5)
    frames = (_ident("N0CALL"), _ident("W4/G4A", True), _ident("BC"))

    def hear(*engines: GrantedEngine) -> None:
        # three frames back to back, each family, ended by now: decoded as they would be
        for engine in engines:
            for floor in (True, False):
                n = a.timing.control_frame_s_for(floor)
                at = sim.t - len(frames) * n
                for payload in frames:
                    heard = SimFrame(
                        Container.CONTROL, 0, 0, 10.0, at, at + n, payload, 0.0, floor=floor
                    )
                    engine.on_frame(heard, sim.t)
                    at += n

    sim = TwoStationSim(a, b, snr_schedule=lambda t: 10.0 if t < 200.0 else -60.0, seed=53)
    a.connect("KK4XYZ")
    sim.run(until=40.0)
    a.send(b"z" * 600)
    hear(a, b)  # in a session
    sim.run(until=150.0)
    a.disconnect()
    sim.run(until=190.0)
    hear(a, b)  # idle
    b.connect("W4ODA")
    hear(b)  # calling
    sim.run(until=200.0)
    sim.run(until=1000.0)  # the path dies: the session is left
    hear(a, b)  # after leaving
    sim.run(until=1100.0)
    return [ra, rb]


def unheard(air: AirInterface, seed: int, snr: float) -> Callable[[], list[Recorder]]:
    """Every third data frame of the transmissions to one station never detected: what the
    receiver says it missed in its next control frame (``missed``, ADR-0099) and the sender's
    account counts as air spent, which the other sessions' pipes, detecting every frame, never
    exercise."""

    def run() -> list[Recorder]:
        a, b, ra, rb = _pair(air)
        rng = random.Random(seed)
        count = [0]

        def lost(rx: int, container: Container, _t0: float) -> bool:
            if container is not Container.DATA or rx != 1:
                return False
            count[0] += 1
            return count[0] % 3 == 0

        sim = TwoStationSim(a, b, snr_db=snr, seed=seed, unheard=lost)
        _exchange(sim, a, b, _message(rng, 2000), _message(rng, 300))
        return [ra, rb]

    return run


def lopsided(air: AirInterface, seed: int, snr: float) -> Callable[[], list[Recorder]]:
    """The slave's answers heard 10 dB under everything else: the master asks for them on the
    floor while its own headers stay ordinary, so the two families of an exchange differ — what
    C1 prices a transmission at any rung by (``granted._price``)."""

    def run() -> list[Recorder]:
        a, b, ra, rb = _pair(air)
        rng = random.Random(seed)

        def weaker(frame: TxFrame) -> float:
            if frame.container is Container.DATA:
                return 0.0
            return -10.0 if GrantFrame.decode(frame.payload).kind is GrantKind.ANSWER else 0.0

        sim = TwoStationSim(a, b, snr_db=snr, seed=seed, frame_snr_offset=weaker)
        _exchange(sim, a, b, _message(rng, 3000), _message(rng, 300))
        return [ra, rb]

    return run


def floor_in_flight(
    seed: int, air: AirInterface = NARROW, snr: float = 8.0, size: int = 4000
) -> Callable[[], list[Recorder]]:
    """A call read 12 dB low starts C1 on the floor, and every third floor data frame is lost,
    so a floor frame is always in flight when C1 at the sender tries OFDM: the try takes the
    transmission (``granted._data_frames``' ``across``) — before, it never went. Short of data
    at the end, a try with nothing to cut at its rung lets the floor frames go instead
    (``_can_cut``): before, the transmissions went empty and the try never ended."""

    def run() -> list[Recorder]:
        a, b, ra, rb = _pair(air)
        rng = random.Random(seed)
        timing = phy_timing(air.params)
        count = [0]

        def offset(frame: TxFrame) -> float:
            if frame.container is not Container.DATA:
                return 0.0
            kind = decode_data(frame.payload)[0].kind
            if kind is DataKind.CONNECT_REQ:
                return -12.0
            if kind is DataKind.DATA and timing.is_floor(frame.mode):
                count[0] += 1
                return -40.0 if count[0] % 3 == 0 else 0.0
            return 0.0

        sim = TwoStationSim(a, b, snr_db=snr, seed=seed, frame_snr_offset=offset)
        _exchange(sim, a, b, _message(rng, size), _message(rng, 200))
        return [ra, rb]

    return run


class _OfdmUnheard(TwoStationSim):
    """Every OFDM data frame to station 1 never reported, whatever the channel."""

    def __init__(self, *args: Any, timing: PhyTiming, **kw: Any) -> None:
        super().__init__(*args, **kw)
        self._timing = timing

    def _deliver(self, rx: int, frame: TxFrame, t0: float, t1: float, *, cut: bool = False) -> None:
        if (
            rx == 1
            and frame.container is Container.DATA
            and not self._timing.is_floor(frame.mode)
            and decode_data(frame.payload)[0].kind is DataKind.DATA
        ):
            return
        super()._deliver(rx, frame, t0, t1, cut=cut)


def own_choice(seed: int) -> Callable[[], list[Recorder]]:
    """The rate controller brings blocks stranded at OFDM down under its own choice (ADR-0094
    §2.6, ADR-0099): every OFDM data frame to the called station is lost, and its answers to the
    caller are lost from 30 to 90 s, so the caller steps down for the silent slots. Under the old
    advice alone, from frames never heard, the stranded blocks stayed at OFDM and nothing arrived
    in 900 s (``rate-control/04-results.md`` §3.26)."""

    def run() -> list[Recorder]:
        a, b, ra, rb = _pair(WIDE)
        rng = random.Random(seed)

        def unheard(rx: int, container: Container, t0: float) -> bool:
            return rx == 0 and container is Container.CONTROL and 30.0 < t0 < 90.0

        sim = _OfdmUnheard(
            a, b, snr_db=10.0, seed=seed, timing=phy_timing(WIDE.params), unheard=unheard
        )
        _exchange(sim, a, b, _message(rng, 1500), _message(rng, 100))
        return [ra, rb]

    return run


def _until_idle(sim: TwoStationSim, *engines: GrantedEngine, limit: float) -> None:
    t = sim.t
    while t < limit and any(e.state.value != "idle" for e in engines):
        t += 0.1
        sim.run(until=t)


def calls() -> list[Recorder]:
    """The call (ADR-0126) through every plan: nothing heard (two both-ways tries,
    the acceptance in OFDM), heard strong (quick tries first), heard weak (floor tries only), a
    both-ways try read under the margin (the acceptance on the floor), a message behind a call,
    and a call nobody hears (the pause before the last try, the call over)."""
    a, b, ra, rb = _pair(WIDE, turnaround_s=0.2, identifier_s=3.0)
    rng = random.Random(51)
    sim = TwoStationSim(a, b, snr_db=12.0, seed=51)
    a.connect("KK4XYZ")
    a.send(_message(rng, 600))
    sim.run(until=40.0)
    a.disconnect()
    _until_idle(sim, a, b, limit=90.0)
    a.connect("KK4XYZ", heard_db=12.0)
    sim.run(until=sim.t + 20.0)
    a.disconnect()
    _until_idle(sim, a, b, limit=sim.t + 60.0)
    sim.set_snr(-14.0)
    a.connect("KK4XYZ", heard_db=-14.0)
    sim.run(until=sim.t + 30.0)
    a.disconnect()
    _until_idle(sim, a, b, limit=sim.t + 120.0)
    sim.set_snr(-2.0)
    a.connect("KK4XYZ")
    sim.run(until=sim.t + 30.0)
    b.disconnect()
    _until_idle(sim, a, b, limit=sim.t + 120.0)
    sim.set_snr(-60.0)
    a.connect("KK4XYZ")
    _until_idle(sim, a, b, limit=sim.t + 60.0)
    return [ra, rb]


def call_six() -> list[Recorder]:
    """Six tries (ADR-0126 §7.4): a call nobody hears goes its six both-ways tries with the
    pause before the last; one heard strong, three quick tries then five floor tries, answered
    once the path comes back on the third floor try."""
    a, b, ra, rb = _pair(WIDE, call_tries=6)
    sim = TwoStationSim(a, b, snr_db=-60.0, seed=53)
    a.connect("KK4XYZ")
    _until_idle(sim, a, b, limit=200.0)
    a.connect("KK4XYZ", heard_db=10.0)
    sim.run(until=sim.t + 30.0)
    sim.set_snr(-10.0)
    sim.run(until=sim.t + 40.0)
    a.disconnect()
    _until_idle(sim, a, b, limit=sim.t + 120.0)
    return [ra, rb]


def call_lasting() -> list[Recorder]:
    """A call asked to last (ADR-0129): to a station that scans, the tries keep starting for
    ``call_s`` — one nobody hears (both-ways tries, as many as last that long), one heard weak
    (floor tries), and one that the path, coming back, answers on a later try."""
    a, b, ra, rb = _pair(WIDE, turnaround_s=0.2)
    sim = TwoStationSim(a, b, snr_db=-60.0, seed=57)
    a.connect("KK4XYZ", call_s=40.0)
    _until_idle(sim, a, b, limit=200.0)
    a.connect("KK4XYZ", heard_db=-14.0, call_s=27.0)
    _until_idle(sim, a, b, limit=sim.t + 200.0)
    a.connect("KK4XYZ", call_s=54.0)
    sim.run(until=sim.t + 35.0)
    sim.set_snr(6.0)
    sim.run(until=sim.t + 60.0)
    a.disconnect()
    _until_idle(sim, a, b, limit=sim.t + 120.0)
    return [ra, rb]


def call_timing() -> list[dict[str, Any]]:
    """Each air's call timing (ADR-0129), at the defaults and with a turnaround, an answer gap
    and a keying latency: when each try of every plan starts (``call_offsets``, without and with
    an earlier version's pause), the longest gaps (``call_gaps``) and the bounds of a try's
    random part (``_jitter_room``, ADR-0171), and the tries a call asked to last makes (``tries_lasting``)."""
    out = []
    for air, extra in (
        (WIDE, {}),
        (NARROW, {}),
        (WIDE, {"turnaround_s": 0.6, "answer_gap_s": 0.9, "latency": 0.12}),
        (NARROW, {"turnaround_s": 0.2, "call_tries": 6, "latency": 0.3}),
    ):
        latency = float(extra.pop("latency", 0.0))
        a, _, _, _ = _pair(air, latency=latency, **extra)
        plans = sorted({a._plan_for(h, n) for n in range(1, 16) for h in (None, 15.0, -14.0)})
        out.append(
            {
                "timing": timing_doc(a.timing),
                "config": config_doc(a.cfg),
                "call": a.my_call,
                "offsets": {p: [bits(x) for x in a.call_offsets(p)] for p in plans},
                "paused": {p: [bits(x) for x in a.call_offsets(p, paused=True)] for p in plans},
                "gaps": [bits(x) for x in a.call_gaps()],
                "room": [bits(x) for x in a._jitter_room()],
                "deferral": bits(a.call_deferral_s()),
                "lasting": [
                    {"call_s": s, "heard": h, "tries": a.tries_lasting(s, h)}
                    for s in (None, 0.0, 13.5, 27.0, 40.5, 81.0, 160.0, 1000.0)
                    for h in (None, 15.0, -14.0)
                ]
                # a call's own count in place of call_tries (ADR-0126 §12)
                + [
                    {"call_s": s, "heard": h, "least": n, "tries": a.tries_lasting(s, h, n)}
                    for n in (1, 4, 15)
                    for s in (None, 27.0, 81.0)
                    for h in (None, -14.0)
                ],
            }
        )
    return out


def call_tries_asked() -> list[Recorder]:
    """A call's own try count (ADR-0126 §12, a host program's ``RETRIES``): four tries nobody
    hears where the station's setting is two, one try, and three with the path coming back on
    the last; then a count that ``call_s`` asks more than."""
    a, b, ra, rb = _pair(WIDE)
    sim = TwoStationSim(a, b, snr_db=-60.0, seed=59)
    a.connect("KK4XYZ", tries=4)
    _until_idle(sim, a, b, limit=200.0)
    a.connect("KK4XYZ", heard_db=-14.0, tries=1)
    _until_idle(sim, a, b, limit=sim.t + 100.0)
    a.connect("KK4XYZ", tries=3)
    sim.run(until=sim.t + 30.0)
    sim.set_snr(6.0)
    sim.run(until=sim.t + 60.0)
    a.disconnect()
    _until_idle(sim, a, b, limit=sim.t + 120.0)
    a.connect("KK4XYZ", call_s=40.0, tries=2)
    sim.set_snr(-60.0)
    _until_idle(sim, a, b, limit=sim.t + 200.0)
    return [ra, rb]


def call_again() -> list[Recorder]:
    """A try heard again (ADR-0126 §9): the OFDM acceptance does not get back, so a both-ways
    try's second is answered on the floor and connects; a quick try's are answered in OFDM again
    (the only family its caller listens for), until the plan's floor try is answered on the
    floor."""
    a, b, ra, rb = _pair(WIDE)
    sim = TwoStationSim(a, b, snr_db=12.0, seed=54)

    def ofdm_control_lost(frame: TxFrame) -> float:
        return -40.0 if frame.container is Container.CONTROL and not frame.floor else 0.0

    for heard in (None, 15.0):
        sim.frame_snr_offset = ofdm_control_lost
        a.connect("KK4XYZ", heard_db=heard)
        t = sim.t
        limit = t + 120.0
        while not (a.connected and b.connected) and a.state is not State.IDLE and t < limit:
            t += 0.5
            sim.run(until=t, idle_gap=math.inf)
        sim.frame_snr_offset = None
        a.disconnect()
        _until_idle(sim, a, b, limit=sim.t + 120.0)
    return [ra, rb]


def hand_overs() -> list[Recorder]:
    """ADR-0135: programs that answer what they are handed, 0.4 s after the simulator hands it
    over (a station decodes about 0.15 s after a frame ends, Winlink Express writes 0.22-0.26 s
    after that). The called station's greeting, the caller's reply (the master waits for it), the
    called station's FQ (its answer gets a frame of room in a later slot) with its request to
    leave, which the DISC acknowledges; then a call whose caller leaves with more queued than a
    minute carries at the session's rate, which it gives up at once."""
    a, b, ra, rb = _pair(NARROW)
    rng = random.Random(71)
    greeting, reply, fq = _message(rng, 100), _message(rng, 60), b"FQ\r"
    got = {0: b"", 1: b""}
    leave_at: list[float] = []

    def on_deliver(who: int, data: bytes, at: float) -> None:
        got[who] += data
        if who == 0 and got[0] == greeting:
            sim.send_at(0, at + 0.4, reply)
        if who == 1 and got[1] == reply:
            sim.send_at(1, at + 0.4, fq)
            leave_at.append(at + 0.4)

    sim = TwoStationSim(a, b, snr_db=12.0, seed=71, on_deliver=on_deliver)
    a.connect("KK4XYZ")
    sim.run(until=30.0)
    b.send(greeting)
    t = sim.t
    while t < 150.0 and a.state is not State.IDLE:
        t += 0.25
        sim.run(until=t)
        if leave_at and sim.t >= leave_at[0] and not b.disconnect_requested and b.connected:
            b.disconnect()
    sim.run(until=t + 30.0)
    a.connect("KK4XYZ")
    sim.run(until=sim.t + 30.0)
    a.send(_message(rng, 12000))
    sim.run(until=sim.t + 60.0)
    a.disconnect()
    sim.run(until=sim.t + 120.0)
    return [ra, rb]


def call_withdrawn() -> list[Recorder]:
    """A call aborted after the called station accepted it (K3JSJ's report, 2026-12-20): the
    caller hears the acceptance of the call it withdrew and tells the called station at once, which
    closes rather than waiting out its caller."""
    a, b, ra, rb = _pair(WIDE)
    sim = TwoStationSim(a, b, snr_db=12.0, seed=95)
    a.connect("KK4XYZ")
    t = sim.t
    while b.state is not State.CONNECTED and t < 200.0:
        t += 0.1
        sim.run(until=t)
    a.abort()
    _until_idle(sim, a, b, limit=sim.t + 200.0)
    return [ra, rb]


def call_after_abort() -> list[Recorder]:
    """K2MO's case (2027-01-01): a master aborts while its slave sends, and calls another
    station before its DISC could go. The call is held behind the DISC and the closing
    identifier; a second call is then stopped while held, and a third's identifier ahead of it
    is dropped by the keying gate, so the call waits again and the identifier goes first."""
    a, b, ra, rb = _pair(WIDE, identifier_s=5.5)
    sim = TwoStationSim(a, b, snr_db=8.0, seed=24)

    def step(done: Callable[[], bool], until: float) -> None:
        t = sim.t
        while not done() and t < until:
            t += 0.1
            sim.run(until=t)
            sim.t = max(sim.t, t)

    def session_then_abort() -> None:
        a.tick(sim.t)
        a.connect("KK4XYZ")
        step(lambda: a.state is State.CONNECTED, sim.t + 60.0)
        b.send(b"w" * 3000)
        step(lambda: False, sim.t + 5.0)
        a.disconnect()
        step(lambda: False, sim.t + 0.5)
        a.abort()

    session_then_abort()
    a.connect("K4NWX")
    step(lambda: a.connect_tries > 0, sim.t + 120.0)
    a.abort()
    step(lambda: b.state is State.IDLE and a.next_deadline() is None, sim.t + 300.0)

    session_then_abort()
    a.connect("K4NWX")
    step(lambda: False, sim.t + 2.0)
    a.abort()
    step(lambda: b.state is State.IDLE and a.next_deadline() is None, sim.t + 300.0)

    session_then_abort()
    orig = sim._launch
    dropped: list[float] = []

    def drop_first_id(who: int, at: float, tx: Any) -> None:
        if who == 0 and not dropped and not tx.frames and tx.identifier_s > 0:
            dropped.append(at)
            sim.st[0].dropped.append(at)
            sim._push(at, "dropped", 0)
            return
        orig(who, at, tx)

    sim._launch = drop_first_id  # type: ignore[method-assign]
    a.connect("K4NWX")
    step(lambda: a.connect_tries > 0, sim.t + 200.0)
    a.abort()
    step(lambda: b.state is State.IDLE and a.next_deadline() is None, sim.t + 300.0)
    return [ra, rb]


def caller_stops() -> list[Recorder]:
    """A caller that stops as its call is answered, and one whose first transmission the called
    station reads none of (ADR-0146): the first called station leaves one exchange after the last
    try it heard, the second stays for the caller's next transmission and the message arrives."""
    a, b, ra, rb = _pair(NARROW)
    sims: list[TwoStationSim] = []
    lose_from: list[float] = []

    def unheard(rx: int, container: Container, t0: float) -> bool:
        # the caller hears nothing of its first call (a caller that heard the acceptance after its
        # abort would close the session at once, the call-withdrawn session's case)
        if rx == 0 and not lose_from:
            return True
        # the called station misses the caller's first transmission after the second acceptance
        if rx != 1 or not lose_from:
            return False
        sim = sims[0]
        accepted = [tx for tx in sim.radiated(1) if tx[0] >= lose_from[0]]
        if not accepted:
            return False
        after = [tx for tx in sim.radiated(0) if tx[0] > accepted[0][1]]
        return not after or after[0][0] - 1e-6 <= t0 <= after[0][1]

    sim = TwoStationSim(a, b, snr_db=-12.0, seed=61, unheard=unheard)
    sims.append(sim)
    a.connect("KK4XYZ")
    t = sim.t
    while b.state is not State.CONNECTED and t < 200.0:
        t += 0.1
        sim.run(until=t)
    a.abort()
    _until_idle(sim, a, b, limit=sim.t + 400.0)
    # the caller has been idle since its abort, its clock where it stopped: brought to now
    a.tick(sim.t)
    lose_from.append(sim.t)
    a.send(b"y" * 4000)
    a.connect("KK4XYZ")
    t = sim.t
    while b.stats.bytes_delivered == 0 and t < sim.t + 300.0:
        t += 0.1
        sim.run(until=t)
    a.disconnect()
    _until_idle(sim, a, b, limit=sim.t + 400.0)
    return [ra, rb]


def caller_identified() -> list[Recorder]:
    """A caller that gave its call up without reading the acceptance and identified in data
    (ADR-0146 §5, KG9NI's call of 2026-12-28): the called station, having read nothing of the
    session but the call, leaves at once on the identifier and identifies, listening first."""
    a, b, ra, rb = _pair(WIDE, identify_by="data", identifier_s=3.5)
    sim = TwoStationSim(a, b, snr_db=-4.0, seed=3, hears=lambda rx, _tx: rx != 0)
    a.connect("KK4XYZ")
    t = sim.t
    while b.state is not State.CONNECTED and t < 200.0:
        t += 0.1
        sim.run(until=t)
    a.abort()
    b.drain()
    now = sim.t + 5.0
    b.tick(now)
    b.drain()
    length = b.timing.control_frame_s_for(True)
    for ident in identification_frames("W4ODA"):
        frame = SimFrame(
            Container.CONTROL, 0, 0, -6.0, now, now + length, ident.encode(), 0.0, floor=True
        )
        b.on_frame(frame, now + length)
        now += length
    b.tick(now + 1.0)
    b.drain()
    b.tick(now + 30.0)
    b.drain()
    return [ra, rb]


def _one_family_pair(**cfg: Any) -> tuple[GrantedEngine, GrantedEngine, Recorder, Recorder]:
    """Two stations on an air of one family (ADR-0119 §2.1): :mod:`aether_model.link.bpsk_air`,
    the throwaway stand-in for FM's, ``floor_*`` empty."""
    timing = replace(bpsk_air.phy_timing(), tx_latency_s=0.35)

    def config() -> GrantConfig:
        return GrantConfig(max_mode=2, max_burst_s=26.0, **cfg)

    a = GrantedEngine("W4ODA", timing, config(), seed=11)
    b = GrantedEngine("KK4XYZ", timing, config(), seed=12)
    return a, b, Recorder(a, 11), Recorder(b, 12)


def one_family() -> list[Recorder]:
    """A session on one family through a fade and an outage, with a field station's keying
    lead, decode latency, deafness and phantoms: every rule that would move a control frame to
    a floor is off, and the rest of the engine runs as on HF."""
    a, b, ra, rb = _one_family_pair()
    rng = random.Random(71)

    def snr(t: float) -> float:
        return -6.0 if 60.0 <= t < 80.0 else (-30.0 if 150.0 <= t < 170.0 else 6.0)

    sim = TwoStationSim(a, b, snr_schedule=snr, seed=71, **_station_model(rng, a.timing))
    _exchange(sim, a, b, _message(rng, 2000), _message(rng, 400))
    return [ra, rb]


def one_family_levels() -> list[Recorder]:
    """Blocks cut at a level set before them, copies at their first copy's level (ADR-0117
    §2.3), and a block cut after a change at the new one."""
    a, b, ra, rb = _one_family_pair()
    rng = random.Random(72)
    sim = TwoStationSim(a, b, snr_db=1.0, seed=72)
    a.set_data_level(-6)
    first, second = _message(rng, 600), _message(rng, 600)
    a.connect("KK4XYZ")
    a.send(first)
    t = 0.0
    while sim.delivered(1) != first and t < 600.0:
        t += 1.0
        sim.run(until=t)
    a.set_data_level(4)
    a.send(second)
    while sim.delivered(1) != first + second and t < 1200.0:
        t += 1.0
        sim.run(until=t)
    a.disconnect()
    _until_idle(sim, a, b, limit=sim.t + 400.0)
    return [ra, rb]


def _fm_pair(
    caller: dict[str, Any] | None = None,
    called: dict[str, Any] | None = None,
) -> tuple[GrantedEngine, GrantedEngine, Recorder, Recorder]:
    """Two stations on the FM air (ADR-0119): its frame lengths, its ladder, its protocol and
    its symbol rate in the capability byte; ``caller`` changes the first station's settings."""
    timing = replace(fm_air.phy_timing(), tx_latency_s=0.35)

    def config(extra: dict[str, Any]) -> GrantConfig:
        base: dict[str, Any] = {
            "max_burst_s": 26.0,
            "call_tries": 2,
            "capabilities": fm_air.capabilities(),
            "protocol": fm_air.PROTOCOL,
        }
        return GrantConfig(**{**base, **extra})

    a = GrantedEngine("W4ODA", timing, config(caller or {}), seed=13)
    b = GrantedEngine("KK4XYZ", timing, config(called or {}), seed=14)
    return a, b, Recorder(a, 13), Recorder(b, 14)


def fm_session() -> list[Recorder]:
    """A session on the FM air through a fade and an outage, with a field station's timing: the
    ladder climbs and falls on FM's thresholds, every frame two blocks long."""
    a, b, ra, rb = _fm_pair()
    rng = random.Random(81)

    def snr(t: float) -> float:
        return 6.0 if 15.0 <= t < 30.0 else (-30.0 if 40.0 <= t < 55.0 else 21.0)

    t = a.timing
    sim = TwoStationSim(
        a,
        b,
        snr_schedule=snr,
        seed=81,
        thresholds=t.mode_threshold_db,
        control_thresholds=t.control_threshold_db,
        **_station_model(rng, t),
    )
    _exchange(sim, a, b, _message(rng, 40000), _message(rng, 1500))
    return [ra, rb]


def fm_other_protocol() -> list[Recorder]:
    """A call of HF's protocol to an FM station is ignored and said so."""
    a, b, ra, rb = _fm_pair({"protocol": PROTOCOL_VERSION})
    sim = TwoStationSim(a, b, snr_db=20.0, seed=82)
    a.connect(b.my_call)
    _until_idle(sim, a, b, limit=120.0)
    return [ra, rb]


def fm_other_rate() -> list[Recorder]:
    """A call at another symbol rate is refused (ADR-0119 §2.3)."""
    a, b, ra, rb = _fm_pair({"capabilities": fm_air.capabilities(2400.0)})
    sim = TwoStationSim(a, b, snr_db=20.0, seed=83)
    a.connect(b.my_call)
    _until_idle(sim, a, b, limit=120.0)
    return [ra, rb]


def fm_headers() -> list[Recorder]:
    """A pinned transfer with no reply wait, which on HF's protocol leaves headers out (R7): on
    FM every transmission keeps its header, which names the sender (ADR-0123 §2.1)."""
    a, b, ra, rb = _fm_pair({"reply_wait_s": 0.0})
    a.pin_mode(4)
    sim = TwoStationSim(a, b, snr_db=30.0, seed=84)
    _exchange(sim, a, b, bytes(20000), b"")
    return [ra, rb]


def fm_try_lost() -> list[Recorder]:
    """Rooms of 22 on a steady path where the tries of the rung above fail: a lost try is
    resent at the choice, in pieces, not at its rung (ADR-0151 §2.8)."""
    a, b, ra, rb = _fm_pair()
    t = a.timing
    sim = TwoStationSim(
        a,
        b,
        snr_db=16.0,
        seed=85,
        thresholds=t.mode_threshold_db,
        control_thresholds=t.control_threshold_db,
    )
    _exchange(sim, a, b, b"", _message(random.Random(85), 30000))
    if b.stats.frames_split == 0:
        raise SystemExit("fm-try-lost: no try was resent in pieces")
    return [ra, rb]


def fm_relayed(
    *, weak_leg: bool = False, chat: bool = False, seed: int = 86
) -> Callable[[], list[Any]]:
    """A session through a digipeater (ADR-0152): A and B out of each other's reach, C relaying
    each transmission in its slot, with a field station's timing; ``weak_leg`` puts C's path to
    B 8 dB under its path to A, so C misses frames and the session recovers them end to end;
    ``chat`` has both programs write short lines into an idle link, B's going in the master's
    open windows and in the one frame a keepalive grants (§7.3)."""

    def run() -> list[Any]:
        from aether_model.link.digipeater import Digipeater

        # in the chat, turnarounds that differ and outlast the slot's own gap: the relay of a
        # frame that does not say its sender waits out the longer (ADR-0152 §2.3)
        a, b, ra, rb = (
            _fm_pair({"turnaround_s": 0.2}, {"turnaround_s": 1.2}) if chat else _fm_pair()
        )
        t = a.timing
        c = Digipeater("WD5EMA-5", t, replace(a.cfg))
        rc = DigiRecorder(c)
        rng = random.Random(seed)

        def link_snr(rx: int, tx: int, _t: float) -> float:
            return 9.0 if weak_leg and {rx, tx} == {1, 2} else 17.0

        sim = TwoStationSim(
            a,
            b,
            seed=seed,
            thresholds=t.mode_threshold_db,
            control_thresholds=t.control_threshold_db,
            others=[c],
            hears=lambda r, s: {r, s} != {0, 1},
            link_snr=link_snr,
            **_station_model(rng, t),
        )
        to_b, to_a = _message(rng, 3000), _message(rng, 600)
        if chat:
            to_b, to_a = b"", b""
            for k in range(3):
                line_a, line_b = _message(rng, 30 + 10 * k), _message(rng, 25 + 8 * k)
                sim.send_at(0, 20.0 + 37.0 * k, line_a)
                sim.send_at(1, 31.0 + 37.0 * k + 3.0 * k, line_b)
                to_b, to_a = to_b + line_a, to_a + line_b
        a.connect(b.my_call, via="WD5EMA-5")
        if not chat:
            a.send(to_b)
            b.send(to_a)
        now = 0.0
        while now < 900.0 and not (sim.delivered(1) == to_b and sim.delivered(0) == to_a):
            now += 0.5
            sim.run(until=now)
        if sim.delivered(1) != to_b or sim.delivered(0) != to_a or sim.overlaps():
            raise SystemExit("fm-relayed: the session did not deliver, or overlapped")
        a.disconnect()
        limit = now + 300.0
        while now < limit and not (a.state is State.IDLE and b.state is State.IDLE):
            now += 0.5
            sim.run(until=now)
        sim.run(until=sim.t + 15.0)
        if c.relayed == 0:
            raise SystemExit("fm-relayed: the digipeater relayed nothing")
        return [ra, rb, rc]

    return run


def closing_hold_ends(morse_slave: bool = False) -> list[Recorder]:
    """ADR-0127 §12: the slave decodes its master's closing identifier and its closing hold ends
    there, so the master's next call, made once its identifier is over, is answered at its first
    quick try. With a slave in Morse the master cannot tell it ends its hold, and its call back
    waits out the slave's worst case."""
    if morse_slave:
        a, b, ra, rb = _pair(WIDE, identifier_s=5.5, sender={"identify_by": "data"})
    else:
        a, b, ra, rb = _pair(WIDE, identifier_s=5.5, identify_by="data")
    rng = random.Random(61)
    sim = TwoStationSim(a, b, snr_db=10.0, seed=61)
    a.connect("KK4XYZ")
    a.send(_message(rng, 800))
    sim.run(until=40.0)
    a.disconnect()
    t = sim.t
    while (a.state is not State.IDLE or a.identifier_owed) and t < 200.0:
        t += 0.05
        sim.run(until=t)
    sim.run(until=t + 0.5)
    a.connect("KK4XYZ", heard_db=10.0)
    a.send(_message(rng, 400))
    sim.run(until=sim.t + 60.0)
    a.disconnect()
    sim.run(until=sim.t + 60.0)
    return [ra, rb]


def fast_slave_aborts() -> list[Recorder]:
    """The called station aborts a fast session (ADR-0165) mid-transfer: still idle, it reads
    the master's next header with the session's counts and answers it with a DISC in its slot
    (ADR-0052); then a master aborts one, its leaving DISCs going as the session's."""
    a, b, ra, rb = _pair(WIDE, seeds=(111, 112), fast=(True, True), reply_wait_s=0.0)
    rng = random.Random(111)
    sim = TwoStationSim(a, b, snr_db=25.0, seed=111)
    a.connect("KK4XYZ")
    a.send(_message(rng, 200000))
    sim.run(until=60.0)
    b.abort()
    sim.run(until=200.0)
    a.connect("KK4XYZ")
    a.send(_message(rng, 200000))
    sim.run(until=260.0)
    a.abort()
    sim.run(until=400.0)
    return [ra, rb]


SESSIONS: dict[str, Callable[[], list[Any]]] = {
    "clean-wide": clean_wide,
    "weak-narrow": weak_narrow,
    "good-wide-field": fading_field(WIDE, "good", 6.0, 31, 1500),
    "moderate-narrow-field": fading_field(NARROW, "moderate", 3.0, 32, 400),
    "poor-wide-field": fading_field(WIDE, "poor", 3.0, 33, 1500),
    "outage": outage,
    "dead-path": dead_path,
    "aborts": aborts,
    "leaving": leaving,
    "slow-drain": slow_drain,
    "probes": probes,
    "identifiers": identifiers,
    "ladder": ladder,
    "ladder-unheard": ladder_unheard,
    "measure-unread": measure_unread,
    "late-station": late_station,
    "simultaneous": simultaneous,
    "called-again": called_again,
    "phantom-storm": phantom_storm,
    "ramp": ramp,
    "stranded": stranded,
    "split": split,
    "harq-limit": harq_limit,
    "vox": vox,
    "cut-header": cut_header,
    "floor-memory": floor_memory,
    "answer-gap": answer_gap,
    "idle-identifier": idle_identifier,
    "rescued-count": rescued_count,
    "echo-path": echo_path,
    "measure-silent": measure_silent,
    "left-header": left_header,
    # the rate controller's own (from the second review's vectors, ADR-0099)
    "unheard-wide": unheard(WIDE, 41, 10.0),
    "unheard-narrow": unheard(NARROW, 42, 4.0),
    "lopsided-narrow": lopsided(NARROW, 43, 6.0),
    "lopsided-wide": lopsided(WIDE, 44, 4.0),
    "floor-in-flight": floor_in_flight(45),
    "edge-at-the-end": floor_in_flight(46, WIDE, 6.0, 1000),
    "own-choice": own_choice(47),
    # the call of protocol 13 (ADR-0126)
    "calls": calls,
    "call-six": call_six,
    "call-again": call_again,
    # the data identifier (ADR-0127)
    "data-identifiers": data_identifiers,
    "data-identifier-ends": data_identifier_ends,
    "ident-heard": ident_heard,
    # a call asked to last, to a station that scans (ADR-0129); last, so that the blob table's
    # indices of every session before it stay as they were
    "call-lasting": call_lasting,
    # hand-overs and endings (ADR-0135); after every session before it, for the same reason
    "hand-overs": hand_overs,
    # a call's own try count (ADR-0126 §12); last, for the same reason
    "call-tries-asked": call_tries_asked,
    # a called station whose caller it has not heard since its acceptance (ADR-0146); last, for
    # the same reason
    "caller-stops": caller_stops,
    # an air of one family (ADR-0119 §2.1) and the level a block goes at (ADR-0117); last, for
    # the same reason
    "one-family": one_family,
    "one-family-levels": one_family_levels,
    # the FM air (ADR-0119); last, for the same reason
    "fm-air": fm_session,
    "fm-other-protocol": fm_other_protocol,
    "fm-other-rate": fm_other_rate,
    "fm-headers": fm_headers,
    # a lost try in a room of 22 (ADR-0151 §2.8); last, for the same reason
    "fm-try-lost": fm_try_lost,
    # a session through a digipeater (ADR-0152); last, for the same reason
    "fm-relayed": fm_relayed(),
    "fm-relayed-weak-leg": fm_relayed(weak_leg=True, seed=87),
    "fm-relayed-chat": fm_relayed(chat=True, seed=88),
    # the chat capability (ADR-0155); last, for the same reason
    "chat-called-only": chat_capability(False, True, 91),
    "chat-both": chat_capability(True, True, 93),
    # a call withdrawn after it was answered (K3JSJ); last, for the same reason
    "call-withdrawn": call_withdrawn,
    # the fast session (ADR-0165); last, for the same reason
    "fast-clean": fast_session((True, True), 28.0, 101, 30000, 9000),
    "fast-field": fast_session((True, True), 21.0, 103, 9000, 2000, "moderate"),
    "fast-weak": fast_session((True, True), -4.0, 105, 500, 200),
    "fast-calls-older": fast_session((True, False), 20.0, 107, 6000, 600),
    "older-calls-fast": fast_session((False, True), 20.0, 109, 6000, 600),
    # a decoded closing identifier ends the slave's closing hold (ADR-0127 §12); last, for the
    # same reason
    "closing-hold-ends": closing_hold_ends,
    "closing-hold-morse-slave": lambda: closing_hold_ends(morse_slave=True),
    # a called station whose caller identifies before anything of the session is read (ADR-0146
    # §5); last, for the same reason
    "caller-identified": caller_identified,
    # a leaving station reads and sends a fast session's control frames as the session did; last,
    # for the same reason
    "fast-slave-aborts": fast_slave_aborts,
    # protocol 14 (ADR-0170), last so the sessions before keep their blobs
    "grid-wide": grid_session(WIDE, 6.0, 1.0, 121, 12000, 4000),
    "grid-narrow": grid_session(NARROW, 26.0, 1.0, 123, 6000, 1500),
    "long-on-flutter": grid_session(WIDE, 6.0, 10.0, 125, 8000, 3000),
    "grid-weak-narrow": grid_session(NARROW, 2.0, 3.0, 127, 800, 300),
    # a call held behind an aborted session's sign-off (K2MO, 2027-01-01); last, for the same
    # reason
    "call-after-abort": call_after_abort,
}


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--out", default="core/aether-link/tests/data/granted_vectors.json")
    args = ap.parse_args()
    sessions = []
    for name, run in SESSIONS.items():
        recorders = run()
        sessions.append({"name": name, "stations": [r.doc() for r in recorders]})
        steps = sum(len(r.trace) for r in recorders)
        print(f"{name}: {steps} steps")
    document = {
        "note": "Generated by tools/make_granted_vectors.py from the Python reference model: "
        "every input of protocol 8's engine through these sessions, and every action. Payloads "
        "are indices into blobs.",
        "blobs": BLOBS.table,
        "sessions": sessions,
        "call_timing": call_timing(),
    }
    out = Path(args.out)
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(
        json.dumps(document, separators=(",", ":")) + "\n", encoding="utf-8", newline="\n"
    )
    print(f"wrote {out} ({out.stat().st_size // 1024} kB)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
