# Faster calls: the timing screen

The screen ranks the candidates; it decides nothing (plan §4.1). Quick tries every 2.9 s (T4)
are the only timing-only change that moves a call to a scanning gateway: on a good path its
median time to connect falls from 10.7 to 5.5–8.4 s and its share up within 20 s rises from
74–100 % to 93–100 %. Dropping or shortening the pause (T1) and alternating quick and both-ways
tries (T2) change almost nothing. On a weak path T4 is much worse, because quick tries are OFDM
frames that a weak path does not read. The harness now runs today's call and T4.

`scratch/screen.py` draws 4 000 calls a cell. Each candidate's try starts come from the model
engine's `call_offsets` (`scratch/offsets.py` prints them); the F candidates shorten each try
by the frames' difference. The gateway is ADR-0129 §11–§12 as rules of thumb: a 4 s dwell plus
up to 1 s drawn, 0.5 s deaf after a move, a tone part read if it began at most 2.6 s before the
gateway arrived, an OFDM part lost if it began before, a 19.2 s linger after a tone frame heard
and not read. A part heard from its start is read with probability p: good 1/1 (OFDM/tone),
middle 0.7/1, weak 0/0.5. T is from the first try's start; a call that fails counts as its end
+ 60 s.

## Default calls

| candidate | plan | channel time, pause left out |
|---|---|---|
| today | H H | 22.0 s |
| T4 | C C C H C | 26.3 s |
| T4b (screen only) | C C H C | 14.4 s |

T4's default is the longest of its pattern within L3's 30 s (`/tmp/fc_l3.py`, the engine's
offsets): C C C H C H would be 35.6 s.

## Good path, median T / share up within 20 s

| candidate | 2 dials | 3 dials | 4 dials | default call, 3 dials | one channel |
|---|---|---|---|---|---|
| today | 10.7 / 100 % | 10.7 / 89 % | 19.0 / 74 % | 10.7 / 56 % | 8.0 / 100 % |
| T1 | 10.7 / 100 % | 10.7 / 88 % | 19.0 / 75 % | 10.7 / 56 % | 8.0 / 100 % |
| T2 | 10.7 / 100 % | 10.7 / 88 % | 13.6 / 75 % | 10.7 / 56 % | 8.0 / 100 % |
| T4 | 5.5 / 100 % | 8.4 / 100 % | 8.4 / 93 % | 5.5 / 100 % | 2.6 / 100 % |
| F1 | 7.9 / 87 % | 7.9 / 91 % | 13.4 / 77 % | 7.9 / 52 % | 5.2 / 100 % |
| F2 | 7.9 / 100 % | 7.9 / 91 % | 10.2 / 90 % | 7.9 / 91 % | 5.2 / 100 % |
| F3 | 4.2 / 100 % | 6.5 / 100 % | 12.5 / 91 % | 6.5 / 100 % | 2.0 / 100 % |

## Weak path (OFDM part never read, tone part half the time)

| candidate | 2 dials | 3 dials | 4 dials | default call, 3 dials | one channel |
|---|---|---|---|---|---|
| today | 21.7 / 36 % | 21.7 / 25 % | 32.7 / 17 % | 43.1 / 25 % | 43.1 / 50 % |
| T4 | 44.0 / 38 % | 138.2 / 23 % | 151.2 / 18 % | 97.8 / 24 % | 19.8 / 50 % |
| F1 | 16.1 / 60 % | 16.1 / 57 % | 24.3 / 46 % | 93.3 / 25 % | 7.9 / 50 % |
| F2 | 18.4 / 63 % | 29.9 / 49 % | 29.9 / 46 % | 95.8 / 48 % | 18.4 / 75 % |

The middle path (OFDM part read 70 %) falls between and orders the candidates as the good path
does. The medians move in steps because each candidate's tries sit on a fixed grid; read the
columns as a ranking.

## What the screen says

On a good path what makes a call fast is how often a try starts, not how long the pause is: a
gateway on the caller's dial for 4–5 s at a time catches a try only if one begins in that
window, and today's tries begin 11 s apart. T1 and T2 keep that spacing, so they are dropped
from the harness. T4 starts a try every 2.9 s for 9 s, then a both-ways try for a weak path.

Its cost is the weak path: there the quick tries are wasted air and the both-ways tries come
less often than today's, so a weak call takes longer and fails more. The plan judges reach only
by report (the author's choice of speed first), and the harness's weak cells will measure it.

F1 and F2 (a call in control frames) help most on a weak path, because a 3.2 s tone frame
fits a 4 s dwell where a 5.4 s one does not. They change the air protocol; they wait until the
timing-only result is in.
