# ADR-0117's C7 on the real link engine

| | |
|---|---|
| Status | Results; decided 2026-12-12 (ADR-0117 §9) |
| Phase | D, step 10.4 |
| Updated | 2026-12-12 |
| Tool | `tools/fm_c7_bench.py` |
| Results | `bench/baselines/fm_c7_*.tsv` (`engine` = 1 dB, `narrow` = 3 dB: the runs came before 631c7b2; the tool's `--prior wide` is now the 1 dB arm) |

FM should take the rate controller's own prior (3 dB margin, 0.5 dB family gain), not the
2300 Hz air's 1 dB. With it and Stage 2's ±1.5 dB probe on every transmission, the calibrated
session carries 30 kB in 1.011 times the time of a session held at the best level (pooled over
56 cells), and 4 cells of 56 miss C7's 5 % (worst 1.128). C7's rung clause as written cannot be
met by any level rule, because the rate controller turns round with the level held still. It
should be judged against the held arm.

## Method

Phase C judged C7 with a stand-in for the rate controller and left the rung clause to Phase D
(ADR-0117 §8). Here two `GrantedEngine` on FM's timing (`aether_model/fm/air.py`) carry a
session through `TwoStationSim`:

- the far station's SNDR at a frame's drive is drawn from the level bench's bank
  (`fm_level_bench.py bank`), the drive being the station's level, the probe and the rung's peak
  offset;
- whether a frame decodes, and the SNR the receiver reads off it, come from the FM receiver's
  runs on the ladder (`bench/baselines/fm_ladder.csv`);
- the probe goes by a data frame's place in its transmission, Δ goes back in the next control
  frame, and the sender's `LevelLoop` takes it when that frame decodes.

Each of the level bench's 56 plain cells (7 radio pairs and channels, 4 CNRs, fading or not) runs
two arms: calibrated (a start error, Stage 1, Stage 2) and held (the bank's best level, no probe).
`C7_time` is the calibrated arm's mean time for 30 kB over the held arm's. The turns are the 90th
percentile over 11 start errors in 50 exchanges.

## Results

Each row is one variant over the 56 cells. "Rung cells" counts cells whose calibrated rung turns
exceed the held arm's by more than 2.

| Prior | Probe | Cells over 1.05 | Worst | Pooled | Level cells over 2 | Rung cells |
|---|---|---|---|---|---|---|
| 1 dB (FM before 631c7b2) | ±1.5 dB, every transmission | 9 | 1.120 | 1.023 | 9 | 22 |
| 1 dB | ±1.5 dB, every 4th | 4 | 1.088 | 1.008 | 0 | 13 |
| 1 dB | ±0.75 dB, every transmission | 1 | 1.078 | 0.999 | 6 | 12 |
| 1 dB | ±0.75 dB, every 2nd | 4 | 1.070 | 0.997 | 3 | 10 |
| 3 dB | ±1.5 dB, every transmission | 4 | 1.128 | 1.011 | 9 | 9 |
| 3 dB | ±1.5 dB, every 2nd | 3 | 1.119 | 1.001 | 4 | 5 |
| 3 dB | ±1.0 dB, every transmission | 2 | 1.083 | 0.995 | 7 | 4 |
| 3 dB | ±0.75 dB, every transmission | 1 | 1.067 | 0.990 | 6 | 3 |

The 3 dB prior with ±1.5 dB every transmission misses on wide 18 dB Rician (1.128), IC-9700 to
FTM-6000 12 dB Rician (1.065), flat 12 dB (1.071) and narrow 24 dB (1.062).

### The prior

With the level held still and no probe, the 1 dB prior makes the rate controller swing between
rungs 3 and 5 on every exchange on flat 18 dB, where the SNDR sits at 11.5 to 12.9 dB: about 30
turns in 50. With the 3 dB prior the same cell turns 0 to 1 times and carries the 30 kB sooner
(147 s against 153 s; 130 s against 141 s with the level at −10 dBFS). FM reads as the 2300 Hz air today because the engine's `_air_guess` takes rate code 0
for it. The 1 dB came from HF's strong 2300 Hz paths (ADR-0111) and does not carry to FM.

### The rung clause

ADR-0117 §5 asks that the rung turn round at most twice in 50 exchanges. The held arm alone fails
that on many cells, since C1 tries the rung above by design. The proposed amendment: the
calibrated arm's rung turns at most the held arm's plus 2.

### The probe's size

The level bench judges Stage 2 with the probe's size patched (`fm_level_bench.py judge`, 10
seeds). At ±1.5 dB every criterion passes as in Phase C (C4's 90th percentile at most 0.510 dB,
C2 at least 0.965). At ±1.0 dB and ±0.75 dB, C4's 90th percentile is 0.67 dB against its bound
of 0.5 dB, and at ±0.75 dB C2 falls to 0.78 on wide 18 dB. Part of that is the reference: the
best level moves as the probe's margin shrinks. A smaller probe passes C7 and fails C4.

### Level turns in fading

On the recorded radios at 12 dB Rician the level turns 5 to 10 times in 50 exchanges in every
variant: the loop follows Δ's noise in the fading. Their time cost is at most about 7 %.

## Verdict

FM takes the 3 dB prior. The probe stays at ±1.5 dB on every transmission, so C4 holds. C7's
rung clause is judged against the held arm. Four cells over 5 % (worst 1.128) and the level turns
in 12 dB Rician fading are accepted or not by the author.
