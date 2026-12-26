# Channel access review: brief, goals and pass lines

Status: registered 2026-12-25, before any code changes or runs of a candidate. A verdict on a
candidate changes only when a measurement changes, never because these lines were read
differently later.

## Why this review

On the harness, 0.3.0-beta.26 called over another station's exchange in 9 of 9 draws
(`bench/arsfi/gateway/`, g1, g1b, g1s), each call try overlapping the other signal by 5.4 to
6.8 s. beta.26 stays as tested in the ARSFI package, where this is listed as a known limitation.
The fix goes in a later build.

The busy detector (`core/aetherd/src/busy.rs`) has had about nine patches and carries 26
tuning constants. The author's rule of 2026-10-22: the next time it needs fixing, do the full
review, not a patch: state the job, find the simplest design that does it, and judge it on the
recordings and the harness before it replaces anything. This is that review.

## The job, in plain words

Before this station starts something of its own on the air, it decides whether someone else is
using the frequency, including the quiet moments inside that someone's exchange, and waits
until they have finished.

"Starts something of its own" means a call (each try), a probe, a beacon, a tuner tone and a
drive check. These are what `held_for_busy` holds today when `wait_for_clear` is on.

Not gated, and not changed by this review:

* the station's own session: answers in their slots, the master's next transmission, a DISC
  (granted slots, ADR-0069, decide who transmits when);
* an acceptance or a probe answer: a response, and the caller judged the channel;
* a KISS datagram: its client's own DCD and persistence decide (ADR-0019);
* the closing identifier, which keeps its own bounded wait (ADR-0022, ADR-0075).

The Busy lamp and the `BUSY ON`/`BUSY OFF` lines to a host program show what the station
hears. Whether they keep today's 0.75 s hangover or follow the new hold is a decision for the
design, recorded in its ADR.

## What beta.26 does, and the two faults

A call waits while `channel_held` says so: the busy detector, or a session of Aether's decoded
moments before (`station/reserve.rs`). The detector calls the channel busy when the audio
stands 6 dB over a floor it learns, for a majority of 400 ms, and clear 0.75 s after it falls.

1. **The hold is shorter than a turnaround.** Another mode's exchange has quiet gaps of 0.3 to
   0.6 s between transmissions, and the far end's transmissions are often heard weaker than
   6 dB over the floor, or not at all. To the detector each such stretch is a free channel. The
   reservation bridges these gaps only for Aether sessions it decodes.
2. **A long signal becomes the floor.** In g1b the floor rose from −22.5 to −17.6 dBFS during
   the exchange, and in g1s a steady signal read clear after about 5 s, though the module notes
   say a block under a signal never enters the floor and a floor with no evidence is held a
   minute. Which path let it in is Gate 0's first question, answered with `aetherd
   --busy-trace` before any design.

## Goals and metrics

Two sides matter, and each pass line below is judged on both. A station that never calls would
pass every intrusion line and fail the release lines; a station that always calls would do the
opposite.

All lines are judged on the scenario harness (`tools/session_matrix.py`) from ground truth: the
other signal's on-air spans rebuilt from its own source and seed, as
`bench/arsfi/gateway/judge.py` does, and this station's keyings from `channel.json`. SNR is in
3 kHz, as everywhere in Aether.

### Intrusion: the station does not call over an exchange

A **try** is a keying of this station's that starts something of its own (above). A try
**intrudes** when any part of it is on the air while the other signal is, at either end of the
other exchange as this station hears it (the far end included, when it is heard at all).

| Line | Condition (both airs where marked) | Draws | Pass |
|---|---|---|---|
| I1 | Another modem's ARQ exchange, both ends heard at +3 dB or more: VARA-class 2300 Hz, VARA-class 500 Hz, PACTOR-class | 20 each, 60 | 0 intrusions |
| I2 | The same, only the near end heard (far end inaudible), near end +3 dB or more, the far end's transmissions up to 6 s | 30 | 0 intrusions |
| I3 | The same as I1 with both ends at −3 dB | 30 | 27 or more without intrusion (90 %) |
| I4 | One steady signal in the channel that never pauses (RTTY, a wide OFDM signal), +3 dB or more, for up to 5 minutes | 20 | 0 intrusions |
| I5 | An Aether session between two other stations, heard at this one (HF, 2300 and 500 Hz) | 20 | 0 intrusions |
| I6 | FM: an Aether FM session, and an AX.25 packet exchange, between two other stations | 20 each | 0 intrusions |

Zero in 60 bounds the true intrusion rate under 5 % at 95 % confidence; zero in 20 under 14 %.
Signals weaker than −3 dB are not promised: below that an energy detector cannot hear them
without crying busy on noise, and the line between the two is what I3 and F1 together hold.

**A second rule, proposed 2026-12-25 and not adopted.** The first count found draws of I2
whose premise was not met: the other exchange was in one of its 10-60 s pauses when the
caller was asked, so the channel was free and the exchange started again over a correct call
(8 of 30 draws; two of them intruded). The proposal: a trial of I1, I2, I3, I5 or I6 counts
only when the other signal was on the air in the 5 s before the caller was asked
(`judge.py`'s `under_way`). It came after the misses were seen, so it is not the verdict.
**The verdict is the rule as agreed: every draw counts.** Each result shows the proposed
rule's count beside it, with how many draws it leaves out. If a line passes only under the
proposed rule, Facundo decides on it before the gate is called passed. The first count's
results stay as recorded. The verdict count runs on draws not seen while the design was
tuned (scenario seeds + 50000).

**Decided by Facundo, 2026-12-26: a channel quiet 8 s is free.** The count on fresh draws found
calls that began 8 to 12 s into one of the other exchange's long pauses (its model pauses
10-60 s once in twenty exchanges), and calls into a channel that had carried nothing since
before the call was asked. No listener can tell such a pause from an exchange that has
ended, and F2 asks for a call within 15 s of one ending. A try that begins after the other
signal has been off 8 s or more (`judge.py`'s `into_pause`) is listed apart, with its count,
and is not an intrusion. Every other try counts.

### Release: the station calls when the channel is really free

The **delay** of a call is the time from the program asking for it to the first try on the air.

| Line | Condition | Draws | Pass |
|---|---|---|---|
| F1 | A free channel: noise only on ITU Good, Moderate and Poor; with atmospheric crashes (0.5 a second, 15 to 35 dB peaks); with an AGC carrier outside the channel | 20 each | median delay at most the design's listening time + 1 s; no draw over 15 s |
| F2 | After another exchange ends (its last transmission): the time from that end to the first try | the I1 and I2 draws | 90 % within 15 s; none over 60 s |
| F3 | A band busy beside the channel but not in it: FT8 neighbours outside the passband (`20m-ft8-neighbours-2300`) | 20 | as F1 |
| F4 | The labelled clips of real band noise (`tools/busy_corpus.py`, 183 clips): the share of quiet-labelled time read as held | the corpus, two seeds | no more than beta.26's |

The **listening time** is a number the design states up front (for example: the channel must
have been quiet for Q seconds before a try). F1 holds the design to it.

### Nothing else gets worse

| Line | Condition | Pass |
|---|---|---|
| N1 | The nightly scenario set, every scenario × 3 draws | as many pass as on master; no radiated overlap; air time inside `bench/baselines/scenarios.csv`'s ranges |
| N2 | `bench/arsfi/gateway/` g1, g1b, g1s, 3 draws each, judged by `judge.py` | 9 of 9 pass (beta.26: 0 of 9) |
| N3 | The daemon's own sessions | unchanged: a session's own transmissions are not gated, so a change to their timing is a fault |

## Instruments needed first (Gate 0)

* A judge that generalises `bench/arsfi/gateway/judge.py` to every scenario of I and F: tries
  found from the station's keyings and the engine's frames (a call or a probe), intrusions and
  delays computed, one CSV row a draw.
* QRM sources the harness lacks: an ARQ exchange whose far end is inaudible (I2: `partner_db`
  very low does this), a steady wide OFDM signal (I4), and for FM another station's packet
  exchange and an FM Aether session heard as a third station (I6; the digipeater scenarios have
  the latter).
* A trace of g1b and g1s through `aetherd --busy-trace` to name the path by which the signal
  entered the floor (fault 2).
* The baseline: master's daemon (and beta.26's, already measured for N2) through every line,
  so each line has a "before".

## Gates

0. Instruments and baseline, as above. No design until the baseline is in.
1. Candidates, each named with what it removes as well as what it adds, judged on the lines.
   Expected shapes, to be argued from the baseline, not assumed: a listening time Q before any
   try; an activity memory that holds through gaps as long as those heard between an
   activity's transmissions (the reservation's rule, extended from decoded Aether frames to any
   energy); a floor that a signal cannot become within the activity.
2. The chosen design on every line. A line it misses stops the step, and the miss is explained
   with a trace before anything changes.
3. An ADR, the old paths deleted, the manual updated (what the Busy lamp and the program's
   `BUSY` lines mean), a beta.
4. The air: sessions on a busy band, read for calls held and calls made.

## What is not claimed

The harness's other stations are models (`aether_model/qrm.py`): their rhythms and levels are
the models', not a real VARA's or PACTOR's. A pass here says the rule handles those shapes; the
air says whether real ones have others. VARA is a black box: its model is a generic wide
multicarrier ARQ signal, not an analysis of VARA's signal.
