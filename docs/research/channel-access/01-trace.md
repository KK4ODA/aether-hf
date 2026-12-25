# Channel access review: why the steady signal became the floor

Status: Gate 0 finding, 2026-12-25. Build: master (`3460116d`, 0.3.0-beta.29).

The busy detector takes another station's signal for the noise floor about ten seconds after
the signal starts, whatever its length. The 60 s hold never comes into it. Two rules combine:

1. A block of the signal that has faded to within 6 dB of the floor is *steady and not over
   the threshold*, so it counts as evidence of the noise. ITU Good fading swings the other
   station's level by 5 to 10 dB within a few seconds, so such blocks come every few seconds.
2. The floor is the median of the evidence blocks in the last 10 s. Once the signal has run
   for most of the window, the faded blocks of the signal outnumber the noise blocks left in
   it, and the median jumps from the noise to the signal.

## The trace

Runs `g1s` and `g1b` (`bench/arsfi/gateway/`, seed 101) with a `record a` step, then
`aetherd --busy-trace <listen.wav> --expect <listen.json>` on the caller's recording. The
other station starts at 30.0 s.

| Run | Signal over floor | Faded blocks taken as noise since 30 s | Noise blocks left in the window | Floor before | Floor after | Busy off |
|-----|-------------------|--------------------------------------------|-------------------------------|-------------|-------------|----------|
| g1s | +5 to +14 dB | 18 | 11 | -22.6 dBFS (39.5 s) | -17.4 dBFS (39.75 s) | 40.7 s |
| g1b | +5 to +14 dB, gaps of 0.2 to 0.6 s | 15 (and 8 noise blocks from the gaps) | 1 | -22.1 dBFS (39.6 s) | -17.6 dBFS (40.0 s) | 40.8 s |

In g1s the blocks at 33.0 to 33.5 s read -17.3 to -16.4 dBFS against a floor of -22.4 dBFS
and a threshold of -16.4 dBFS: 5 to 6 dB over the noise, so not busy, and counted as noise.
At 39.75 s the window [29.75, 39.75] held 18 such blocks and 11 of the true noise, and the
median moved 4.3 dB up in one block. After that the threshold sat at -11.1 dBFS, inside the
signal's fading range, so busy flickered and dropped at 40.7 s; the caller keyed at 40.8 s,
over the signal, for 6.8 s.

g1b adds the gaps between the other station's transmissions. A gap of noise (-22.7 dBFS at
40.4 to 40.6 s) under the raised floor ends busy once the 0.75 s hang runs out.

## What it means for the design

The floor has no memory of what it was before a signal started: anything quiet for a moment
and within 6 dB is evidence, and ten seconds of evidence outvote everything older. The brief's
two faults are one fault seen twice: the detector cannot tell "the channel's noise" from "a
station whose level dips". Any candidate in Gate 1 has to keep the floor from rising inside an
activity; a lower threshold or a longer hang alone would not.

Not checked yet: the FM squelch (`air/fm.rs`), which follows its own rules (the floor falls at
once and rises slowly), and the gain normalisation's part at 2300 Hz, which read 0 dB through
both runs.
