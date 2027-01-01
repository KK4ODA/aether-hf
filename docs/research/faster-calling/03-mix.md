# Faster calls: the mix M beside today's call and T4

M (three quick C tries, then today's H tries) is as fast as T4 on a scanning gateway and keeps
today's weak-path reach. It misses one line narrowly: on one channel at Moderate -16 dB its first
call comes up later, because its first tone part goes 9.2 s after today's. By the plan a narrow
miss goes to the author with its trace (00-plan.md §5).

Same sets, seeds and tools as 02-harness.md; M is `AETHER_UNHEARD_PLAN=CCC+H` on the same code
(amendment 3). 310 runs.

## The three calls side by side

| measure | today | T4 | M |
|---|---|---|---|
| Grid median T (120 calls) | 11.0 s | 6.2 s | 6.2 s |
| Grid paired mean difference | | -5.8 s [-6.6, -5.0] | -5.7 s [-6.5, -4.9] |
| Grid up within 10 s / 20 s | 35 % / 89 % | 77 % / 93 % | 77 % / 94 % |
| Slowest dial count's median T | 15.3 s | 8.1 s | 8.1 s |
| Default call to a 3-dial gateway, connected | 21 of 40 | 40 of 40 | 40 of 40 |
| One channel, good path, median T | 8.2 s | 2.8-2.9 s | 2.8-2.9 s |
| One channel, Moderate -16 dB, connected | 9 of 20 | 4 of 20 | 10 of 20 |
| One channel, Moderate -16 dB, median T (2300 / 500 Hz) | 141.2 / 240 s | 240 / 240 s | 148.0 / 146.3 s |
| One channel, Moderate -16 dB, up within 20 s | 7 of 20 | 0 of 20 | 0 of 20 |
| Lasting call at -16 dB to a 3-dial gateway, connected | 16 of 20 | 4 of 20 | 18 of 20 |
| Default unanswered call, channel time | 22.4 s (H H) | 20.2 s (C C C H C) | 25.6 s (C C C H H) |
| Lasting unanswered call (call_s 54) | 7 tries, 82.8 s | 11 tries, 74.2 s | 9 tries, 85.3 s |
| Invariant faults | 0 | 0 | 0 |
| Hidden callers: radiated overlaps / collisions | 64 / 46 | 31 / 36 | 62 / 58 |

## Verdict by line

* **L1** pass: median 0.56 of today's, interval below 0, every dial count faster (the slowest
  cell, Moderate 500 Hz 4 dials, 15.2 s to 8.1 s; its own paired interval [-5.0, +1.3] crosses 0
  on 10 draws).
* **L2** good cells pass (8.2 s to 2.8-2.9 s). The Moderate -16 dB cells miss: at 2300 Hz the
  median is 6.8 s later than today's (the line allows 1 s), and at both bandwidths no call is up
  within 20 s where today has 3 and 4 of 10. Reach in those cells is kept (10 of 20 against 9).
  The cause is the order: today's first try is an H, whose tone part a weak path can read at once;
  M's first tone part starts 9.2 s later, after three C tries that path never reads. Ten draws a
  cell: the medians have wide intervals ([-96.7, +105.2] s at 2300 Hz).
* **L3** pass: 25.6 s of 30 s for a default call; a lasting call 2.5 s longer than today's, within
  one try.
* **L4** pass.

The AWGN -20 dB cells connect no call on any build and judge nothing.

## Reported

Hidden callers: M's radiated overlaps (62) are today's (64), and its collisions are 58 against 46.
T4 halved the overlaps because its tries are short; M's H tries are today's, so two callers that
cannot hear each other overlap as often as today.

## What is left to choose

M gives T4's speed on scanning gateways and good paths and keeps weak calls connecting, at the
cost of a weak one-channel call coming up about 9 s later in some draws. T4 is a little shorter
on the air but loses weak calls. Today's call is the slowest everywhere but first to read a weak
caller's tone part.

## Correction (2027-01-01): M's channel time is 33.7 s, over L3

Building M in the model found the L3 figure wrong. `scratch/channel_time.py` takes the pause as
the gap before the last try beyond the largest gap before it. For M that largest gap is a quick
try's (3.4 s), so it also took away the 5 s that the first both-ways try listens for its answer.
Measured in the model as ADR-0126 R1′ counts it (the time from the first try to the end of the
last try's listening, less the pause alone; `test_a_call_nobody_hears_holds_the_channel_*`), on
both airs:

| plan | channel time | first tone part starts |
|---|---|---|
| today, H H | 24.1 s | 0 s |
| T4, C C C H C | 25.7 s | 9.2 s |
| M, C C C H H | 33.7 s | 9.2 s |
| C C H H (not run on the harness) | 30.3 s | 5.8 s |
| C H H (not run on the harness) | 27.0 s | 2.9 s |

So M misses L3 (30 s) by 3.7 s. The harness's other results for M stand; only this line changes.
