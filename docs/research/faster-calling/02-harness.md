# Faster calls: T4 on the harness

T4 (quick OFDM tries, `C C C H` repeated) passes L1, L3 and L4 and fails L2. A call to a gateway
scanning two to four dials comes up in 6.2 s at the median against 11.0 s today. On a one-channel
path at the half-decode SNR it connects 2 of 10 calls where today connects 4 or 5. The verdict is
the author's.

## Method

Today's build (`aetherd-base`, master at 1055cb4) and the same code with the bench switch
`AETHER_UNHEARD_PLAN=CCCH` (b8edf67, `aetherd-cand`), the same scenarios and seeds, paired by run
name. T is the matrix's `call a X s`: the `connect` step to both stations connected; a call that
did not connect counts 240 s. Sets as in 00-plan.md §4: the grid (120 calls, `make_grid.py`), the
arms (`scratch/make_arms.py`: D, P, N, G-weak, 180 runs), and the five hidden-callers scenarios at
two seeds. The P set was run again for the baseline after `make_arms.py` gave the called station a
fixed dial (the first P run had none and nothing connected); the T4 arm ran the fixed set.
`scratch/judge.py` and `scratch/channel_time.py` compute everything below. 610 runs in all.

## Pass lines

| line | today | T4 | verdict |
|---|---|---|---|
| L1 grid median T | 11.0 s | 6.2 s (0.56x) | pass |
| L1 paired mean difference | | -5.8 s [-6.6, -5.0] | pass |
| L1 by dial count, median T | 2: 9.6-10.9, 3: 15.1-15.3, 4: 15.1-15.2 s | 2: 4.5-6.1, 3: 8.1, 4: 8.0-8.1 s | pass |
| L2 one channel, good cells | 8.2 s, 40/40 up | 2.8-2.9 s, 40/40 up | pass |
| L2 one channel, Moderate -16 dB | 5/10 and 4/10 up, Q20 30 % and 40 % | 2/10 and 2/10 up, Q20 0 % | fail |
| L3 default unanswered call | H H, 22.4 s | C C C H C, 20.2 s | pass |
| L3 lasting call (call_s 54) | 7 tries, 82.8 s | 11 tries, 74.2 s | pass |
| L4 invariants | 0 faults in 310 runs | 0 faults in 310 runs | pass |

The AWGN -20 dB half-decode cells connect no call on either build: the SNR was extrapolated
(00-plan.md §4) and lies below both calls' reach. They judge nothing.

## Reported, not judged

* Q20 on the grid (amendment 2): 89 % today, 93 % T4. Within 10 s: 35 % today, 77 % T4.
* D, a default call to a gateway scanning three dials: today 5 or 6 of 10 connect (median 125 s
  with the failures at 240 s), T4 9 or 10 of 10 (median 8.0 s). Today's two H tries 32 s apart
  find the gateway on its dial about half the time; T4's five tries in 42 s nearly always do.
* G-weak, a lasting call at Moderate -16 dB to a three-dial gateway: today 7 and 9 of 10 connect,
  T4 2 and 2. At this SNR the C tries are never read and only the H tries count: T4 sends 3 H
  tries in the call's 54 s where today sends 7.
* Hidden callers: radiated overlaps 64 today, 31 with T4 (one call of each pair is lost on both
  builds, as the scenarios are built to show).

## Cause of the L2 and G-weak losses

A C try is the OFDM robust frame alone (1.05 s); an H try is that frame followed by tone-24
(6.41 s). Below about -12 dB on a fading path only the tone part is read. T4 spends its time on
C tries that such a path never reads, so it sends fewer tone parts than today's all-H call. The
screen (01-screen.md) predicted the loss on its weak path; the harness confirms it.
