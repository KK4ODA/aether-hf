# Calls without long silences: plan and criteria

*Drafted 2027-01-01, not yet registered: the author agrees the criteria one at a time before any
run. Nothing here ships until the author has seen the result.*

The author called RadioPost gateways on the air on 2027-01-01 and found the call leaves too much
empty time between tries: the user waits and hears nothing. His proposal: a robust call repeated
at short intervals, up to the number in **Call tries**, as ARDOP does and Mercury can. He also
ruled that an unanswered call holding the channel costs nothing: a busy channel is good, since
other stations hear it and stay off. That removes line L3 of `00-plan.md` (30 s) for this study.

## 1. Today's call (master `ccaa9a1`, v0.3.0-beta.46)

ADR-0126 with ADR-0169. The model engine's own schedule (`GrantedEngine.call_offsets`, 2300 Hz;
500 Hz is the same), for a call nobody answers, with the pause at its longest:

| station called | plan | try starts (s) | silences between tries (s) | ends |
|---|---|---|---|---|
| not heard lately | C C C H H | 0, 2.9, 5.8, 9.2, 42.1 | 1.8, 1.8, 2.3, **26.5** | 48.5 s |
| heard strong | C C C S | 0, 2.9, 5.8, 29.5 | 1.8, 1.8, **22.7** | 34.9 s |
| heard weak | S S | 0, 30.3 | **25.0** | 35.7 s |
| 500 Hz, not heard at 500 Hz | H H | 0, 32.4 | **26.0** | 38.8 s |

C is the quick try (the robust OFDM data frame, 1.05 s, read down to about −12 dB), S the floor
try (tone-24, 5.36 s), H both back to back (6.41 s). The long silence is the pause before the last
try: 15 s plus a random part up to one try (ADR-0126 §7, §9). Every other silence is the slot the
try grants its acceptance: 1.8 to 3.8 s after a C try (the slot widens as tries go on, for a slow
station), 4.6 to 6.6 s after an S or H try (a floor acceptance is 3.2 s).

Why the pause exists: with only two tries, two tries close together can fall in one slow fade.
On the model bench (Good −16 dB, 2300 Hz) the pause took a call from 20 to 25 of 27 connecting;
30 s gained nothing over 15 s (`docs/research/calling/02-capped-call.md` §5). Its random part
keeps two callers that cannot hear each other from meeting the same way on the next try.

## 2. Candidates

Both change only the caller. Nothing changes on the air, and every build interoperates. A
scanning gateway's dwell and linger come from the longest gap between tries before the pause
(`call_gaps`, 13.0 s today); both candidates keep their gaps within it, so an older gateway keeps
catching them.

* **Q, quick tries fill the call.** Tries at short intervals for the whole call, no pause:
  * not heard lately: `C C C C H` repeated (a full try every fifth, for a weak path);
  * heard strong: `C C C C S` repeated;
  * heard weak: `S` repeated, about every 10 s;
  * 500 Hz to a station not heard at 500 Hz: `H` repeated, about every 11 s (a 2300 Hz listener
    cannot read a 500 Hz quick try, ADR-0126 §11).

  **Call tries** counts every try. With ten, a call to a station not heard lately puts its tries
  at 0, 2.9, 5.8, 9.2, **12.6 (H)**, 24.6, 28.5, 33.3, 38.2, **43.1 (H)** and ends at 49.5 s: its two
  full tries fall where today's do (9.2 and 42.1 s), and the 26.5 s pause becomes five quick tries.
  The longest silence is 5.6 s. A lasting call (RadioPost's call to a scanning gateway) repeats the
  pattern until it spans `call_s`, as today.
* **R, today's call without the pause.** The same plans as today, the pause and its random part
  removed; **Call tries** keeps its meaning. C C C H H ends at 27.1 s with 5.1 s its longest
  silence. The smallest change, set beside Q to show what the extra tries buy.

The bench switch is an environment variable read by the daemon, as in the earlier study; unset,
the call is today's.

## 3. Measures

* **Longest silence**, Smax: in a call nobody answers, the longest time between the end of one
  try's keying and the start of the next, from the caller's keyings in the harness's
  `channel.json`.
* **Time to connect**, T: from the call's first try to both stations in the session (the matrix's
  `call a X s`); a call not up within its own length plus 60 s counts as that.
* **Connected**: calls up within that limit, of the draws.
* **Reported only:** the share up within 10 s and 20 s, keyed seconds a call, how long an
  unanswered call lasts, and two callers that cannot hear each other (radiated overlaps,
  collisions).

## 4. Sets

The earlier study's harness sets (`00-plan.md` §4; `make_grid.py`, `scratch/make_arms.py`), each
candidate against beta.46 on the same scenarios and seeds, paired by draw:

* **G**, a gateway scanning 2, 3 or 4 dials, +10 dB, AWGN and ITU Moderate, both airs, ten phases
  of the scan each: 120 calls.
* **D**, the default call (no `call_s`) to a gateway scanning three dials: 40 calls.
* **P-good**, one channel, +10 dB, AWGN and Moderate, both airs: 40 calls.
* **P-weak**, one channel at −16 dB, ITU Moderate and ITU Good (Good is the slow fade the pause
  was for), both airs, 20 draws a cell: 80 calls.
* **G-weak**, a lasting call at Moderate −16 dB to a gateway scanning three dials, both airs, 20
  draws: 40 calls.
* **N**, nobody answers: each plan of §1, both airs, five draws each: 40 calls.
* **H**, the five hidden-callers scenarios, two seeds: reported.

## 5. Pass lines (agreed with the author 2027-01-01, one at a time, before any run)

* **S1, no long silence.** Agreed by the author 2027-01-01 19:17Z. In N, Smax at most 7 s for every plan, both airs, every draw (today
  22.7 to 26.5 s).
* **S2, scanning gateways no slower.** Agreed by the author 2027-01-01 19:16Z. On G, median T at most beta.46's + 1 s, and the upper end of
  the paired mean difference's 95 % bootstrap interval at most +1 s.
* **S3, good one-channel paths no slower.** Agreed by the author 2027-01-01 19:16Z. On P-good, median T at most beta.46's + 1 s, every
  call connected.
* **S4, weak paths.** Agreed by the author 2027-01-01 17:30Z: in each P-weak cell and in G-weak,
  connected at least beta.46's count less 2 (of 20).
* **S5, invariants.** The author chose 2027-01-01 19:17Z to report the harness's invariants
  (faults, radiated overlaps, collisions) beside the results, not to judge by them.

A narrow miss goes to the author with its trace. If both candidates pass, Q is proposed (it is
the author's scheme); R is there to show what the extra tries buy.

## 6. Order

1. The author agrees §5, one line at a time, and the meaning of **Call tries** under Q (agreed
   2027-01-01 19:17Z: it counts every try, default 10, about 50 s; the Setup choices follow the
   build).
2. The bench switch, built on beta.46's code (done: `AETHER_CALL_SCHEME`, cc59c137).
3. beta.46 and both candidates through every set, two arms at a time.
4. The results to the author, who decides what is built.
