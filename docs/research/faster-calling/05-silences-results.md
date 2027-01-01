# Calls without the long silence: harness results

Status: results, 2027-01-01. Plan and pass lines: `04-plan-silences.md` (agreed with the author
before any run). R was built as ADR-0171 (see *Outcome*).

## Verdict

Neither candidate passes every line. Both remove the long silence (S1) and cost nothing on good
paths or to scanning gateways (S2, S3). Both miss S4, the weak-path reach, at 2300 Hz:

- **Q** (C C C C H repeated, no pause, 10 tries) misses it clearly: a weak call to a scanning
  gateway connected 5 of 20 against today's 15, and a weak fixed-dial Moderate call 9 of 20
  against 14.
- **R** (today's plans, pause removed) misses it narrowly in one cell: weak fixed-dial Moderate
  at 2300 Hz connected 10 of 20 against 14 (the line is 12). Its other five weak cells are equal
  or better, and over all six it connected 85 against today's 82.

## Runs

Three arms on one daemon build (bench switch `AETHER_CALL_SCHEME`: empty, `Q10`, `R`), 360
calls each: the scanning grid (120), the D, Pgood, N, Pweak and G-weak sets of
`scratch/make_silences.py` (240). Judge: `scratch/judge04.py BASE CAND`. Under a bench scheme
the ADR-0058 move to 500 Hz is off, so every try stays at the call's bandwidth, as today's
default call (which never reaches the move) does.

## Results by line

S1, the longest silence between tries of an unanswered call (line 7 s):

| Call | Today | Q | R |
|---|---|---|---|
| Plain, 2300 Hz | 22.6 s (5 tries, 46.6 s) | 5.6 s (10 tries, 53.5 s) | 5.1 s (5 tries, 29.1 s) |
| Plain, 500 Hz | 22.1 s (2 tries, 35.7 s) | 6.6 s (10 tries, 118.4 s) | 4.6 s (2 tries, 18.2 s) |
| Lasting, 2300 Hz | 24.1 s (9 tries, 98.2 s) | 6.6 s (12 tries, 66.8 s) | 6.6 s (9 tries, 80.7 s) |
| Lasting, 500 Hz | 23.1 s (7 tries, 95.7 s) | 6.6 s (10 tries, 118.4 s) | 5.6 s (7 tries, 78.2 s) |

S2, scanning gateways, 120 calls (line: median no more than 1 s slower): today 9.9 s, Q 9.9 s,
R 9.9 s; all 120 connect in every arm. Pass for both.

S3, good one-channel paths, 40 calls (line: every call connects, median no more than 1 s
slower): 40 of 40 in every arm, median 6.0 s in every arm. Pass for both.

S4, weak paths (line: each cell at most 2 fewer connected than today, of 20):

| Cell | Today | Q | R |
|---|---|---|---|
| Scanning gateway, Moderate, 2300 Hz | 15 | **5** | 16 |
| Scanning gateway, Moderate, 500 Hz | 18 | 19 | 20 |
| Fixed dial, Good, 2300 Hz | 10 | 12 | 13 |
| Fixed dial, Good, 500 Hz | 13 | 20 | 13 |
| Fixed dial, Moderate, 2300 Hz | 14 | **9** | **10** |
| Fixed dial, Moderate, 500 Hz | 12 | 20 | 13 |

S5 (reported): no invariant fault and no radiated overlap in any arm. D (reported): the default
call to a three-dial gateway connected 30 of 40 today, 40 of 40 with Q, 30 of 40 with R.

## Why Q loses weak 2300 Hz calls

At −16 dB the quick OFDM tries are not read (they read down to about −12 dB); only the
both-ways tries' tone parts are. Q makes one such try in five. A lasting call to a scanning
gateway is 12 tries under Q, 2 of them both-ways, against today's 9 tries, 6 of them both-ways.
At 500 Hz Q to a station not heard there is ten both-ways tries, which is why it gains there.

## Why R's miss may be a draw

R sends the same tries as today, only sooner. The cell that missed (10 against 14) has a paired
mean difference of +33.5 s with an interval of −11.1 to +77.8 s, and the Good cell, the slow
fade the pause was written for, went the other way (13 against 10). Twenty draws a cell give a
spread of about ±2 calls. Fresh draws of that cell would say whether the miss holds.

## Rerun of R's missed cell (rule written before reading)

This cell is rerun because R missed it; the other cells are not rerun. To keep that from tilting
the result, the rule is fixed here before the fresh draws are read: the fresh 20 draws
(`--variant 1`, seeds + 1000) are pooled with the first 20 for both today and R, and R passes
the cell if it connects at least today's count less 4 of the 40 (the same 10 % allowance as
S4's 2 of 20). Both the first and the fresh 20 are reported whichever way it goes.

## Outcome

The rerun was not made. The author chose R as it stood ("build R, no more testing"), with six
tries by default and a random part in each gap, and it was built as ADR-0171.
