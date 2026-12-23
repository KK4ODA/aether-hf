# Rate review 6, step 3: the screen (R1)

No candidate passes R1, and none misses narrowly. By the stop rule of `03-candidates.md` §6 the
review stops before R2–R4. The screen ran on 2026-12-23 from commit `1d3f377` (the judge is
`runs/judge.py`, its output `/mnt/project-files/rate-review-6/screen/JUDGEMENT.txt`).

## Equivalence

Four 4-core containers each ran beta.25 on MPP, draws 0–5, first. All four reproduced step 2 seed
by seed: 24 of 24 draws within a second of step 2's time, 1,706 B/min each. Splitting the screen
across machines changed nothing measured.

## Results

Aggregate goodput from the call (ARSFI's §3), ten paired draws a channel, A2's calibration. Every
one of the 60 candidate draws and the 20 beta.25 draws delivered; no invariant broke and no
radiated overlap occurred.

| Candidate | MPP, B/min (beta.25 1,644) | MPG, B/min (beta.25 1,888) | Verdict |
|---|---|---|---|
| A, try judged after combining | 1,658 (+0.8 %) | 1,829 (−3.1 %) | dropped |
| B, prior counting 4 copies | 1,512 (−8.0 %) | 1,853 (−1.9 %) | dropped |
| C, both | 1,564 (−4.8 %) | 1,768 (−6.3 %) | dropped |

R1 asked for MPP at least +10 % and MPG at least ×1.00; a narrow miss is MPP +7 to +10 % or MPG
0.97 to 1.00. A's MPG ratio (0.969) is just under the narrow band and its MPP gain is +0.8 %.

## What A did

Candidate A sent 13 % of its data frames at rungs 5 and 7 against beta.25's 5 %, and slightly
fewer at rungs 10–12 (51 % against 60 %), on MPP. Judging a try after its blocks combine did not
make the controller hold the faster rungs that step 2's fixed rungs showed to be better (+13 to
+20 %). Why is not settled: the try waits up to eight transmissions sending nothing new at the
tried rung, and a lost verdict still doubles the wait.

## Spread

Single draws range from 1,211 to 2,010 B/min on MPP for one build. For candidate A on MPP the ten
per-draw ratios to beta.25 run from 0.75 to 1.26, a standard deviation of 0.17, so the mean ratio
has a standard error of about 5 % (about ±11 % at 95 %). Ten paired draws can tell a 10 % gain
from none only roughly. No candidate's MPP aggregate came out above beta.25's by more than 1 %,
and two came out below.
