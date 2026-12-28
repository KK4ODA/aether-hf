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
