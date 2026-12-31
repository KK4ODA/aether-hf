# The 500 Hz air's speed: brief

| | |
|---|---|
| Status | Model screen done 2026-12-31; a design is recommended (section 8) |
| Started | 2026-12-31 |
| Asked by | KK4ODA ("What explains the lead of VARA vs Aether at 500 Hz"; "Yes, start") |

This study ends in a recommended design for the 500 Hz air. It changes no waveform, protocol or
release by itself. Every goal, metric and pass line below is written before any run, as the
project's rule asks, and a line changes only by the author's decision.

## 1. The question

On the open benchmark's pilot (2026-12-30, `docs/spec/modem-benchmark.md`), VARA HF 4.9.0 at
500 Hz delivered more than Aether beta.26 at 500 Hz at three of four points, measured as bytes
delivered in a 10-minute window:

| Path, point | Aether B/min | S:N measured | VARA B/min | S:N measured | Aether / VARA |
|---|---|---|---|---|---|
| WGN +30 | 5,293 | 29.94 | 9,158 | 29.73 | 0.58 |
| MPG +10 | 2,604 | 10.73 | 3,489 | 10.51 | 0.75 |
| MPP 0 | 811 | 5.26 | 1,250 | 1.82 | 0.65 |
| MPP −10 | 394 | −4.71 | 216 | −6.83 | 1.82 |

The question is what Aether's 500 Hz air would need to carry at least as much, without losing
the weak end, without breaking 500 Hz stations already on the air, and within the same
occupied bandwidth.

Between beta.26 and master `2a91660`, `aether-phy` changed only by lint fixes and a blanker
refactor, and the link only in calls and closing identifiers. The pilot's rows therefore stand
for today's build.

## 2. Gate 0: what the pilot's recordings show

Each finding is read from the two stations' session sidecars (the sender's `sent` data frames,
the receiver's `frames`, the master's `rate` events).

**WGN +30: the ceiling.** All 402 data frames went at rung 14 (64-QAM 5/6, 137 bytes a frame,
1,040 bit/s while it is on the air). 401 of them decoded. Every transmission held 6 data frames,
and an exchange took 8.9 s, so data occupied about 70 % of the air. The product, about 706 bit/s,
matches the 52.9 kB delivered. VARA's row is 1,221 bit/s. Aether would fall short at this point
even with no turnarounds at all.

**MPG +10: rooms and fades.** The sender used rungs 10 to 13, again 6 frames a transmission and
an 8.9 s exchange. First copies decoded: rung 10 93 of 106, rung 11 63 of 81, rung 12 109 of 163,
rung 13 4 of 26. Over the data air that is about 513 bit/s; VARA's whole-session figure is
465 bit/s, so here the loss is in the share of air that carries data, and in the frames that
fades take from rungs 12 and 13.

**MPP 0: stuck on the tone rungs.** The sender opened on OFDM: rung 7 decoded 6 of 7 frames,
rung 6 5 of 6. At 42.9 s it moved to rung 4 (four-tone, 139 bit/s), which then decoded 89 of 89,
and it did not try OFDM again in the remaining 9.5 minutes. Tone frames go out at equal peak,
which puts their mean about 5.2 dB above the OFDM mean, and the tone floor's SNR reading is a
lower bound (ADR-0016). The receiver's reports in the master's `rate` events read −0.8 to
−1.65 dB once on tones, against the session's 5.26 dB measured mean S:N. The rate controller
(ADR-0099) saw no room to climb back across the family edge. Rungs 6 and 7 (258 and 296 bit/s)
had decoded 11 of 13 frames. VARA's row is 167 bit/s.

**MPP −10.** Rungs 1 to 4, mostly 2 and 3. Aether leads here, and a change must keep it.

## 3. Where the 500 Hz air spends its capacity

A LONG frame at 500 Hz is 2 preamble and 32 data symbols on 12 carriers 40 Hz apart: 1,054 ms
and 408 cells. Comb pilots take 4 carriers of every symbol and a full pilot symbol every 8th
data symbol, leaving 224 cells for data (55 %). Each symbol is 25 ms of signal and 6 ms of
prefix (81 %). About 44 % of the frame's time and bandwidth therefore carries coded data.

The 2 300 Hz air's speed work (ADR-0164: DENSE layout, 256-QAM, two LDPC blocks a frame;
ADR-0165: 12 data frames a transmission) was built for that air only. The station sets the
capability bit for it only when its bandwidth is 2 300 Hz (`aetherd/src/air/mod.rs`,
`capabilities`).

At 500 Hz the LDPC blocks are short (K' 224 to 1,120 bits against 1,176 to 5,880 on the wide
air), which costs coding gain on fading paths.

## 4. Candidate changes

Each is sized in the model first. The products below are upper bounds on a strong, steady path
(cells and air share alone), not predictions.

| Lever | What changes | Bound on WGN +30 | Risk to check |
|---|---|---|---|
| L1 Longer transmissions | 12 data frames a transmission at 500 Hz (ADR-0165's rooms) | ×1.17 (data share 0.71 to about 0.83) | Key time, fades over a longer burst, chat latency |
| L2 Denser constellations | 256-QAM rungs above rung 14 | ×1.4 at 7/8 against 5/6 | The 26 dB bandwidth and PAPR after clipping; transmitter linearity |
| L3 Fewer pilots | A staggered comb on 12 carriers, e.g. 2 a symbol | about ×1.25 cells | Flutter (10 Hz) and MPP's 2 ms delay; study 2 failed on flutter |
| L4 Longer codes | One codeword over two frames, or longer K' | coding gain, not cells | Latency; a lost frame costs two |
| L5 Back to OFDM from tones | The tone reading put on the OFDM scale, or a try across the edge | MPP 0: up to about ×2 (rungs 6 to 7 against rung 4) | The rate controller rule; weak paths |

L1 to L3 together bound WGN +30 at about 706 × 1.17 × 1.4 × 1.25 ≈ 1,450 bit/s, against VARA's
1,221. L5 is in scope by the author's decision of 2026-12-31: the study may size and propose it, and brings it to him before any build.

## 5. Constraints

- **Compatibility.** A station with the change and a station on today's beta connect both ways,
  in both roles, at 500 Hz, and fall back to today's ladder and rooms. As in ADR-0164 and
  ADR-0165, a capability bit says it; no link protocol bump unless the author agrees.
- **Occupied bandwidth.** The 26 dB bandwidth of every 500 Hz rung stays at or under today's
  709 Hz, and the 99 % bandwidth under today's, measured as `tools/make_occupancy.py` does.
- **The weak end.** No 500 Hz point at or below 0 dB delivers less.
- **VARA is a black box.** Only VARA's published documents and our own measured rows are used.
- **The rate controller rule.** A change to how the controller judges a path needs the author's
  decision. He allowed this study to size and propose the step from tones back to OFDM (L5,
  2026-12-31); nothing is built without his yes.

## 6. Instruments and gates

1. **Model screen.** Frame-level decodes through the IONOS channel
   (`docs/research/weak-overhead/scratch/ionos_frames.py`) on WGN, MPG and MPP, and on ITU
   flutter and Poor, at each lever's points. Measure: data bytes delivered per second of air,
   first copies and with combining.
2. **Harness A/B.** Build against build, paired draws, the 500 Hz scenarios and mixed pairs with
   today's beta (lockstep, D15: never a cross-modem figure).
3. **Open bench.** The four pilot points and the counted grid on AriFacuPC, real time, against
   VARA's rows. Only with the author's yes for the machine and the run.

## 7. Pass lines (agreed 2026-12-31)

Written before any run. The author accepted P2 to P6 as written "with some flexibility": a narrow miss is put to him with its trace and decided case by case.

- **P1 Goal (decided 2026-12-31).** On the open bench, Aether's 500 Hz median B/min at WGN +30,
  MPG +10 and MPP 0 is at least ×1.10 of VARA 500's row at the same point, measured S:N reported
  beside it: 10,074, 3,838 and 1,375 B/min against the pilot's VARA rows. More is welcome; 10 % is
  the line.
- **P2 Weak end.** MPP −10 and every 500 Hz harness scenario at or below 0 dB: no median under
  ×0.97 of today's build.
- **P3 Survival.** Flutter, NVIS and the 500 Hz edge-of-budget scenarios: completes, no radiated
  overlap, air time at most ×1.25 of today's.
- **P4 Compatibility.** Mixed pairs with today's beta: every scenario passes both ways round.
- **P5 Bandwidth.** As in section 5.
- **P6 Model gate.** A lever goes to the harness only if the model gives it at least ×1.10 at the
  points it targets and no point under ×0.97.

A narrow miss goes to the author with its trace; it does not pass by rule.

## 8. Gate 1: the model screen (2026-12-31)

Each rung's frames went through the IONOS firmware stream (`scratch/ionos_frames.py --bw 500`),
60 payloads a point in three seeds, 6 frames a transmission, 2.6 s between transmissions, up to
three copies combined at the link's RV sequence. The figure is the bytes delivered per second of
frame air, counting every copy sent. B/min converts it with the pilot's duty: 6 frames of 1.054 s
in an 8.9 s cycle (0.71), or 12 frames in a 15.2 s cycle (0.83) for lever L1. The dense layout on
the 500 Hz air is the bench-only `scratch/narrow_dense.py`: ADR-0164's layout on the 12 carriers
(3 pilots a symbol where LONG has 4, one full pilot symbol where LONG has four), 279 data cells
against LONG's 224 (×1.245), with ADR-0164's six modes and five slower ones. Dense frames were
named by `--genie`: 500 Hz has 12 chips a pilot symbol, too few for ADR-0164's 24 sequences at
|ρ| ≤ 0.45 (section 8.4). Data in `/mnt/project-files/narrow-speed/screen0..3.jsonl`.

### 8.1 The three points

| Point | Target (P1) | Best today, 6 frames | Rung | Best dense, 12 frames | Rung | Against target |
|---|---|---|---|---|---|---|
| WGN +30 | 10,074 | 5,537 | 14 (64-QAM 5/6) | 11,387 | 256-QAM 7/8 dense | ×1.13 |
| MPG +10 | 3,838 | 2,792 | 12 (64-QAM 2/3) | 4,237 | 64-QAM 2/3 dense | ×1.10 |
| MPP 0 | 1,375 | 1,115 | 9 (16-QAM 1/2) | 1,713 | 16-QAM 1/2 dense | ×1.25 |

Today's best rung at WGN +30 gives 5,537 B/min in the model, and the pilot measured 5,293: the
model's duty and the bench agree within 5 %. At MPP 0 the pilot ran tone rung 4 (811 B/min); the
best LONG rung in the model gives 1,115, ×1.37 more, which is what the rate controller left (8.3).

Each lever alone falls short at every point. Twelve-frame transmissions (L1) give ×1.17 everywhere.
The dense layout (L3) gives ×1.245 more cells, and on MPG and MPP it lets a lower code rate carry
the bytes a LONG frame carried at a higher one: 64-QAM 2/3 dense carries 136 bytes and decodes 104
of 180 first copies on MPG +10, where 64-QAM 5/6 on LONG carries 137 and decodes 53. 256-QAM (L2)
is needed only at WGN +30, where 7/8 decodes every frame. L4 (longer codes) was not screened: no
point needs it.

### 8.2 Survival

| Path | Best LONG, B/s of air | Best dense | Verdict |
|---|---|---|---|
| flutter +10 dB | 44.2 (16-QAM 1/2) | 0.3 | dense fails |
| flutter +15 dB | 41.5 (16-QAM 2/3) | 0 | dense fails |
| ITU Poor +5 dB | 46.4 (16-QAM 1/2) | 62.7 (16-QAM 2/3 dense) | dense ×1.35 |
| NVIS +10 dB | 0.9 | 0 | both fail; the tone floor's path |

The dense layout loses ITU flutter (10 Hz) at 500 Hz as weak-overhead study 2 found at 2300 Hz
(`docs/research/weak-signal/02-overhead.md` §11): a carrier is a pilot every second symbol, 62 ms,
which follows about 8 Hz. So the dense layout can only go where the path is slow, which is what
study 2c's layout switch does (a session reads its Doppler and keeps LONG above 3 Hz; §13 there,
flutter ×1.000 on the harness).

### 8.3 The tone-to-OFDM step (L5)

`scratch/c1_values.py` replays C1 on the MPP 0 pilot (both sidecars, beta.26) and prints its value
for each rung at each transmission. The replay agrees with the session in 23 of 23 data
transmissions. At 27.6 s C1 valued rung 6 at 22.4 and rung 4 (tone) at 15.8, but it only tries the
rung directly above, rung 5, valued 16.0. That try at 37 s failed, its wait doubled, and rung 5's
value fell to 11.4 to 11.9 for the rest of the session, under rung 4's 14.7. Meanwhile the reading,
taken from tone frames only, slid from +0.7 to −1.2 to −1.7 dB, and rung 6's prior success fell
from 0.99 to 0.4 to 0.7. The model screen says rung 6 delivers 23.8 B/s of air at this point and
rung 9 26.2, against rung 4's 17.4. Two causes, both in the rate controller: the climb tries only
the neighbour above, and rung 5 (25 bytes a frame) is a poor neighbour at 500 Hz; and a reading
from tone frames is a lower bound (ADR-0016) that C1 takes at face value.

### 8.4 What the screen did not settle

- Naming: 500 Hz has 12 chips a pilot symbol. A dense frame cannot be named by its own chips as at
  2300 Hz; study 2c's route (the session agrees the layout, and the receiver searches the dense
  hypotheses only after its station asked for them) is the candidate.
- Duty: 12-frame transmissions at 500 Hz assume the 2.6 s between transmissions holds. It did at
  2300 Hz (ADR-0165).
- The controller's choice on the new rungs, and the weak end (P2): only the harness answers these.

### 8.5 Recommended design

One 500 Hz change, offered by a capability bit so a station without it runs as today (P4):

1. **Twelve-frame transmissions at 500 Hz** (ADR-0165's `FAST_ROOMS`), when both stations say so.
2. **A 500 Hz dense layout**, with eleven modes from QPSK 1/2 to 256-QAM 7/8, used in a session only
   while the receiver's Doppler reading is 3 Hz or less (study 2c's switch), named as study 2c
   names its layout. LONG and the tone floor stay as they are.
3. **The tone-to-OFDM step**: C1 may try the best-valued OFDM rung above the floor, not only the
   neighbour, and treats a tone frame's reading as the lower bound it is.

Model estimate against P1: ×1.13, ×1.10 and ×1.25 of the target at WGN +30, MPG +10 and MPP 0.
MPG +10 sits on the line. The occupied bandwidth is unchanged: the dense layout uses the same 12
carriers, and its 26 dB width is measured again before any release (P5). The next step is a
bench-only build and the harness A/B under P2 to P4, then the open bench for P1.

### 8.6 Decision (2026-12-31 14:03Z)

Facundo chose to fold this design into the combined protocol change that waits in the weak-signal
studies (study 2c's layout switch, study 3's reply and 15-frame rooms; `docs/research/weak-signal/02-overhead.md`
§15). The 500 Hz part is built and judged with that change, under P1 to P6 here, when he restarts it.
Nothing is built before then.
