# Faster calls: plan and criteria

*Registered 2026-12-31 20:57Z: the author agreed it as written, before any run. The author's view: Aether's client does not call often enough, against VARA HF, which
he sees call every few seconds. The case that raised it: ND1J's calls to the scanning gateway
KK4ODA-1 on 2026-12-31, two both-ways tries 28–30 s apart, both made while the gateway was on
another dial.*

## 1. Today's call (master `1055cb4`, v0.3.0-beta.41)

ADR-0126 with its amendments, and ADR-0129 §2.5 and §11 for a call that must last a scan.

* A station not heard in 15 minutes gets both-ways tries (H): the robust OFDM data frame (1.05 s)
  and tone-24 (5.36 s), 6.41 s on the air. One heard strong gets C C C S, one heard weak S S.
* Tries start 11.0 s apart (13.0 s from the eighth): the try, the slot granted for a floor
  acceptance, and slack.
* Before the last try the caller is silent for `call_pause_s` (15 s) and a random part up to one
  try. The default two-try call H H puts its tries 26–34 s apart and ends 39–45 s after it began.
* A call given `call_s` (RadioPost's call to a scanning gateway) makes the fewest tries, 2 to 15,
  whose tries before the pause span `call_s`: *n* + 2 tries for *n* dials.
* A scanning gateway dwells 4–5 s on a quiet dial, notices a try heard partway through, and then
  lingers 19.2 s for the next one (ADR-0129 §11).

VARA HF's try length and spacing are not measured here and will not be: VARA is a black box in
every file (CLAUDE.md), and nothing published gives its call timing. The author's observation
("every few seconds") is the reference for the question, not a target number.

## 2. Scope (the author's answers, 2026-12-31)

| question | answer |
|---|---|
| Which calls | Both kinds, the scanning gateway first: calls to a gateway that scans, and calls to a station on one channel, which must get no worse. |
| What is faster | Both: a lower median time to connect, and a larger share of calls up within 20 s of the first try. |
| Weak-signal reach | Speed first. Reach is reported, not judged. |
| What goes on the air | Measure both kinds of candidate: timing only (today's frames), and new, shorter call frames (a link protocol bump, carried in the same bump as the weak-OFDM work if adopted). The author decides after the numbers. |
| An unanswered call | The default call may hold the channel up to 30 s when nobody answers (today about 22 s). A lasting call keeps its `scan_s`. |
| Collisions | Reported, not judged. |

## 3. Measures

* **Time to connect**, T: from the start of the call's first try on the air to the session up at
  the caller. A call not up within its own length plus 60 s counts as that.
* **Share within 20 s**, Q20: of the calls, how many are up within 20 s of the first try.
* **Channel time of an unanswered call**, U: from the first try's start to the end of the last
  try's listening, the silent pause left out (as ADR-0126 R1′ counts it); and the call's end.
* **Reported only:** reach (calls connected at −20 … −8 dB on the model bench), collisions (two
  hidden callers to one gateway: the time to the first session, and radiated overlaps), keyed
  seconds per call.

T and Q20 count only over the draws whose path today's call connects within the budget, so that a
candidate is not credited for, or charged with, a path change.

## 4. Instruments

1. **The timing model** (`docs/research/scanning/scratch/scan_timing.py`, `call_schedules.py`,
   extended): each candidate's schedule from the model engine against a gateway scanning 1–4
   dials, 6 000 calls a cell, a part decoded with probability 1 (good) or 0.5 (weak). A screen:
   it ranks candidates and drops the hopeless ones; it decides nothing.
2. **The harness** (`tools/session_matrix.py`), which decides:
   * **G, the scanning grid**: `make_grid.py`'s S3 cells (+10 dB, AWGN and ITU Moderate, both
     airs, 2, 3 and 4 dials, ten phases of the scan each, `connect call_s=scan`), 120 runs an arm.
     A weak cell (Moderate, 3 dials, at the SNR where one try decodes about half the time, ten
     phases, both airs) is run and reported.
   * **D, the default call to a scanning gateway** (David's case: no `call_s`): the same good
     cells, 3 dials, the plain `connect`. Reported, not judged: RadioPost's fix makes these calls
     lasting ones.
   * **P, one channel**: a station on one dial called with the default call, +10 dB and at the
     half-decode SNR, AWGN and Moderate, both airs, the call placed at ten offsets, 80 runs an arm;
     and the call to a station heard strong lately (C C C S).
   * **N, nobody answers**: the default call and a 3-dial lasting call to a station that is not
     there, both airs, ten draws each. U and the end from the caller's log.
   * **H, hidden callers** (`40m-gateway-hidden-callers-2300` and its `after-N` variants from the
     calling study), ten draws an arm: reported.
   Each arm runs the same draws (scenario seeds, `--variant`), so results pair by draw.
3. **The model bench** (`tools/bench_calls.py`), both airs, AWGN/Good/Moderate/Poor, −20 … +8 dB,
   30 calls a cell: reach, reported.

The baseline arm is today's build; candidates are built into the model behind a bench switch
first, then the port, as earlier call studies were.

## 5. Pass lines

A candidate passes when all of these hold:

* **L1, the scanning gateway is faster (G).** Over the 120 runs, the median T at most 0.85 of
  today's, and the paired mean difference in T below 0 with its 95 % bootstrap interval
  (10 000 resamples, seed 1) below 0. Q20 at least 15 points over today's. No dial count (2, 3, 4)
  with a median T over today's.
* **L2, one channel is no slower (P).** Median T at most today's + 1 s, and Q20 no lower than
  today's less 5 points, both on the good cells and on the half-decode cells.
* **L3, an unanswered default call** ends its channel time within 30 s on both airs, every draw;
  a lasting call within its `scan_s` + one try, as today.
* **L4, nothing breaks**: every harness invariant holds in the runs (no frame keyed on a wrong
  dial, no key held over its limit, no host told `CONNECTED` while not listening).

A narrow miss goes to the author with its trace; it does not pass by rule. If several candidates
pass, the one with the lowest median T on G is proposed, with the timing-only one beside it if it
also passes, so the author can weigh the protocol bump.

## 6. Candidates (registered before any run)

Timing only (today's frames, every build interoperates):

* **T1, no pause in a lasting call and a pause of 5 s in the default call.** Tries back to back
  at 11 s; the default call becomes three tries within 30 s.
* **T2, quick tries between both-ways tries** for a station not heard lately: H C H C …, each C
  the 1.05 s OFDM frame listened for in OFDM. A gateway dwelling 4–5 s meets some try about every
  6 s on paths the OFDM frame decodes.
* **T3, the gateway listens longer to a quick try**: the dwell rule unchanged, but an OFDM call
  frame heard and not decoded starts the linger as a floor one does. Paired with T2 only.

New call frames (a link protocol bump):

* **F1, the call in control frames** (ADR-0126 §2's first design, with today's acceptance): a
  quick try of 0.43 s, a floor try of 3.2 s, a both-ways try of 3.6 s; tries about 6–7 s apart.
  The callsigns travel at the head of the session as §2.4 described. On the model bench this design
  lost reach and connected slower on weak paths (ADR-0126 §6); reach is now reported only.
* **F2, F1 with quick tries between** (the F1 frames in T2's pattern).

Each candidate also sets its own `scan_s` rule if its tries come faster (the linger is derived
from the longest gap between tries, ADR-0129 §11); a gateway on an older build keeps its linger,
and a run with the old gateway and a new caller is reported for each candidate.

## 7. Order

1. The author agrees this plan (or changes it). Nothing is run before.
2. The timing model on today's call and every candidate.
3. The harness baseline: today's build on G, D, P, N, H.
4. Candidates through the harness in the order the timing model ranks them, two at a time on the
   container's cores.
5. Results, with the reach and collision reports, to the author, who picks what to build.

## 8. Amendment 1 (2026-12-31, before any run of a measure)

Reading the engine's own schedules (`scratch/offsets.py`, `GrantedEngine.call_offsets`) showed
that T2 gains little: the slot a both-ways try grants is sized for a floor acceptance, so a
quick try can follow it only 11.0 s later, and the pattern H C H C puts a try every 11.0 and
2.9 s in turn (a pair every 13.9 s). Quick tries alone go every 2.9 s, as C C C S does today for
a station heard strong. Two candidates are added, the pass lines unchanged:

* **T4, three quick tries before each both-ways try** for a station not heard lately: C C C H,
  repeated. A try every 2.9 s for 8.7 s, then a both-ways try for a weak path.
* **F3, T4's pattern in F1's frames.**

The default call of each candidate is the longest of its pattern whose channel time stays within
30 s (L3); a lasting call repeats the pattern until it spans `call_s`.

## 9. Amendment 2 (2026-12-31 21:54Z, before any T4 run)

Today's grid connects 107 of 120 calls (89 %) within 20 s, so L1's "Q20 at least 15 points over
today's" could not be met by any candidate. The author chose to drop that clause: L1 judges on the
median T and the paired mean difference alone, and Q20 (and the share within 10 s, 35 % today) is
reported. Nothing else changes.

## 10. Amendment 3 (2026-12-31 22:36Z, before any run of M): the mix that keeps the tone parts

T4 failed L2 (02-harness.md): on a weak fading path only an H try's tone part is read, and T4
sends fewer of them. Candidate **M** is three quick C tries first, then today's H tries:
`C C C H H` by default (23.7 s of channel time, the pause left out; two tone parts, as today), and
`C C C H H ...` for a lasting call, as many H tries as fit its `call_s`. On a weak path it loses
the time of the three C tries, about one H try in a lasting call. The bench switch is
`AETHER_UNHEARD_PLAN=CCC+H` (prefix, then the body for each of the n tries). The coordinator
chose this step while the author is away; nothing from it ships.

M is judged on the same sets, seeds and lines as T4: L1 as amended (median T at most 0.85 of
today's, paired mean difference with its 95 % interval below 0, no dial count slower), L2 as
written (good and Moderate -16 dB cells; the AWGN -20 dB cells, where no call connects on either
build, are reported), L3 (default at most 30 s; lasting within `call_s` + one try), L4. Reported:
Q20, the share within 10 s, D, G-weak, hidden callers. M is then set beside today's call and T4.
