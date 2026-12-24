# Rate review 6, round 2: the screen

Run on 2026-12-23/24 by `runs/shard2.sh` on four 4-core containers, at commit 12e7248c, daemons
`aetherd-b25` (SHA-256 12a13d60…) and `aetherd-r2` (28037a31…). Judged by `runs/judge.py` by
`05-round2.md` §4, written and approved before any run; its output is
`/mnt/project-files/rate-review-6/screen2/JUDGEMENT.txt`.

## Verdict

**All three candidates are dropped, and by the stop rule the review stops.** beta.25's controller
stays.

Aggregate B/min over the same 20 seeds a channel (ARSFI's measure: delivered bytes over the sum
of minutes from call to last byte, a failure counting 40 minutes):

| | MPP | ratio | MPG | ratio | delivered |
|---|---|---|---|---|---|
| beta.25 | 1,649 | | 1,945 | | 40 of 40 |
| D, block resolved | 1,445 | ×0.877 | 1,649 | ×0.848 | 40 of 40 |
| E, half-life 48 | 1,606 | ×0.974 | 2,002 | ×1.030 | 40 of 40 |
| F, both | 1,407 | ×0.853 | 1,955 | ×1.005 | 39 of 40 (MPP s19401 not within 40 min) |

The pass line was MPP ×1.10 and MPG ×1.00 with all delivered; a narrow miss MPP ×1.07–1.10 or
MPG ×0.97–1.00. None comes near: the best MPP ratio is E's ×0.974. No invariant was broken and no
radiated overlap was counted in any run.

## Valid trials

All four machines reran beta.25 on MPP draws 0–5 first: 24 of 24 matched step 2 to the second.
beta.25's draws 0–9 are round 1's (same daemon, same harness); its draws 10–19 ran in this
screen.

## What it says

D did what `05-round2.md` §2 asks: on draw 2 it changed rung 17 times where today's controller
changed 44. Steadier choices bought nothing, because they were not better choices. On that draw's
trace, with each block's copies counted together, rungs 5 to 11 read within a few B/s of each other
(22–29 B/s per second of frame air), and D went back to rung 5 eleven times. Step 2 measured the
opposite in whole sessions: held at rung 11, MPP delivered +19.8 % against the free controller,
at rung 10 +17.9 %, at rung 7 −25.6 % (`01-diagnosis.md`). So the rung matters, and the
controller's measure (bytes per second of the frames' own air) does not see what makes rungs 10
and 11 better on this channel. What it leaves out was not measured; the turns and headers each
transmission costs, which the account does not charge, are a candidate. E, a longer memory alone,
is within the screen's noise on both channels (±8 % at 95 % on twenty draws).

Two rounds and six candidates have now been screened against today's controller on Path B's
channels. None of the six rules found the better rung, and none improved MPP by the 10 % set as
worth shipping. On these twenty draws beta.25 itself delivers every message and meets ARSFI's
1,500 B/min on both channels (MPP 1,649, MPG 1,945).
