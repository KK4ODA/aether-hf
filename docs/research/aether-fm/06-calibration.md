# Aether FM: the level calibration on the model (Gate 3, ADR-0117)

| | |
|---|---|
| Status | C1 to C6 and C8 pass in every cell. C7 passes its time clause and the level's half of its oscillation clause; its rung half is the bench's rate stand-in, not the level loop (below). Judged 2026-12-12 |
| Date | 2026-12-12 |
| Model | `model/aether_model/fm/level.py`, on the FM channel model with Gate 2's fitted profiles (`scratch/gate2/fit-A7..D7.json`) |
| Bench | `tools/fm_level_bench.py` (`bank`, then `judge`) |
| Results | `bench/baselines/fm_level_judge.csv` (C1 to C7, 10 seeds), `fm_level_ablations.csv` (C8 on the design as built), `fm_level_ablations_before.csv` (C8 on the design as registered) |

## The verdict

The level calibration passes ADR-0117 §5 on the model. From any start error between −15 and
+15 dB at both ends, every call connected (C1 1.000 in all 56 cells). After the call and the
acceptance the level was within 2 dB in 96.1 % to 100 % of trials (C2), and within 1.5 dB after
ten exchanges in 100 %. A session started 10 dB off took 0.997 to 1.011 times as long as one
started right (C3). The level never went above its ceiling (C5). Faults were named in 90.9 % to
100 % of trials (C6).

The design that passes is smaller than the one registered. C8 took five parts out, each failing
no criterion when it went: the curve classes, the seek after a rising or falling ladder, the
resend of an irregular ladder, the freeze while the rate controller tries a rung, and the freeze
after a rung change. Two parts were added to pass C1 and C6. The ladder grew from six steps to
eleven.

## The bench

`bank` measures, through the FM channel model, what the far station hears at each drive from
−51 to 0 dBFS in 1.5 dB steps: each block's SNDR, the received level and peak, and the receive
card's clipping. It does so on the three profiles (wide, narrow, flat) and the four recorded
radio directions, at CNR 12, 18, 24 and 30 dB, static and Rician (K 6 dB, 13.5 Hz). It also
measures C6's scenarios: the receive card 12 dB too hot, an AGC at the receiver.

`judge` runs calls and sessions on that bank. A frame's SNDR is drawn from the bank's blocks at
its drive. Whether it decodes comes from each rung's block errors on the waveform bench, a
logistic per rung against the block's SNDR. Both directions calibrate at once, each from its own
start error. A cell (a link, a CNR, a fading) is 11 × 11 start errors × 10 seeds, 1 210 trials.
C4, C5 and C7 run 50 exchanges from each start error.

The level error is the distance to the plateau: the drives whose mean SNDR is within 0.5 dB of
the best. On a peaked curve that is the peak, on a flat one the whole flat top.

The rate controller is a stand-in: the fastest rung that decodes 90 % of its frames 1 dB under
the SNDR it reads at the level, less the rung's own offset, with a try of the rung above every
eight exchanges. HF's controller (ADR-0099) is not ported to FM before Phase D.

## The design as built

**Stage 1** is a ladder of 11 steps 3 dB apart, 250 ms each, in the call and in the acceptance.
The ladder is centred on the stored level and moved down whole until its top step is under the
ceiling. The far station takes the parabola through the best step and its two neighbours and
backs off 1 dB. A best step at the ladder's end is taken as it is, less the back-off.

Eleven steps cover ±15 dB, so a start error anywhere in C1's range lands on the ladder. With six
steps (±7.5 dB), C2 could not pass from starts beyond about ±9 dB without a search on the data,
and the search cost C2's misses at the ladder's ends. A step of 120 ms, §2.2's figure, left C2
at 0.75 to 0.94 in the Rician cells: one block's fade moves a short step's reading by several
decibels. At 250 ms the ladder takes 2.75 s of each call and acceptance.

**A call's second try goes 9 dB louder**, under the ceiling, and so does the acceptance answering
a try heard again (`RETRY_UP_DB`). On the flat profile at 12 dB, a station 12 to 15 dB under its
best is not heard at all, and a ladder nobody hears calibrates nothing. Without it, C1 fell to
0.785 static and 0.711 Rician there.

**Stage 2** is §2.3's two-level probe and control law, unchanged, with one difference: the far
station reads each frame's SNDR from its unique words once the frame is found, decoded or not.
Counting decoded frames only, a level too high left too few high frames to read a Δ, and the loop
stalled. The unique words are known symbols, so the reading needs no decoded content.

**One freeze rule stays:** the level holds when the answer reports interference (the two groups'
SNDR spread over 4 dB). Without it the level turned 3 to 6 times in 50 exchanges of a steady
channel with occasional bursts, against C7's 2.

**Each rung's frames go at the level less the rung's peak offset** against the ladder's
training (QPSK 0, 16-QAM +1.18, 64-QAM +1.43, 256-QAM +1.61, π/2-BPSK −2.12 dB, from
`rung_offsets()`). Without the offsets, the 256-QAM frames went above the ceiling on the flat
profile (C5 failed in 22 cells).

**The faults** are read from the received level beside the SNDR, on the steps of the ladder:
- *Receive clipping:* a step with 10⁻³ of its samples at 0.99 of full scale or more. A lone peak is
  no clipping: FM clicks in a fade reach full scale.
- *Compressed at the sender:* at least four steps within 2 dB of the second-best SNDR, and a
  received level rising under 0.2 dB a dB across them. The IC-9700's compressor lets 0.06 to 0.09
  through. A deviation limiter past the best (the TM-D710) leaves few steps near the best and lets
  0.33 to 0.5 through, so it is no fault.
- *An AGC at the receiver:* on the steps under the best that the far station can read, the
  received level rising under a quarter of what the signal over the noise predicts, with that
  prediction spanning 3 dB or more. On the recorded radios it follows 0.4 to 1.0 of it.

## The results

| Criterion | Asked | Worst cell | Where |
|---|---|---|---|
| C1 | ≥ 0.99 | 1.000 | every cell |
| C2 after the call | ≥ 0.95 | 0.961 | wide, 12 dB, Rician |
| C2 after ten exchanges | ≥ 0.95 within 1.5 dB | 1.000 | every cell |
| C3 | ≤ 1.15 | 1.011 | several |
| C4, steady channel | < 0.5 dB | median 0.301; 90th percentile 0.510 | ftm6000-d710 18 dB; ic9700-ftm6000 18 dB static |
| C5 | 0 | 0 | every cell |
| C6 | ≥ 0.90 | 0.909 | false alarms, flat 12 dB static |
| C7 time | within 5 % | 1.028 | ic9700-ftm6000 12 dB Rician |
| C7 level turns, steady | ≤ 2 in 50 | 2 | several |
| C7 rung turns, steady | ≤ 2 in 50 | 22 | d710-ftm6000 12 dB |

C6 per scenario, each at the four CNRs static and Rician: an AGC is named in 100 % of trials on
the wide profile and the FTM-6000-to-TM-D710 link, receive clipping in 100 % on the wide profile,
and the IC-9700's compressor in 100 %. On the seven links with neither fault, nothing is named
in 90.9 % (flat, 12 dB static) to 100 % of trials. The false alarms at 12 dB are the receive
card clipping for real: at that CNR the noise lifts the audio to −8 dBFS, and the bench counts a
clipping verdict as right where the top step truly clips.

C7's time is a session with both loops over the same session with the level held at its true
best. Under 1 the loops were faster: 0.811 on the flat profile at 18 dB static. Why was not
checked; it passes either way.

C4 is each trial's standard deviation of the level over exchanges 10 to 50. Its median is under
0.35 dB in every cell. In 10 % of trials on the IC-9700's link at 18 dB static it reaches
0.51 dB: the compressor's flat top gives the probe no slope, so the reported Δ scatters about
zero and the deadband lets some of it through.

C7's rung turns are the rate stand-in's, not the loops' together (risk R8). With Stage 2 taken
out, the level held at the calibration, the stand-in still turns 11 to 23 times in 50 exchanges
on the same cells. It has no hysteresis: at a rung boundary each reading of the SNDR, and each
try of the rung above, flips it. The level turns at most twice in every steady cell. The rung
clause can be judged only with FM's real rate controller, in Phase D.

## C8, the parts taken out one at a time

On the design as registered (`fm_level_ablations_before.csv`, 3 seeds, the wide, D710-to-FTM-6000,
FTM-6000-to-IC-9700 and flat links):

| Part taken out | Cells newly failing | What failed |
|---|---|---|
| Stage 1 | 32 of 32 | C2 0.07 to 0.30, C3 up to 1.64 |
| Stage 2 | 4 | C2 after ten exchanges 0.84 to 0.94, C7 time 1.06 |
| Per-rung offsets | 16 | C2 and C5 on the flat profile |
| Freeze on interference | 9 | C7 level turns 3 to 6 |
| The second try louder | 3 | C1 0.71 to 0.98 on the flat profile |
| Curve classes | 0 | |
| Seek after a rising or falling ladder | 0 | |
| Resend of an irregular ladder | 0 | |
| Freeze while a rung is tried | 0 | |
| Freeze after a rung change | 0 | |

The five parts that failed nothing went. Without the classes, the ladder's decision is the
parabola alone, so the seek and the resend, which answered classes, went with them. Taken out,
the classes fixed the two C2 misses the full judge had found: wide at 12 dB Rician 0.862 → 0.961,
narrow at 24 dB Rician 0.949 → 0.999. A flat or irregular class kept the old level, and in a
fade that was often the wrong one.

On the design as built (`fm_level_ablations.csv`), each of the five remaining parts still fails
a criterion when taken out: Stage 1 32 cells, Stage 2 4, the offsets 22, the freeze on
interference 10, the louder second try 3.

The resend answered spoiled ladders on the air (FM Bench 0.2.3, 2026-12-12): a dropout in the
radio's audio. The model has no dropouts (ADR-0115 §3's limits), so the model cannot test it. A
dropout makes a step low, and the parabola reads the best step whatever the low ones say, so the
model's design needs no resend for it. FM Bench keeps its classes and resend until Phase D builds
the FM modem's own level loop.

## Limits

- The rate controller is a stand-in. C7's rung clause waits for FM's real controller.
- The model has no audio dropouts, no OS audio processing and no operator turning a knob
  mid-session.
- The model's profiles are Gate 2's, with its five limits (ADR-0115 §3): the IC-9700's receive
  shelf among them.
- The bench decodes by a logistic per rung fitted on the waveform bench's blocks, not by running
  the receiver on every frame.

The level calibration passes ADR-0117's criteria on the model, as built and smaller than
registered, with C7's rung clause left to Phase D.
