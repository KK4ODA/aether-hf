# Weak-signal studies: the shared method

Written 2026-12-28, before any run, under the author's rule of 2026-12-23: the goal, the metric
and the pass lines are settled from the governing text first, and a verdict changes only when a
measurement changes. Nothing below is changed after a run without an amendment at the end, with
its date and reason.

Three studies use this method, each in its own thread and its own file in this folder:

1. **Time spreading** (`01-time-spreading.md`): longer LDPC blocks, and codewords interleaved
   across the frames of a transmission, on tone frames and on the weak OFDM rungs.
2. **Overhead** (`02-overhead.md`): fewer pilots and shorter guard time in the weak and middle
   OFDM rungs.
3. **Reply and transmission length** (`03-reply.md`): an answer between the 0.43 s ordinary
   control frame and the 3.2 s tone-floor one, and longer weak-signal transmissions.

Each is a model study first. None changes the released modem or the air protocol. A candidate
reaches the harness only with the author's OK, through a bench-only switch whose default leaves
the daemon byte for byte as it is. Whatever passes goes into one protocol change, after the
author decides, so that users update once.

## 1. The goal

Agreed by the author on 2026-12-28 (13:32Z, "yes, open"): beat today's Aether at 0 dB on both MPG
and MPP, aiming for ARSFI's 1,500 B/min, with no loss on strong signals or short messages; every
result reported at equal average power (ARSFI's A2) and at equal peak power.

1,500 B/min is the aim, reported against every result. It is not a pass line: the pass lines in
§5 compare a candidate with today's build on the same draws.

## 2. The governing text

ARSFI, *Winlink HF Modem Acceptance Standard*, 3 December 2026, as quoted in
`docs/research/rate-control-6/00-method.md` §1 (branch `claude/rate-review-6`): Path B (§2),
goodput (§3: delivered attachment bytes over elapsed minutes from the call, a failed attempt
counting zero bytes and its whole deadline), the channels (§3: WGN; MPG, two paths 0.5 ms apart,
0.1 Hz Doppler; MPP, 2 ms, 1 Hz), A2's calibration (mean-square signal with the noise disabled,
mean-square noise with the signal muted, active transmit audio, each direction within ±1 dB, the
noise fixed during a trial), and A3's weak screen (0 dB, four of five trials, 1,500 B/min).

## 3. What is measured

### 3.1 The baseline

`v0.3.0-beta.32`, the newest release on 2026-12-28 (`tools/release.py check`: ok), its daemon
built from that tree. Each study records the commit and the daemon's SHA-256. A study that starts
after a newer release keeps beta.32 unless the author says otherwise, so the three studies compare
against one build.

### 3.2 The two noise references

Both directions share the reference; each direction is calibrated on its own (A2).

* **Equal average power (A2, decides ARSFI).** The noise is set against the mean square of the
  OFDM frames after the channel's calibrated mean gain: `bench/arsfi/link_weak.py --reference ofdm
  --back ofdm`. A clean transfer with the noise off, the way A2 calibrates, reads within 0.5 dB of
  that reference in both directions on MPG and MPP (`bench/arsfi/weak/RESULTS.md`, 2026-12-23).
* **Equal peak power (a real transmitter).** The noise is set against the tone frames, which are
  constant-envelope and sent at the OFDM frames' peak, 5.5 dB over their mean (`TONE_GAIN_DB`,
  ADR-0013): `--reference tone --back tone`. At the same S:N number this point is 5.5 dB harsher
  for OFDM frames and the same for tone frames.

The AriFacuPC comparison bench (`bench/ab/ARSFI-COMPARISON.md`, 2026-12-27) calibrates each point
on the data frames received in a trial at that point; for Aether those mix tone and OFDM frames,
so its 0 dB lies between the two references above. It is not used to judge these studies.

A candidate that changes the mean power of any frame (a new constant-envelope kind, a different
clip) keeps the same two references and reports each trial's measured S:N beside its result, so
a shift in the operating point is visible.

### 3.3 The metric

* **Harness (decides).** Aggregate goodput per channel and reference, §3's definition, over the
  draws: total delivered bytes over total minutes from the call to the last byte, a failed trial
  counting zero bytes and 40 minutes. The candidate against the baseline on the same seeds; the
  ratio of the two aggregates, with the per-draw paired ratios beside it.
* **Model (screens).** Each study's model stage predicts the same quantity for the rungs the link
  uses at the point: delivered bytes per minute in steady transfer, from measured decode
  probabilities (first copy and after each combined copy), the frames a transmission holds and the
  exchange time measured on the baseline's harness runs. A study whose model cannot make that
  prediction (study 3, whose gain is timing) predicts the exchange time instead and says so.

### 3.4 Draws and seeds

* **Harness, weak point.** 20 paired draws a channel and reference: seeds s, s+1000, …, s+19000
  from the scenario's own seed (`link_weak.py --seeds 20`), both arms on the same seeds. Station A
  calls and sends; ARSFI balances the direction, and A2 sets both directions alike, so the
  harness's channel is symmetric. Rate review 6 measured a per-draw paired ratio with a standard
  deviation of 0.17 on this point, so 20 draws give a standard error of about 3.8 % on the ratio,
  and a 10 % gain stands about 2.6 errors clear.
* **Model.** At least 400 codewords per point (the binomial standard error at p = 0.7 is 2.3
  points), on the real IONOS firmware (`bench/arsfi/ionos-stream`, Ion HF `f063c1b`), at three
  S:N values per reference: the point and 1.5 dB either side, so the slope is visible. Seeds are
  fixed in the script and recorded.
* **A valid trial.** The harness ran to its end with no broken invariant. A trial that fails for
  the bench's own fault (a port collision, a daemon that did not start, the channel server falling
  behind) is rerun and listed; it never counts as zero. A trial that fails within the modem counts.

### 3.5 Calibrating the model against the harness

Before any candidate, each study predicts the baseline's steady delivery at the A2 point on MPG
and MPP and compares it with the baseline's harness runs. If the prediction is more than 15 % off
the measured steady rate, the model's predictions are reported but do not screen candidates; the
study says why and goes to the author.

## 4. No loss: the bounds

"No loss" is judged on the harness, the candidate against the baseline on the same seeds.

* **Strong signals.** ARSFI's speed points (120,000 B, +20, +25 and +30 dB on WGN, MPG and MPP,
  `bench/arsfi/link_speed.py`), 5 paired draws a point. Loss: a point whose aggregate ratio is
  under 0.97, or the nine points' pooled ratio under 0.99.
* **Typical paths.** Rate review 5's field-matched scenarios and three more, 10 paired draws each:
  `40m-strong-moderate-mail-2300`, `40m-strong-good-mail-2300`, `30m-weak-qsb-reply-2300`,
  `80m-strong-qsb-mail-2300`, `80m-strong-deep-fades-mail-2300`, `80m-weak-wide-test-2300`,
  `20m-dx-moderate-2300`, `80m-steady-mail-2300`. Loss: a median air time more than 3 % longer.
* **Short messages.** `40m-winlink-exchange-2300`, `30m-weak-qsb-reply-2300` (also above),
  `40m-wle-p2p-500` and `80m-varac-chat-and-ping-500`, 10 paired draws each. Loss: a median time
  to deliver each message more than 3 % longer. A candidate that changes only the 2300 Hz air
  still runs the two 500 Hz scenarios, which must repeat the baseline's times.
* **Survival.** Three draws each of `quick-awgn-2300`, `40m-good-throughput-2300`,
  `15m-equatorial-flutter-2300`, `40m-rtty-contest-2300`, `40m-moderate-2300-vara-qrm`,
  `20m-long-path-echo-2300` and `80m-band-closes-2300`: each passes in as many draws as the
  baseline or one fewer, and no median air time is more than 25 % longer. Survival only, never a
  reason to choose.
* **Everywhere.** No radiated overlap, no broken invariant, every weak-point trial the baseline
  delivered also delivered.

A scenario that crosses its bound by less than 10 % is run again on 10 fresh draws (seeds
s+20000 on) before it counts as a loss, because the harness's steps land on the air clock a few
blocks apart from run to run; the verdict then rests on all its draws.

## 5. Pass and stop lines

Fixed before any run, for every candidate of the three studies.

* **Model screen.** A candidate goes to the harness, with the author's OK, only if its predicted
  steady delivery at the A2 point is at least 10 % above the baseline's on both MPG and MPP (the
  best rung of each arm, since the rate controller chooses), and not lower than the baseline's at
  the equal-peak point. Predicted gains of 5 to 10 % go to the author with their curves.
* **Study stop.** If no candidate of a study reaches a predicted +5 % on either channel at the A2
  point, the study stops and reports "no", with its curves. A clear "no" is a result.
* **Harness pass (R1).** At the A2 point: the aggregate goodput ratio at least 1.10 on both MPG
  and MPP, and every trial the baseline delivered delivered. At the equal-peak point: the ratio at
  least 0.97 on both. And none of §4's losses.
* **Narrow miss.** A ratio of 1.05 to 1.10 on a channel at the A2 point, or a §4 bound crossed on
  a single scenario after its rerun, goes to the author with its traces. It does not pass by rule.
* **Reported always.** Each arm's aggregate at both references against 1,500 B/min, the measured
  S:N of every trial, and the seeds.

## 6. What is not changed or judged

* **The rate controller.** Rate reviews 6 and 6b (2026-12-23/24) found no gain, so no study
  changes it. A candidate is judged with today's controller choosing; a rung held by `--pin` is an
  oracle, reported as one, and never decides a pass.
* **The 500 Hz air**, unless a study says otherwise in its own file before its runs.
* **The radio path** (AGC, ALC, keying delay): the harness has none. The equal-peak reference
  stands in for a transmitter's peak limit only.
* **Other modems' numbers.** ARDOP Burst's bench results stay out of this repository, its pull
  requests and issues, by the author's decision; its published design is cited, never its code.

## 7. Where results go

Each study writes its model script under `tools/` or its own folder here, its runs' CSVs in this
folder, and its verdict in its file, with the commit of every daemon it ran. Harness runs that are
split across machines name each shard's commit and check one equivalence cell first (the baseline
on 5 draws of MPP within 5 % of the unsharded value), as rate review 6 did.
