# A detector by level alone cannot pass F4 and I3 together

Status: finding, 2026-12-26. The candidate of ADR-0168 §4 (commit 27f797c5) stops here. It
is not tuned further.

## The fresh-draw count

Counted on draws the candidate had never run, by the agreed rules (00-brief.md):

| Line | Candidate | beta.26 |
|---|---|---|
| I1 (VARA 2300, VARA 500, PACTOR), I4, I5 (2300, 500), I6 FM Aether | 0 intrusions in 20 each | |
| F1 (five paths), F2, FT8 beside the channel | pass | |
| I2 near end only | 29 of 30 clean | |
| I3 weak exchange, both ends at −3 dB | 23 of 30 clean | 6 of 30 |
| F4 noise clips, seed 2 / seed 3, time held beyond the signal's end + 8 s | 344 s / 388 s | 186 s / 183 s |

Seed 1 of the noise clips had passed (169 s against beta.26's 177 s). It was the seed the
candidate was tuned on, so the pass did not carry over.

## What the detector reads in each case

The figures below are the short reading's margin over the floor, *r − f*, in dB.

**On noise held wrongly (F4).** These are the 25 ms blocks held busy in quiet-labelled time,
more than 8 s after any labelled signal, by `scratch/f4margins.py` over the corpus:

| Seed | Time held | 10 % | median | 90 % | Under +1 dB | Clips that cost most |
|---|---|---|---|---|---|---|
| 2 | 256 s | +0.02 | +1.05 | +3.46 | about half | D-crashes-mid 119 s, F-narrow-rtty-30-ssb-slow 80 s |
| 3 | 254 s | −0.10 | +3.48 | +6.90 | 29 % | D-crashes-fast 139 s, A-carrier2400-40-mid 38 s |

**On the weak station (I3).** These are the caller's own receive audio in three I3 draws the
candidate failed (variants 6, 11 and 18 of the fresh set, rerun with a recording). The table
covers the time from the exchange's start to the caller's try:

| Draw | Noise before the exchange: 10 / 50 / 90 % | Weak exchange on air: 10 / 50 / 90 % | Under +1 dB |
|---|---|---|---|
| s62505 | −0.14 / +0.03 / +0.20 | +0.40 / +1.65 / +3.89 | 34 % |
| s69505 | −0.21 / +0.03 / +0.24 | +0.31 / +1.41 / +2.95 | 36 % |

In s57505 the exchange had not yet reached the caller's reading when it was asked: it read
+0.02, the same as noise.

## Why no threshold works

A floor learned on quiet noise is exact to ±0.2 dB, so the reading's own scatter is no
obstacle. The obstacle is the floor's error once the radio's AGC moves:

- AGC that follows crashes;
- slow AGC under a narrow signal outside the channel;
- a carrier at the channel's edge.

That error puts wrongly held noise at +1 to +3.5 dB. A station 3 dB under the noise in 3 kHz
reads at +0.3 to +3.9 dB, and a third of its time it reads under +1 dB. The two ranges
overlap. Any margin that still hears the weak station holds the noise, and any margin that
lets the noise go misses the station.

The candidate already reads the radio's gain from noise outside the channel. It still leaves
these errors, because crashes and AGC moves change the in-channel noise differently from the
out-of-channel bins it reads the gain from.

## Ways forward

These are not built.

1. **Shape, not level.** Compare the spectrum inside the radio's passband with the noise's
   own learned shape, bin by bin. An AGC scales every bin alike, and a crash is broadband, so
   both cancel in a ratio. A signal adds energy only in its own band, with edges. The old busy
   detector had a shape path for narrow signals only. This would extend it to wide ones.
2. **Steps, not level.** An ARQ exchange keys on and off every 0.5 to 10 s, and each keying
   is a step in level of a known size. A floor error is a slow offset, and a crash is a spike
   shorter than a frame. A step detector is immune to the first and can reject the second by
   its length.
3. **Generic modulation features.** Cyclic-prefix correlation found by scanning lags, or the
   tone lines of FSK. These work well below the noise and ignore AGC. Only features common to
   a class of signals may be used, never one modem's (VARA is a black box).
4. **Accept a limit.** Keep beta.26's floor behaviour for noise (F4), add only what does not
   raise F4, and report weak stations as a limit (the I3 question to the author).

Each of the first three needs its own pass lines, set before it is run. It is judged on noise
seeds and harness draws it has never seen. Seeds 1 to 3 and the fresh harness set +51300 are
now seen.
