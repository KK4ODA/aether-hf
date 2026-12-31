# The 500 Hz air's speed: brief

| | |
|---|---|
| Status | Pass lines agreed 2026-12-31 (P1 to P6); model screen next |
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
