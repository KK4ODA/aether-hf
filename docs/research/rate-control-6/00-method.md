# Rate review 6: the rate controller at ARSFI's weak point

Written 2026-12-23 before any run of this review, under the author's rule of that day: the
goal, the metric and the pass lines are settled from the governing text first, and a verdict
changes only when a measurement changes. Nothing below is changed after a run without saying
so here, with the date and the reason.

## 1. The governing text

ARSFI, *Modem acceptance standard*, 3 December 2026 (the copy read is the PDF the author
supplied). The passages that decide this review, word for word:

* §2, Path B: "At 0 dB in each of MPG and MPP, run 20 fresh calls with a 32,000-byte attachment
  and a 40-minute deadline. Require at least 18 verified deliveries out of 20 and aggregate
  goodput of at least 1,500 bytes/min in each profile."
* §3: "Start timing at the call command. A success requires the complete attachment to be
  verified by SHA-256 within the deadline. Compute goodput as total successfully delivered
  attachment bytes divided by total elapsed minutes across attempts. Count failed attempts as
  zero bytes and charge the full deadline."
* §3: "Use WGN (one path), MPG (two paths, 0.5 ms delay and 0.1 Hz Doppler spread) and MPP (two
  paths, 2 ms and 1 Hz)." "Balance send direction, vary channel realizations independently
  across trials and record seeds where available."
* A2: "Calibrate before scoring. At each receive input, measure the mean-square signal with
  noise disabled and the mean-square noise with the signal muted. Use active transmit audio and
  average fading power over a representative interval or ensemble." "Keep the noise fixed during
  a trial." "Verify each nominal point to within ±1 dB in both directions." "Use the same profile
  and SNR target for both directions."
* A3, weak-signal screen: "At 0 dB, complete at least four of five trials and reach at least
  1,500 verified bytes/min in each of MPG and MPP. Begin every call at 0 dB."

## 2. What is measured, and how

* **The point.** 0 dB on MPG and MPP, each direction calibrated as A2 says:
  `bench/arsfi/link_weak.py --reference ofdm --back ofdm`. A clean transfer with the noise off
  reads +0.46/−0.13 dB (MPG) and +0.16/−0.30 dB (MPP) against that reference
  (`bench/arsfi/weak/RESULTS.md`, 2026-12-23), inside A2's ±1 dB. The in-trial S:N is recorded but
  is not a validity check: it moves with the mix of OFDM and tone frames.
* **The metric.** Aggregate goodput per profile, as §3 defines it: delivered bytes over elapsed
  minutes from the call to the last byte, a failed trial counted as 0 bytes and 40 minutes.
* **A valid trial.** The harness ran its scenario to the end with no broken invariant and no
  radiated overlap. A trial that fails for the bench's own fault (a port collision, a daemon that
  did not start) is rerun and listed; it never counts as zero.
* **The bench.** The harness (`tools/session_matrix.py`) on this folder's IONOS channel, two
  daemons, no mail program. It differs from ARSFI's Path B in two ways, said with every result:
  station A always calls and sends (ARSFI balances the direction; A2 sets both directions alike,
  so the harness's channel is symmetric), and seeds are s, s+1000, s+2000, … (§3's independent
  realizations).
* **The build.** master `0906775` (v0.3.0-beta.25), built from source (daemon SHA-256 `12a13d60b358efbf…`).

## 3. Step 2: is there a loss to win?

Before any candidate, measured at the point of §2 on MPP and MPG:

1. The free controller, 6 draws a profile.
2. The same draws with both stations' data pinned to one rung (`--pin`), for rungs 7, 8, 9, 10
   and 11 on MPP, and 8, 9 and 10 on MPG. The best pinned rung bounds what a controller that
   held one rung could get. It is a bound only for holding one rung: a controller that moved
   with the fades could do better.
3. Each run read with `tools/rung_reading.py` and `tools/c1_replay.py`: for every rung used,
   frames sent, first-copy decodes, decodes by combining, air spent, and data per second of air;
   and what the controller expected each rung to deliver against what it delivered.

**Decision rule, fixed now.** If the best pinned rung's aggregate is less than 10 % above the
free controller's on MPP (paired by draw), there is no rate review: it is reported and stopped.
If it is 10 % or more, step 2's reading must name the rule that leaves the gain behind before
any candidate is written.

## 4. Pass lines for a candidate (step 3, after the author's OK)

Judged on 10 paired draws a scenario, the candidate against beta.25 on the same seeds:

* **R1, ARSFI.** MPP aggregate goodput at least 10 % higher; MPG not lower; every trial delivered.
* **R2, typical paths, no worse.** No typical scenario's median time more than 3 % longer:
  `40m-strong-moderate-mail-2300`, `40m-strong-good-mail-2300`, `30m-weak-qsb-reply-2300`,
  `80m-strong-qsb-mail-2300`, `80m-strong-deep-fades-mail-2300` (review 5's field-matched paths),
  `80m-weak-wide-test-2300`, `20m-dx-moderate-2300`, `40m-winlink-exchange-2300`,
  `80m-steady-mail-2300`.
* **R3, survival.** Three draws each of `quick-awgn-2300`, `40m-good-throughput-2300`,
  `15m-equatorial-flutter-2300`, `40m-rtty-contest-2300`, `40m-moderate-2300-vara-qrm`,
  `20m-long-path-echo-2300`, `80m-band-closes-2300`: each passes in as many draws as beta.25 or
  one fewer, no radiated overlap anywhere, no median air time more than 25 % longer. Survival only,
  never a reason to choose.
* **R4, the air.** The recorded two-sided 2300 Hz sessions replayed through the candidate's
  controller (`c1_replay.py`) choose no faster rung than beta.25 where beta.25's choice decoded
  at least 80 % on the first copy.

The sizes: on MPP at A2 the free controller's three draws spread about 5 % (1,622 to 1,803
B/min), so the paired difference of ten draws has a standard error near 2.2 %, and a 10 % gain
stands about four errors clear. A narrow miss goes to the author with its trace; it does not pass
by rule. Then a Winlink Express screen on HAM-MiniPC (A3: five trials a profile), and only after
a release, Path B there.
