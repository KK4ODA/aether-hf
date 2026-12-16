"""The FM digipeater (ADR-0152): a station that relays a session between two stations that may
not hear each other, inside the master's schedule.

A digipeater C takes part in a session between A (the caller, the master) and B only as an
echo. It learns the session from A's call, which names it (:class:`~aether_model.link.frames.
ViaBody`), and from then on relays every transmission of either station whose opening frame it
decoded — the call's connect request, an acceptance, a header, an answer, a DISC, a DISC_ACK — in
the relay slot that transmission grants it: a slot at level 0 after the transmission's end
(:meth:`GrantedEngine._relay_start`). It sends only the frames it decoded, each unchanged and in
its own place, so a frame it missed leaves a silence where the frame was, and B reads the relay as
it would read A's transmission with that frame lost; the transmission's end, which B's slot is
anchored on, is where all three stations reckon it. It never keys outside a relay slot, never
relays a relay, and keys no later than the slot's slack allows: past it, the relay is dropped
and the exchange is a silent slot, which the master handles as it handles any.

Nothing here decides anything about the session: rate, acknowledgements and the end stay A's and
B's (ADR-0152 §2.3, §2.4).
"""

from __future__ import annotations

import contextlib
from dataclasses import dataclass, field

from aether_model.link.frames import (
    CAP_VIA,
    AcceptFrame,
    ConnectBody,
    DataKind,
    GrantFrame,
    GrantKind,
    ViaBody,
    decode_data,
    is_acceptance,
    is_identification,
)
from aether_model.link.granted import (
    Action,
    Event,
    GrantConfig,
    GrantedEngine,
    SlotTransmit,
)
from aether_model.link.phy import Container, PhyTiming, SoftFrame, TxFrame

SESSION_FORGET_S = 120.0
"""A session the digipeater has heard nothing of for this long is forgotten: past a relayed
session's link timeout, about 90 s on FM (ADR-0152 §2.7)."""


@dataclass
class RelayTransmit(SlotTransmit):
    """A relay: the frames the digipeater decoded, each at its place in the transmission it
    repeats."""

    offsets: list[float] = field(default_factory=list)
    """Each frame's start after the first frame's place (after :attr:`lead_s`), seconds: a
    frame the digipeater missed leaves its place silent."""


@dataclass
class _Session:
    caller: str
    called: str
    session: int
    turnaround: dict[str, float] = field(default_factory=dict)
    """Each station's turnaround, as its call or acceptance stated it: a relay waits it out."""
    heard_at: float = 0.0


@dataclass
class _Heard:
    """A transmission being heard, opened by a frame that names its session."""

    session: _Session
    sender: str
    start: float
    """The first frame's place."""
    end: float
    """Where the transmission's frames end, as its opening frame states it."""
    last_floor: bool
    lead_s: float
    frames: list[tuple[float, TxFrame]] = field(default_factory=list)
    """Each decoded frame's start and what to send again."""
    closing: bool = False
    """The transmission is a DISC_ACK: the session is over once it is relayed."""


class Digipeater:
    """Relay sessions through this station (ADR-0152). The simulator drives it as it drives an
    engine."""

    def __init__(
        self,
        callsign: str,
        timing: PhyTiming,
        config: GrantConfig | None = None,
    ) -> None:
        self.my_call = callsign.upper()
        self.timing = timing
        self.cfg = config or GrantConfig()
        self._engine = GrantedEngine(self.my_call, timing, self.cfg, seed=0)
        """Used only for the slot arithmetic all three stations share."""
        self.now = 0.0
        self.actions: list[Action] = []
        self._sessions: dict[int, _Session] = {}
        """Sessions through this station, by their whole session number."""
        self._calls: dict[int, tuple[float, ConnectBody, SoftFrame, bytes]] = {}
        """A call's connect request heard, waiting for the frame that names the digipeater: by
        session number, with the frame's end."""
        self._heard: _Heard | None = None
        self._due: tuple[float, float, _Heard] | None = None
        """A relay decided: when to hand it over, where its slot starts, what it carries."""
        self._in_flight = 0
        self.relayed = 0
        """Transmissions relayed."""
        self.dropped = 0

    # ── what the simulator calls ──────────────────────────────────────

    def drain(self) -> list[Action]:
        out, self.actions = self.actions, []
        return out

    def next_deadline(self) -> float | None:
        times = []
        if self._heard is not None:
            times.append(self._decide_at(self._heard))
        if self._due is not None:
            times.append(self._due[0])
        return min(times) if times else None

    def tick(self, now: float) -> None:
        self.now = max(self.now, now)
        heard = self._heard
        if heard is not None and self.now >= self._decide_at(heard) - 1e-9:
            self._heard = None
            self._decide(heard)
        due = self._due
        if due is not None and self.now >= due[0] - 1e-9:
            self._due = None
            self._send(due[1], due[2])
        self._forget()

    def on_preamble(self, t_start: float, now: float, frame_s: float | None = None) -> None:
        self.now = max(self.now, now)

    def on_tx_done(self, now: float, frames_end: float | None = None) -> None:
        self.now = max(self.now, now)
        self._in_flight = max(0, self._in_flight - 1)

    def on_tx_cut_unread(self, now: float) -> None:
        self.on_tx_done(now)

    def on_tx_dropped(self, now: float) -> None:
        self.now = max(self.now, now)
        self._in_flight = max(0, self._in_flight - 1)
        self.dropped += 1

    def send(self, data: bytes) -> None:
        raise RuntimeError("a digipeater has no program of its own here")

    def on_frame(self, frame: SoftFrame, now: float) -> None:
        self.now = max(self.now, now)
        self.tick(now)
        if getattr(frame, "relay", False):
            return  # never a relay of a relay
        payload, _ = frame.decode(None)
        if payload is None:
            return  # only what was decoded is sent again
        heard = self._heard
        if heard is not None and heard.start - 1e-6 <= frame.t_start < heard.end - 1e-6:
            if frame.container is Container.DATA:
                self._data_of(heard, frame, payload)
            return
        if heard is not None and frame.t_start >= heard.end - 1e-6:
            self._heard = None
            self._decide(heard)
        if frame.container is Container.CONTROL:
            self._control(frame, payload)
        else:
            self._opening_data(frame, payload)

    # ── what opens a transmission ─────────────────────────────────────

    def _control(self, frame: SoftFrame, payload: bytes) -> None:
        if is_identification(payload):
            return  # each station identifies itself; the relay is the digipeater's own
        if is_acceptance(payload):
            acc = AcceptFrame.decode(payload)
            sess = self._sessions.get(acc.session)
            if sess is None:
                return
            sess.turnaround[sess.called] = acc.turnaround_s
            self._open(sess, sess.called, frame, payload, end=frame.t_end, lead=True)
            return
        ctl = None
        with contextlib.suppress(ValueError):
            ctl = GrantFrame.decode(payload)
        if ctl is None:
            return
        sess = self._by_low_bits(ctl.session)
        if sess is None:
            return
        # a header is the caller's, every other control frame may be either station's: the
        # sender's turnaround only sizes the relay's gap, so the longer of the two is taken when
        # it cannot be told
        sender = sess.caller if ctl.kind is GrantKind.HEADER else ""
        end = frame.t_end + ctl.count * self.timing.data_frame_s_for(0)
        heard = self._open(sess, sender, frame, payload, end=end, lead=False)
        heard.closing = ctl.kind is GrantKind.DISC_ACK

    def _opening_data(self, frame: SoftFrame, payload: bytes) -> None:
        try:
            header, body = decode_data(payload)
        except ValueError:
            return
        if header.kind is not DataKind.CONNECT_REQ:
            return  # a data frame without its opening frame: the relay slot is unknown
        req = None
        with contextlib.suppress(ValueError):
            req = ConnectBody.decode(body)
        if req is not None:
            if req.caps & CAP_VIA:
                self._calls[header.session] = (frame.t_end, req, frame, payload)
            return
        via = None
        with contextlib.suppress(ValueError):
            via = ViaBody.decode(body)
        if via is None or via.via != self.my_call:
            return
        call = self._calls.pop(header.session, None)
        if call is None or abs(call[2].t_end - frame.t_start) > 0.05:
            return  # the connect request of this try was not read: nothing to relay it with
        _, req, first, first_payload = call
        sess = _Session(req.src, req.dst, header.session, {req.src: req.turnaround_s})
        self._sessions[header.session] = sess
        heard = self._open(sess, req.src, first, first_payload, end=frame.t_end, lead=True)
        self._data_of(heard, frame, payload)
        self.actions.append(Event("relaying", f"{req.src} to {req.dst}"))

    def _open(
        self,
        sess: _Session,
        sender: str,
        frame: SoftFrame,
        payload: bytes,
        *,
        end: float,
        lead: bool,
    ) -> _Heard:
        sess.heard_at = self.now
        heard = _Heard(
            session=sess,
            sender=sender,
            start=frame.t_start,
            end=end,
            last_floor=frame.floor,
            lead_s=self.timing.call_lead_s if lead else 0.0,
        )
        heard.frames.append((frame.t_start, self._again(frame, payload)))
        self._heard = heard
        return heard

    def _data_of(self, heard: _Heard, frame: SoftFrame, payload: bytes) -> None:
        heard.frames.append((frame.t_start, self._again(frame, payload)))

    @staticmethod
    def _again(frame: SoftFrame, payload: bytes) -> TxFrame:
        return TxFrame(
            frame.container,
            payload,
            mode=frame.mode,
            rv=frame.rv,
            floor=frame.floor,
            follows=frame.follows or 0,
            relay=True,
        )

    def _by_low_bits(self, low: int) -> _Session | None:
        for number, sess in self._sessions.items():
            if number & 0x7F == low:
                return sess
        return None

    # ── the relay ─────────────────────────────────────────────────────

    def _decide_at(self, heard: _Heard) -> float:
        """Once every frame of the transmission has had its decode budget."""
        return heard.end + self.cfg.decode_budget_s[int(heard.last_floor)]

    def _turnaround(self, heard: _Heard) -> float:
        known = heard.session.turnaround
        if heard.sender in known:
            return known[heard.sender]
        return max(known.values(), default=0.0)

    def _decide(self, heard: _Heard) -> None:
        start = self._engine._relay_start(heard.end, heard.last_floor, self._turnaround(heard))
        hand_over = max(self.now, start - self.timing.tx_latency_s)
        self._due = (hand_over, start, heard)
        if hand_over <= self.now + 1e-9:
            self._due = None
            self._send(start, heard)

    def _send(self, start: float, heard: _Heard) -> None:
        if self._in_flight:
            self.dropped += 1
            return  # still on the air with an earlier relay: never two at once
        first = heard.start
        frames = [f for _, f in heard.frames]
        offsets = [t - first for t, _ in heard.frames]
        length = heard.lead_s + (heard.end - first)
        self.actions.append(
            RelayTransmit(
                frames,
                length,
                not_after=start + self.cfg.slack_s,
                not_before=start,
                lead_s=heard.lead_s,
                cause="relay",
                offsets=offsets,
            )
        )
        self._in_flight += 1
        self.relayed += 1
        if heard.closing:
            self._sessions.pop(heard.session.session, None)

    def _forget(self) -> None:
        if not self._sessions:
            return
        stale = [n for n, s in self._sessions.items() if self.now - s.heard_at > SESSION_FORGET_S]
        for number in stale:
            self._sessions.pop(number)
