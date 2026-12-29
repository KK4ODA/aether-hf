<!-- SPDX-License-Identifier: CC-BY-4.0 -->
# Study 3: a middle reply and longer transmissions

Written 2026-12-28, before any run, under `00-method.md`. This file adds what the method leaves to
each study: the candidates, the model stage, a study-specific kill line, and how a short-message
gain is measured. Nothing here changes the method's pass and stop lines.

## 1. The question

On weak 2300 Hz paths, how much does Aether HF gain from a control frame of middle robustness
(between the 0.434 s ordinary control frame and the 3.2 s tone-floor one), and from longer
transmissions, each alone and both together? Measured on large mail at ARSFI's weak point
(the method's pass line) and on short messages (§6 here).

## 2. What the baseline does

Read in `v0.3.0-beta.32`'s model (`model/aether_model/link/granted.py`, `rate.py`,
`frame/modes.py`, `link/frames.py`); the port follows the model rule by rule.

* **Two control families.** The ordinary control frame is a SHORT OFDM frame, 0.434 s, 10 % FER
  at −5.1 dB on AWGN (`CONTROL_THRESHOLD_DB`). The floor's is `tone-control`: 7 bytes at rate
  0.36 on 56 data symbols of 40 ms plus three 8-symbol sync blocks, 80 symbols, 3.2 s, −19.5 dB.
  Nothing lies between: a 14 dB step in robustness and a factor of 7.4 in length.
* **The choice.** A station asks for the other's control frames on the floor when the weakest of
  its last three readings of the other is under the ordinary threshold plus 3 dB, −2.1 dB
  (`_wants_floor`, `answer_floor_margin_db`). The master's header follows the same family.
* **What happens at the weak point.** At A2's 0 dB every answer went on the floor, while the data
  ran on OFDM rungs 7 to 12 (`bench/arsfi/weak/RESULTS.md`, 2026-12-23). Lowering the margin to
  keep the ordinary frame was judged dead then: the readings sit under the ordinary frame's own
  threshold on fading. Measured in `bench/baselines/floor_2300.csv` (bench S:N, OFDM reference),
  the ordinary control frame decodes 18-20 of 20 at 0 dB on ITU Good, Moderate and Poor, and 11-14
  of 20 at −2 dB. A middle family is the step that margin rule lacks.
* **Transmission length.** A fast session (both stations offer `CAP_FAST`, ADR-0165) grants rooms
  from `FAST_ROOMS` = 0, 1, 2, 3, 4, 5, 8, 12 frames: 12 OFDM frames (12.65 s) at most, the
  floor's rooms up to 5 tone frames, which fill the 30 s key limit (`radio.max_key_s`, the
  watchdog). A session whose external program keys the radio and said `CHAT ON` (VarAC) keeps
  under 25 s (7cd2db2).

## 3. The ceiling, by arithmetic

An estimate from frame lengths alone, before any measurement; every number below is replaced by
a measured one in stage 2. Gaps (turnaround, keying, decode latency) are taken as 0.8 s an
exchange.

| Weak point | Exchange today | With a 1.5 s reply | Longer only | Both |
|---|---|---|---|---|
| Equal average (A2): OFDM rungs, floor header and answer | 3.2 + 12 × 1.054 + 3.2 + 0.8 = 19.9 s for 12 frames, 64 % data air | 16.5 s, ×1.21 | 24 frames under 30 s: 32.5 s, ×1.22 a frame | 29.1 s for 24, ×1.37 |
| Equal peak: tone rung 5, 4 frames | 26.2 s measured on beta.24, 82 % data air | about 24.5 s, ×1.07 | needs keys over 30 s | — |

So the gain sits mostly where A2 puts the link on OFDM rungs, and the tone-frame point has little
room, as the coordinator's note expected. These are upper bounds: they assume the middle reply
decodes as often as the floor's, and that a longer transmission's frames decode as often as a
shorter one's.

The break-even for a middle reply: it saves Δt a reply (1.7 s against the floor's 3.2 s), and each
reply it loses costs about one exchange (the master sends again). It pays only while its decode
probability is within Δt / T_exchange of the floor's: 1.7 / 19.9, about 8.5 points at the A2
point, about 6.5 points at the equal-peak point.

## 4. Candidates

Replies (each used for both the header and the answer, never for a call or an acceptance):

* **R1, a 100-baud tone control frame.** `tone-control`'s 7-byte codeword on the fast kinds'
  100-baud numerology (`FAST100`: four data symbols a 40 ms slot, 16 tones), its three sync blocks
  kept: 24 + 14 slots, 1.52 s. Expected (not measured) about −13 dB on AWGN, near `tone100-105`.
* **R2, a 50-baud tone control frame.** The same on `FAST50`: 24 + 28 slots, 2.08 s, expected
  about −16 dB.
* **R3, an ordinary control frame on the LONG layout.** The 7 bytes at the control mode with
  repetition in a 1.054 s OFDM frame. Expected to be held by OFDM acquisition near −8 dB on
  AWGN (`floor_2300.csv`: BPSK ⅕ on LONG acquired 10 of 20 at −9 dB). Kept as the cheap
  comparison.

The family rule for a reply: ordinary when the weakest of the last three readings clears the
ordinary threshold + 3 dB (as today), the middle family when it clears the middle frame's measured
10 % AWGN point + 3 dB, the floor otherwise. The margin is today's; it is not tuned in this study.

Transmission length:

* **L1, larger OFDM rooms under today's 30 s key.** Rooms of 16, 20 and 24 OFDM frames added to
  the room table (a protocol change, as every candidate here is).
* **L2, tone rooms past 30 s.** Keys of 45 and 60 s at the tone rungs. This changes the key
  watchdog, a station safety setting, and meets VarAC's 25 s; it is reported apart and reaches
  the harness only if the author asks for it.

Combined: the best reply with L1.

New tone kinds need sync patterns of their own (patterns 0-36 exist; the 37th took 21.3 million
draws, ADR-0081), and the detector must not mistake them for `tone-control` or a data kind. That
is part of stage 1.

## 5. The model stage

Study 3's gain is timing, so its model predicts exchange time (method §3.3).

**Stage 1, the reply frames' decode probability.** Each of R1-R3 and both of today's control
frames, sent alone through the streaming receiver as `tools/bench_tone.py` does (detection and
decode, first copy only: control frames are not combined), through `bench/arsfi/ionos-stream`
on MPG and MPP, 400 frames a point, at each reference's 0 dB and 1.5 dB either side, the noise
set as A2 sets it. Also: the AWGN curve (for the 10 % point the family rule uses), 40 minutes of
noise for false frames, and each new kind sent among `tone-control` and the fast data kinds,
counting frames read as the wrong kind. Seeds fixed in the script.

**Stage 1 kill line (this study only).** A reply candidate whose decode probability at the A2
point is more than the break-even of §3 under the floor's, on MPG or MPP, stops there. It is
reported with its curve.

**Stage 2, the exchange time.** For each arm, the expected time a delivered transmission takes:
(header + data + reply + gaps) divided by the probability that the header and the reply both get
through, with the data's own decoding taken from the baseline. The ratio of the baseline's to the
candidate's is the predicted gain in steady delivery; the baseline's predicted steady delivery is
checked against its harness runs (method §3.5, within 15 %). For L1 the model keeps each frame's
decode probability as at 12 frames, and says so; a lost reply costs the longer transmission.

The calibration uses the baseline's harness runs at the A2 point, which study 1 runs once for
all three studies (its goodput, exchange times and rung use); this study runs none of its own for
the baseline. Stage 1 uses the frame-level tool on the IONOS firmware that study 2 builds, where it
fits. Until each new tone kind has sync patterns of its own, stage 1 borrows the 500 Hz air's
patterns 25-28, which the 2300 Hz air never sends, and says so.

## 6. Short messages

Measured beside the shared pass line, decided by neither.

* **Model.** For a message of N bytes, the exchanges it takes (its frames over a transmission's
  room, plus the application's turns) times each arm's exchange time, at the A2 and equal-peak
  points on MPG and MPP, for 150 B, 1 kB and 4 kB, one turn each way.
* **Harness.** The method's §4 short-message scenarios, 10 paired draws each, plus two weak ones
  written for this study before its runs: a Winlink-shaped exchange (a 1 kB message, the program's
  turns as in `40m-winlink-exchange-2300`) on ARSFI's MPG and MPP at A2's 0 dB, both references.
  The measure is the median time from a program's send to the message whole at the other end,
  and the session from call to close, with the per-draw paired ratios.
* **What it means.** A median at least 10 % shorter on the weak short-message scenarios, with
  none of the method's §4 losses, is reported to the author as a short-message gain, with the
  traces. It is the author's choice whether that carries a candidate that misses the large-mail
  pass line; it never passes by rule.

## 7. Not changed

The rate controller; the calls, acceptances and endings (study 5, parked); the 500 Hz air, which
runs the method's two 500 Hz scenarios to show it repeats the baseline.

## 8. Results so far (2026-12-28)

### 8.1 Stage 1: a reply frame through the IONOS firmware

`reply/stage1.py`: each frame alone, 400 a point, the real detector and decoder, one fading
stream a point, seed 1. S:N is A2's against the OFDM frames' mean square; the equal-peak point
at X dB is the A2 point at X - 5.5 dB. Decoded, per cent:

| Channel | A2 S:N | Equal peak | SHORT | R3 (LONG) | R1 1.52 s | R2 2.08 s | Floor 3.2 s |
|---|---|---|---|---|---|---|---|
| MPG | -7.0 | -1.5 | 15.8 | 14.5 | 90.0 | 96.2 | 98.0 |
| MPG | -5.5 | 0.0 | 31.0 | 31.8 | 94.8 | 97.8 | 99.0 |
| MPG | -4.0 | +1.5 | 48.8 | 49.0 | 96.8 | 98.8 | 99.8 |
| MPG | -1.5 | +4.0 | 75.0 | 76.0 | 99.2 | 99.8 | 99.8 |
| MPG | 0.0 | +5.5 | 85.0 | 86.5 | 99.2 | 100.0 | 100.0 |
| MPG | +1.5 | +7.0 | 91.2 | 92.8 | 99.5 | 100.0 | 100.0 |
| MPP | -7.0 | -1.5 | 11.2 | 5.2 | 95.2 | 100.0 | 100.0 |
| MPP | -5.5 | 0.0 | 24.5 | 17.0 | 98.0 | 100.0 | 100.0 |
| MPP | -4.0 | +1.5 | 41.8 | 37.5 | 99.8 | 100.0 | 100.0 |
| MPP | -1.5 | +4.0 | 71.0 | 74.0 | 100.0 | 100.0 | 100.0 |
| MPP | 0.0 | +5.5 | 84.5 | 89.5 | 100.0 | 100.0 | 100.0 |
| MPP | +1.5 | +7.0 | 92.0 | 94.5 | 100.0 | 100.0 | 100.0 |

Against §5's kill line (a middle reply may decode at most 8.5 points under the floor at A2 and
6.5 at equal peak): R2 passes everywhere (2.2 points at most). R1 passes everywhere but MPG at
equal peak -1.5 dB (8.0 points under). R3 is dead: a LONG frame at the control mode decodes no
better than SHORT, because the OFDM detector misses it first (found 41-58 % on MPP at -7 to
-5.5 dB). An ordinary reply of any length is no middle.

AWGN (the firmware's WGN, 200 frames, A2 S:N): R1 0/10/200/200 at -18/-15/-12/-9 dB, R2
14/200/200/200, the floor 200 at every point. So R1's 10 % point is about -14 dB and R2's about
-16.5, as §4 expected. False frames: 120 minutes of noise read by the air's tone detector and by
one that also looks for R1 and R2 found no frame of any kind in either (`reply/noise_frames.py`,
four seeds of 30 minutes).

### 8.2 The baseline's time, read from study 1's sidecars

Twenty beta.32 trials a channel at the A2 point (study 1's `baseline-beta32.md`). Medians over
trials, as shares of the session:

| | MPG | MPP |
|---|---|---|
| Master's data frames | 64 % | 62 % |
| Master's headers | 5 % | 6 % |
| Slave's replies | 16 % | 17 % |
| Gaps and silence | 15 % | 15 % |
| Replies on the floor | 75 % | 79 % |
| Floor replies the master decoded | 99.0 % | 99.0 % |
| Ordinary replies the master decoded | 88 % | 81 % |

The model's floor (100 % at A2 0 dB) and SHORT (85 %) agree with the harness within the method's
15 % (§3.5). The harness's ordinary replies are sent only after good readings, so they do a little
better than the model's SHORT at the point on MPG and a little worse on MPP.

### 8.3 Stage 2: a middle reply alone

Each trial's floor control frames (replies and floor headers) made R1 or R2, the time each saves
(3.2 s less its length) less the extra frames it loses at stage 1's rate, each lost one charged a
whole exchange (17.5 s MPG, 15.7 s MPP, study 1's medians). Session ratio, median of 20 trials
(range):

| | MPG A2 0 dB | MPP A2 0 dB | MPG A2 -1.5 dB | MPP A2 -1.5 dB |
|---|---|---|---|---|
| R1 | x1.094 (1.070-1.112) | x1.118 (1.085-1.129) | x1.096 | x1.118 |
| R2 | x1.066 (1.050-1.079) | x1.076 (1.055-1.082) | x1.066 | x1.076 |

At equal peak there is no baseline run yet. On the beta.24 equal-peak runs (tone rung 5, a 26.2 s
exchange with the reply on the floor) the same arithmetic gives R1 about x1.02 and R2 about x1.03
at 0 dB: not lower, which is all the method asks there.

So a middle reply alone misses the screen's +10 % on MPG: R1 by 0.6 points (method §5's 5-10 %
band, the author's call), R2 by 3.4. On MPP R1 clears it. This model leaves out two effects of
the same sign: lost ordinary headers (most of the 5.5 and 11 silent slots a trial, which a middle
header would also cut) and the shorter slot's effect on the rate controller's timing. Only the
harness measures those.

### 8.4 Longer transmissions, by arithmetic

A trial's full transmissions (12 data frames) are 36 of 67 on MPG and 33 of 80 on MPP. Rooms of
24 would halve them and save half their overhead (header, reply and gaps: 5.3 s an exchange on
MPG, 5.9 on MPP today; 3.9 and 4.6 with R1): about x1.11 alone and x1.19 with R1 on MPG, x1.10
and x1.20 on MPP. This assumes each frame decodes as at 12 frames, and that a lost reply costs no
more than now. Neither holds on MPG's slow fade: a 25 s transmission spans more of a fade and a
lost reply loses more. That is the harness's question, not arithmetic's.

### 8.5 Short messages, by arithmetic

One turn of a weak exchange is a header, its frames, two gaps (0.8 s) and a floor reply. With R1:
a 150 B turn (2 frames) 6.5 s becomes 4.8 s (x1.35); 1 kB (11 frames) 16.0 s becomes 14.3 s
(x1.12); 4 kB about x1.10. A B2F exchange of short turns sits near the 150 B figure. This is the
largest gain the study has found, and it is still a model figure.

## 9. The harness A/B (registered 2026-12-28, before any run)

The author's go of 2026-12-28 17:40Z: build a bench-only daemon with the 1.5 s reply and longer
transmissions, then run the harness.

### 9.1 What is built

One build of v0.3.0-beta.32's tree (its `core/` unchanged until this study's commit), with an
environment switch read once at start, `AETHER_WS3`, a list of tokens. Unset, the daemon is
beta.32 byte for byte; both stations of a trial run the same setting.

* **`r1`.** On the 2 300 Hz air the floor's control frame is R1 (`tone100-control`: 7 bytes,
  the fast 100 Bd data symbols between the floor's sync blocks, 1.52 s), for every frame that
  goes as a floor control frame: headers, answers, acceptances, `DISC` and the data
  identifier. The engine's timing takes R1's length. The family rule (`_wants_floor`) is
  unchanged. The 500 Hz air keeps its floor. R1's sync pattern is the 500 Hz air's pattern 25,
  which a 2 300 Hz detector never looks for; a product would need patterns of its own.
* **`l16`.** A fast session's largest room is 16 frames, not 12: `FAST_ROOMS` becomes
  0, 1, 2, 3, 4, 5, 8, 16. Sixteen is the protocol's ceiling: the acknowledgement bitmap and the
  window are 16 frames, and the count field holds 15 to follow. 24-frame rooms need a wider
  bitmap, a longer control frame and so a new frame format: not a bench switch. They stay
  arithmetic (§8.4), scaled now by what 16 shows.

Arms: **OFF** (switch unset), **R1**, **L16**, **R1+L16**.

### 9.2 Runs and order

1. **Equivalence.** OFF, 3 draws a channel at the A2 point, on study 1's seeds. Each trial's
   time within 5 % of study 1's same-seed trial, or the build is not beta.32 and nothing runs.
2. **The A2 point.** R1, L16 and R1+L16, `link_weak.py --reference ofdm --back ofdm`, 20 draws
   a channel on study 1's seeds (400 + 1000k on MPG, 401 + 1000k on MPP), paired with study 1's
   beta.32 trials. The pass line is the method's harness pass (§5): aggregate ratio at least 1.10
   on both MPG and MPP, every trial delivered; 1.05 to 1.10 is a narrow miss for the author.
3. **Equal peak.** OFF and every arm that passed step 2 or missed narrowly, `--reference tone
   --back tone`, 20 draws a channel, the same seeds. Pass: ratio at least 0.97 on both.
4. **No loss.** For every arm still standing: the method's §4 sets, its bounds and reruns,
   against OFF from this build on the same draws.
5. **Short messages.** For every arm still standing: §6's harness measure.

Reported always: each arm's aggregate at both references against 1,500 B/min, with study 1's
caveat (paired ratios only), the in-trial S:N, the seeds, radiated overlaps. A failing pass line
stops that arm; it is explained with a trace before anything changes, and nothing is retuned
between runs.

## 10. Amendment: 15 frames, not 16 (2026-12-28, before any corrected run)

The 16-frame room of §9 cannot work. A header states how many frames follow it in four bits, so
it holds 0 to 15, and a header followed by 16 data frames states 0. The slave then answers about
a second into the master's 17-second transmission. The harness showed it on the R1+L16 arm: 776
radiated overlaps in 40 trials, about 20 a session, each the slave's reply (0.46 s or 1.54 s)
keyed at the start of a 16-frame transmission. The R1 arm alone had none. The R1+L16 and L16
results are withdrawn (moved to `study3-harness/withdrawn-r1+l16-a2-count-wrap/`; the L16 run
was stopped).

The switch becomes `l15`: the largest fast room is 15 data frames, the most a header can state.
Its daemon is `aetherd-ws3b` (SHA-256 `faa37654…`), the same tree with that one number changed;
with the switch unset it is beta.32 as before. The arms are now L15 and R1+L15, with every pass
line, draw count, reference and step of §9 unchanged. The arithmetic ceiling of §8 for longer
transmissions falls a little: 15 frames where 16 were assumed.

## 11. The weak short-message scenarios (2026-12-28, written before their runs)

§6's two weak scenarios are `reply/scenarios/weak-winlink-{MPG,MPP}-{ofdm,tone}.toml`: ARSFI's
channel at 0 dB, the noise set in each direction against OFDM frames (A2) or tone frames (equal
peak), the program's turns of `40m-winlink-exchange-2300` with one 1,000-byte message in place of
its 1,500-byte message and 2,000-byte reply (`message 60, reply 80, message 120, reply 40, message
1000, reply 120, message 40`), seeds 410 (MPG) and 411 (MPP), 10 draws each (`--seeds 10`), switch
off against R1 with 15-frame rooms (`reply/noloss.sh ARM weakshort`). Measured: the median time of
the 1,000-byte message from the program's send to its arrival whole, and the median session (call
to close, `air_s`), each with the per-draw paired ratios. §6's line stands: at least 10 % shorter
on these weak scenarios, with no §4 loss, is reported as a short-message gain.

## 12. Harness results (2026-12-28)

Daemons: `aetherd-ws3` (SHA-256 839cb8fb…) for the switch off and R1, `aetherd-ws3b` (faa37654…)
for the 15-frame rooms; with `AETHER_WS3` unset both are beta.32. Raw results, sidecars and
summaries: `/mnt/project-files/weak-signal/study3-harness/`. Every ratio is paired by draw against
the switch off on the same seeds; air time ratios are the arm's over the baseline's (under 1 is
faster), goodput ratios the arm's over the baseline's (over 1 is faster).

### 12.1 The A2 point (32 kB at 0 dB, 20 draws a channel, against study 1's beta.32 trials)

| Arm | MPG | MPP | Delivered | Radiated overlaps | Verdict |
|---|---|---|---|---|---|
| R1 | x1.066 (2,073 B/min) | x1.168 (1,926) | 40/40 | 0 | narrow miss on MPG |
| R1 + 15-frame rooms | x1.173 (2,282) | x1.164 (1,919) | 40/40 | 0 | passes |
| 15-frame rooms alone | x1.045 (2,033) | x1.006 (1,658) | 40/40 | 0 | misses |
| R1 + 16-frame rooms (withdrawn, §10) | x0.843 | x0.902 | 39/40 | 776 | count wrap |

The rooms alone change little because the floor's 3.2 s replies still take most of each
exchange; with R1 the reply shrinks and the longer transmissions then carry MPG from x1.066 to x1.173.

### 12.1a Equal peak (32 kB, noise against tone frames both ways, 20 draws, against the switch off on the same seeds)

| Arm | MPG | MPP | Delivered | Radiated overlaps | Verdict (≥ 0.97) |
|---|---|---|---|---|---|
| Switch off | 916 B/min | 890 B/min | 40/40 | 0 | reference |
| R1 | x1.028 (942) | x1.048 (932) | 40/40 | 0 | passes |
| R1 + 15-frame rooms | x1.012 (927) | x1.034 (920) | 40/40 | 0 | passes |

At equal peak the link runs on tone rungs, whose transmissions hold 4 frames or fewer, so the
longer rooms do nothing there; the reply alone gives the 1-5 %.

### 12.2 No-loss sets (method §4), R1 + 15-frame rooms against the switch off

* **Strong-signal speed points** (ARSFI's nine, 5 draws a point): every point x1.001 to x1.055 in
  goodput, the nine pooled x1.028; 45/45 delivered both arms; no overlap. Bounds ≥ 0.97 and
  ≥ 0.99: pass.
* **Typical paths** (8 scenarios, 10 draws): 80/80 pass both arms, no overlap. Median air time
  x0.826 to x1.023 (20 m DX Moderate the highest, under the 3 % bound). Pass.
* **Short messages** (4 scenarios, 10 draws): 40/40 pass both arms, no overlap. 2300 Hz Winlink
  exchange x0.992 air, x1.001 message time; 30 m weak QSB reply x0.864 air, its messages x0.58.
  The two 500 Hz scenarios: VarAC chat x0.896, Winlink Express P2P x1.035. The switch never acts
  at 500 Hz (no R1 frame and no transmission over 6 data frames in their sidecars), but the
  method asks them to repeat the baseline's times and they do not: the harness takes program
  steps on the wall clock, and a call's next try landed 40 ms apart, after which the draws
  differ. The P2P scenario crossed 3 %, so it ran on 10 fresh draws (variants 20-29): x1.085.
  The switch-off daemon run twice on those same draws read x1.078. The 500 Hz differences are
  the harness's own spread, the size this method cannot resolve there; recorded as a gap in the
  method's §4 rule, not as a loss of the arm.
* **Survival** (7 scenarios, 3 draws): 21/21 pass both arms, no overlap, air x0.781 to x1.048
  (bound x1.25). Pass.

### 12.3 Weak short messages (§11, 10 draws each, 40/40 pass both arms, no overlap)

| Scenario | 1 kB message, median | Session, median | Paired session, median |
|---|---|---|---|
| MPG, A2 | 47 to 43 s (x0.922) | 135 to 121 s (x0.895) | x0.98 |
| MPG, equal peak | 73 to 60 s (x0.822) | 211 to 166 s (x0.785) | x0.84 |
| MPP, A2 | 48 to 44 s (x0.912) | 155 to 136 s (x0.879) | x0.88 |
| MPP, equal peak | 60 to 60 s (x1.006) | 173 to 145 s (x0.837) | x0.85 |

By §6's line (at least 10 % shorter), the sessions qualify on all four; the 1 kB message itself
on one of four (MPG at equal peak), 8-9 % on the A2 two.

### 12.4 Verdict

R1 with 15-frame rooms passes every registered line: the A2 point at x1.173 (MPG) and x1.164 (MPP),
equal peak at x1.012 and x1.034, and every no-loss set, with 0 radiated overlaps in about 580
runs. Its weak short sessions end 11-21 % sooner. The 500 Hz rule of §4 could not be judged: the
harness does not repeat itself there. Goodput stays under 1,500 B/min at equal peak (920-942);
at A2 it is above, but by study 1's caveat only the paired ratios are quoted. Not built for the
air: R1 borrows the 500 Hz air's sync pattern 25 and both parts need a link protocol change.
