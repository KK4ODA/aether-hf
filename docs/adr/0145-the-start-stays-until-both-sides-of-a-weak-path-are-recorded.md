# ADR-0145: The start stays as it is until both sides of a weak path are recorded

**Status:** accepted, 2026-12-04 (the author: "close it, gather"). It closes the rate
controller's fourth review (`docs/research/rate-control-4/`) with no change to what a station
sends, and closes ADR-0128 by deleting its switch. No wire change, no configuration key.

## 1. Context

Four sessions on the air showed one loss: a RadioPost caller at 2300 Hz on a weak path cut its
opening into 150-byte blocks at rung 5 (tone100-153), and the blocks failed for minutes
(`00-brief.md` §1). Two were KG9NI's with KK4ODA-1 on 80 m at night, 2026-12-04, from readings
of −9.6 and −8.8 dB; the second never delivered its opening. The author reopened the controller
for the start alone (CLAUDE.md, *Reopened for the start*).

Gate 0 (`01-evidence.md`) measured the start against the paths the harness has:

* With HARQ, rung 5 is the best rung or within 16 % of it on ITU Good, Moderate and Poor from
  −12 to 0 dB; on a 7 ms echo (ITU NVIS) at −12 dB it delivers 3 blocks in 16 (§4.2).
* The weak tier's openings on Moderate and Poor cross in 17 to 172 s; on NVIS in 64 to 233 s
  (§3).
* One floor frame tells a 7 ms echo from a fading path from about −9 dB (§4.1).

That pointed at the echo, and the candidates prepared for Gate 1 acted on it. KK4ODA-1's audio of
KG9NI's frames then showed no echo (§7):

* A delay profile from each decoded frame, made again and fitted to the audio, shows a spread of
  1 to 5 ms and no ray at 7 ms above the measurement's floor of −8 to −9 dB. The same estimator
  finds ITU NVIS's second ray at −2 dB at −9 dB.
* No clock drift, and no impulse noise under his data frames.
* The path delivered less than ITU Poor at the readings the engine took, at every rung tried:
  tone-36 decoded 6 of 15 frames alone at a median of −10.9 dB, where ITU Poor at −12 dB decodes
  14 of 16; rung 5 decoded 1 of 23 copies over both sessions.
* The weak tier's calls read from 6 dB under to 5 dB over the scenario's SNR, and at their
  readings an echo is not told apart. A rule acting on an echo read from −9 dB would have changed
  the opening's first rung in at most 1 of the 9 NVIS draws.

No path in the harness delivers what KG9NI's did at those readings, so no candidate for the start
can be judged against his loss.

## 2. Decision

1. **The session's first rung stays C1's** (`first_mode`: the optimistic prior, the AWGN curve
   1 dB under the reading at 2300 Hz, 3 dB at 500 Hz; ADR-0111). Nothing in the rate controller
   or the engine changes what a station sends.
2. **ADR-0128 is closed, not adopted.** `GrantConfig.first_burst_try` and `first_burst_jump`, the
   controller's first try (`first_try`, `first_try_jump`, `first_try_mode`, `_end_first_try`) and
   the port's `with_first_try`, `with_first_try_jump` and `try_wait` are deleted, with the six
   granted vector sessions and eight controller traces that ran them, `tools/first_burst.py` and
   `model/tests/test_first_burst.py`. The study's results stay in `docs/research/first-burst/`;
   its tool runs at `5d15b51`.
3. **The four channels' penalty tables and `safe_first_mode` stay.** ADR-0144 sizes a slave's
   first room by them. That rung is the slave's own first rung or a more robust one: at 2300 Hz
   from −1.5 to +3 dB, and at 500 Hz from +1 dB up, the slave starts in OFDM while its room is
   counted in tone frames. The room then errs toward tone frames, which an OFDM answer fits and
   which costs nothing when the slave hears the header (ADR-0144 §3). ADR-0144 §2 says the slave
   starts at `safe_first_mode`; that held only with ADR-0128's switch on. Each controller trace of
   the link vectors now carries the tables and the rung they give each reading from −20 to
   +20 dB (`penalties`, `safe_first`), so the port is held to the model's there without the
   deleted traces.
4. **The review reopens on two-sided recordings.** It reopens when recordings with audio from
   both ends of a weak 2300 Hz path show what rung 5 and the floor's kinds meet there: KG9NI's
   side beside KK4ODA-1's, or another station's on such a path. The next step is a harness path
   that delivers what the recorded one did at the readings the engine took. Candidates are then
   judged on it with the review's criteria (`00-brief.md` §5, K1 split as the author decided).

## 3. What it removes

The first-burst switch and its variant in the model and the port, 6 granted vector sessions, 8
controller traces (about 255 000 lines of `link_vectors.json`), a 260-line tool and a 200-line
test. It adds two fields to each of the four remaining controller traces and their check in
`model_vectors.rs`.

## 4. Consequences

* A field build sends what it sent: the switch was off.
* The loss on the air stays. A caller on a path like KG9NI's will cut its opening into rung-5
  blocks from a −9 dB reading until recordings say what rung to start at.
* Two findings wait for the next review. A stuck block keeps the rung it was cut at for four
  copies whatever the choice has moved to (`01-evidence.md` §2). At −1.5 to −0.25 dB the start
  chooses rung 8 (BPSK ½), which delivered 14 to 66 % less than rung 5 on the ITU fading paths at
  −3 and 0 dB, 16 blocks a point (§4.3); report 19's session 2 is the case on the air.
* Kept for that review: the weak tier (`bench/scenarios/start/`, outside the nightly's glob; its
  KG9NI scenario is a Moderate path and does not stand for his), its measure
  (`start_summary.py`), and three readers of a recording in `scratch/`: `delay_profile.py` (a
  path's delay profile), `frame_fit.py` (the main ray's drift, the frequency response) and
  `frame_spectra.py` (the band's power during each kind of frame).
