"""The timing screen (plan §4.1): each candidate's call against a gateway scanning 1-4 dials.

Schedules come from the model engine's `call_offsets` (today's frames); F-candidates shorten the
parts and the gaps by the frames' difference (the acceptance and the slot are unchanged). The
gateway follows ADR-0129 §11-12 as rules of thumb:

* each visit: 0.5 s deaf after the move, then listening; dwell 4 s + U(0, 1) s;
* a part that starts while it listens is heard from its start: it holds the dial to the part's
  end and is read with probability p (OFDM part p_o, tone part p_t); a part heard and not read
  is a notice;
* a tone part already under way at the settle is read (first part erased) when it began at most
  2.6 s before, else noticed when at least 1 s of it is left; an OFDM part under way is lost;
* a notice keeps the gateway on the dial for the linger (19.2 s) from the notice;
* once a part is read the call is answered after the try's last frame: an OFDM acceptance
  (1.5 s to the caller's session) when the OFDM part was read, else a floor one (4.2 s).

T is from the first try's start. A call not read is counted at its own end + 60 s.
"""

import random
import statistics as st
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
sys.path.insert(0, str(ROOT / "model"))
from aether_model.frame.modes import WIDE  # noqa: E402
from aether_model.link.granted import GrantConfig, GrantedEngine  # noqa: E402
from aether_model.link.harness import bandwidth_capabilities, phy_timing  # noqa: E402

OFDM, TONE = 1.054, 5.36
F_OFDM, F_TONE = 0.43, 3.2  # control-frame calls (ADR-0126 §2.1)
LINGER, DEAF, ACC_O, ACC_F = 19.2, 0.5, 1.5, 4.2


def engine(pause: float = 15.0) -> GrantedEngine:
    c = GrantConfig(max_mode=WIDE.n_rungs - 1, capabilities=bandwidth_capabilities(WIDE.params))
    c.call_pause_s = pause
    return GrantedEngine("W4ODA", phy_timing(WIDE.params), c, seed=1)


def parts(kind: str, frames: str):
    o, t = (OFDM, TONE) if frames == "today" else (F_OFDM, F_TONE)
    return {"C": [("o", o)], "S": [("t", t)], "H": [("o", o), ("t", t)]}[kind]


def schedule(plan: str, frames: str, pause: float = 15.0):
    """[(start, [(family, offset, length)], try_end)] for a plan."""
    starts = engine(pause).call_offsets(plan)
    out, shift = [], 0.0
    for i, (kind, s) in enumerate(zip(plan, starts)):
        s -= shift
        ps, at = [], 0.0
        for fam, ln in parts(kind, frames):
            ps.append((fam, at, ln))
            at += ln
        out.append((s, ps, s + at + 0.05))
        if frames != "today":  # the try is shorter by the frames' difference
            shift += sum(ln for _, ln in parts(kind, "today")) - at
    return out


def plan_lasting(pattern: str, call_s: float, frames: str, pause: float) -> str:
    plan = pattern
    while True:
        sch = schedule(plan + pattern[0], frames, pause)
        if sch[-2][0] >= call_s:
            return plan + pattern[0]
        plan += pattern[len(plan) % len(pattern)]


def plan_default(pattern: str, frames: str, pause: float, cap: float = 30.0) -> str:
    best = pattern[:2] if len(pattern) >= 2 else pattern * 2
    plan = pattern[0]
    for k in range(2, 40):
        plan = (pattern * 20)[:k]
        if channel_time(schedule(plan, frames, pause)) <= cap:
            best = plan
        else:
            break
    return best


def channel_time(sch) -> float:
    """First try's start to the end of the last try's listening, the pause left out."""
    gaps = [b[0] - a[0] for a, b in zip(sch, sch[1:])]
    pause = max(0.0, gaps[-1] - max(gaps[:-1], default=gaps[-1])) if len(gaps) > 1 else 0.0
    last_listen = sch[-1][2] + 4.6
    return last_listen - sch[0][0] - pause


def one(sch, n, p_o, p_t, rng, scanning=True):
    tries = [(s + off, fam, ln, s, end) for s, ps, end in sch for fam, off, ln in ps]
    mine = rng.randrange(n)
    t = -rng.random() * n * 4.5
    k = rng.randrange(n)
    horizon = sch[-1][2] + 1
    while t < horizon:
        dwell = 4.0 + rng.uniform(0, 1) if scanning else 1e9
        if k != mine:
            t += dwell
            k = (k + 1) % n
            continue
        settle = t + DEAF
        leave = t + dwell
        notice = None
        for ps, fam, ln, ts, te in tries:
            if ps + ln <= settle:
                continue
            if ps >= leave:
                break
            p = p_o if fam == "o" else p_t
            if ps >= settle:  # heard from its start: hold to its end
                if rng.random() < p:
                    return te + (ACC_O if fam == "o" else ACC_F)
                leave = max(leave, ps + ln)
                if fam == "t":  # a tone frame reported undecoded is a notice
                    leave = max(leave, ps + ln + LINGER)
            elif fam == "t":
                if settle - ps <= 2.6:
                    if rng.random() < p:
                        return te + ACC_F
                    notice = settle
                elif ps + ln - settle >= 1.0:
                    notice = settle + 1.3
                if notice is not None:
                    leave = max(leave, notice + LINGER)
        t = leave if scanning else horizon
        k = (k + 1) % n
    return None


CANDS = {  # name: (pattern, frames, pause for the default call, pause for a lasting call)
    "today": ("H", "today", 15.0, 15.0),
    "T1": ("H", "today", 5.0, 0.0),
    "T2": ("HC", "today", 15.0, 15.0),
    "T4": ("CCCH", "today", 15.0, 15.0),
    "T4b": ("CCH", "today", 15.0, 15.0),
    "F1": ("H", "f", 15.0, 15.0),
    "F2": ("HC", "f", 15.0, 15.0),
    "F3": ("CCCH", "f", 15.0, 15.0),
}
PATHS = {"good": (1.0, 1.0), "middle": (0.7, 1.0), "weak": (0.0, 0.5)}
SCAN_S = {2: 49, 3: 54, 4: 59}


def summary(ts, budget):
    ts2 = [x if x is not None else budget for x in ts]
    return st.median(ts2), sum(x is not None and x <= 20 for x in ts) / len(ts)


def main():
    rng = random.Random(1)
    N = 4000
    print("default plans and channel time:")
    for name, (pat, fr, pd, pl) in CANDS.items():
        plan = "HH" if name == "today" else plan_default(pat, fr, pd)
        sch = schedule(plan, fr, pd)
        print(f"  {name:5} {plan:12} channel {channel_time(sch):5.1f} s, ends {sch[-1][2] + 4.6:5.1f} s,"
              f" starts {[round(s, 1) for s, _, _ in sch]}")
    for path, (po, pt) in PATHS.items():
        print(f"\n{path} path (p_ofdm {po}, p_tone {pt}): median T s / share within 20 s")
        for name, (pat, fr, pd, pl) in CANDS.items():
            row = []
            for n in (2, 3, 4):
                plan = ("H" * 7 if n < 4 else "H" * 8) if name == "today" else plan_lasting(pat, SCAN_S[n], fr, pl)
                sch = schedule(plan, fr, pl)
                ts = [one(sch, n, po, pt, rng) for _ in range(N)]
                m, q = summary(ts, sch[-1][2] + 60)
                row.append(f"{n} dials {m:5.1f} {q:4.0%}")
            dplan = "HH" if name == "today" else plan_default(pat, fr, pd)
            dsch = schedule(dplan, fr, pd)
            ts = [one(dsch, 3, po, pt, rng) for _ in range(N)]
            m, q = summary(ts, dsch[-1][2] + 60)
            row.append(f"default@3 {m:5.1f} {q:4.0%}")
            ts = [one(dsch, 1, po, pt, rng, scanning=False) for _ in range(N)]
            m, q = summary(ts, dsch[-1][2] + 60)
            row.append(f"1 chan {m:5.1f} {q:4.0%}")
            print(f"  {name:5} " + " | ".join(row))


if __name__ == "__main__":
    main()
