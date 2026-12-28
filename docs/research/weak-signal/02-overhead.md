<!-- SPDX-License-Identifier: CC-BY-4.0 -->
# Study 2: fewer pilots and less guard time in the weak and middle OFDM rungs

Written 2026-12-28, before any run, under `00-method.md` (commit 44513724). This file adds what the
method leaves to each study: the candidates, the model stage and its rules, and one place where
the method's screen needs a reading. Nothing here changes the method's pass and stop lines. A model
study only: no change to the modem, the air protocol or the rate controller.

## 1. The question

Can the 2300 Hz air's OFDM rungs 7 to 16 (BPSK 1/3 to 16-QAM 3/4, all on the LONG layout) carry
more data per second of air with fewer pilots or a shorter guard, and does the gain survive
fading at ARSFI's weak point (0 dB, MPG and MPP)?

## 2. Where the air goes today

A LONG frame is 34 symbols of 31 ms (1.054 s): 2 preamble symbols and 32 data-bearing ones. Of its
air, by sample count:

| Part | Share |
|---|---|
| Cyclic prefix (48 of 248 samples a symbol) | 19.4 % |
| Preamble (2 symbols) | 4.7 % |
| Full pilot symbols (4: symbols 0, 8, 16, 24) | 9.5 % |
| Comb pilots (every 4th carrier, 15 of 57) | 17.5 % |
| Data | 48.9 % |

So 1,176 data cells a frame. The dense rungs' grid (ADR-0164) holds 1,503, ×1.278.

## 3. The candidates

| Arm | What changes | Data cells | ×LONG | Air change |
|---|---|---|---|---|
| W0 | Nothing: LONG, linear estimate (the control) | 1,176 | 1.000 | none |
| W1 | LONG with the Wiener estimate | 1,176 | 1.000 | none, receiver only |
| D8 | Dense grid (every 8th carrier, moved by 4; 1 full pilot symbol) with rungs 7-16's modulations | 1,503 | 1.278 | new rungs |
| D8x2 | D8 with a second full pilot symbol at 16 | 1,454 | 1.236 | new rungs |
| D12 | Every 12th carrier, moved by 4 each symbol; 1 full pilot symbol | 1,570 | 1.335 | new rungs |

The extra cells of D8, D8x2 and D12 are spent two ways, each reported: more bytes a frame at the
rung's code rate (frame air unchanged), or the same bytes at a lower code rate. A shorter cyclic
prefix (36 samples, ×1.051) and a longer symbol (50 ms, about ×1.5) are a second tier, modelled
only if a first-tier arm passes the screen: the 2 ms MPP path is inside either prefix, but an NVIS
path (7 ms) is not, and the survival set judges that.

W1 is a receiver change on today's air. It is judged by the same lines as the others; if it alone
passes, it needs no protocol change.

## 4. The model stage

The tool is `docs/research/weak-overhead/scratch/ionos_frames.py` (commit 96c13a5): a rung's frames
back to back through the IONOS firmware (`bench/arsfi/ionos-stream`), noise at A2 (`--ref ofdm`)
or equal peak (`--ref tone`), the model's own detector and receiver, copies combined over the RV
sequence 0, 0, 2, 3 as the engine does.

* **Rules for D arms.** Each D arm is built in the model's receivers (the dense receiver widened to
  the arm's grid and to BPSK, QPSK and 8PSK), with the payload scrambled as the dense rungs are.
  The mode is named as the receiver names it on the air (one full pilot symbol's chips). A
  "genie" receiver that is told the mode is run only to explain a loss, never to decide.
* **Coarse pass.** 100 frames per arm, rung, channel (MPG, MPP) and reference, at the point and
  1.5 dB either side, on fixed recorded seeds.
* **Deciding rungs, chosen by this rule before the fine pass.** For each arm, channel and
  reference: the rung with the highest coarse predicted delivery (§5 here), and the rungs either
  side of it; and, for W0, every rung that carried at least 10 % of the data frames in the
  baseline's harness runs at that point. At most five rungs an arm.
* **Fine pass.** 400 fresh frames (seeds not used in the coarse pass) on each deciding rung, at
  the three S:N values. Only the fine pass's numbers enter a prediction.

## 4a. Amendment before the coarse pass (2026-12-28)

Written after the arms were built and checked on 24 frames at 0 dB (debugging, not a result), and
before the coarse pass.

* **Mode naming.** ADR-0164's dense receiver names a frame from its first pilot symbol (42 chips)
  and calls it dense only above a share of 0.75 of the carriers' magnitude. At 0 dB on MPG it
  named none of rung 7's D8 twins, though the best sequence was the right one in 15 of 16. So the
  D arms name a frame by another rule: dense when the best dense sequence correlates more than the
  best ordinary one does on the same chip symbols, then the runner-up retry that `decode_sync`
  makes (all arms, W0 too). On one chip symbol that rule still misnamed 3 of 29 of today's LONG
  frames as dense, so two arms carry the chips on a second full pilot symbol, at data symbol 16:
  **D8x2c** (1,454 cells, ×1.236) and **D12x2c** (1,520, ×1.293). D8x2 with a plain second pilot
  symbol is dropped: the same cells as D8x2c and the weaker naming. D8 and D12 stay in the coarse
  pass, named from one symbol, as a record.
* **Today's frames through the arms' receivers.** A D arm's receiver also hears today's LONG
  frames. Each D grid's receiver gets today's rungs 7 to 12 at the A2 point on both channels,
  100 frames (`--long`); a rung that decodes fewer first copies than W0's beyond the binomial
  noise (two standard errors) is a loss.
* **The coarse grid.** Arms W0, W1, D8, D8x2c, D8x2c:rate, D12, D12x2c, D12x2c:rate. S:N in A2
  terms: −1.5, 0 and +1.5 dB (the A2 point) and −7, −5.5 and −4 dB (the equal-peak point, OFDM
  5.5 dB harder: `--ref tone` at 0 dB is `--ref ofdm` at −5.5). Rungs 7 to 12 at the A2 values, 7
  to 10 at the equal-peak values; rung 13 is left out (16-QAM 1/2 at rung 14 carries its bytes in
  the same air), and rungs 14 to 16 enter the fine pass only if the deciding-rung rule names them.
  100 payloads a point, up to 4 copies (a copy goes only for a payload not yet whole), 4 frames a
  transmission, 4 s between transmissions. Coarse seeds are 1 to 999, one a point, recorded with
  each row; fine-pass seeds start at 100001.

## 4b. The fine pass's arms and rungs (written 2026-12-28 18:00Z, before the fine pass)

Written while the coarse pass was finishing. Its 0 dB A2 rows were seen for about two thirds of
the points; the rule below is applied to all of them by `scratch/pick.py`, unchanged by what the
rest show.

* **Arms.** W0, and up to three D arms: those whose coarse mix-weighted prediction (§5a) at the
  A2 point is at least ×1.10 W0's on both MPG and MPP, the three best by the smaller of the two
  ratios. W1 is the receiver-only arm and is carried by the same rule.
* **Rungs.** Per arm and channel, the coarse best rung at the A2 point by bytes a frame sent and
  the rungs either side, joined with W0's baseline rungs 8 to 11 (each at least 10 % of the
  baseline's data frames), within 7 to 12, at most five, nearest the best rung first. For every
  arm this keeps the rungs that carry most of the baseline's frames, so the mix weighting of §5a
  covers about nine tenths of them; the cover is reported with each prediction.
* **S:N.** The three A2 values. At equal peak (−5.5 dB here), the rungs whose coarse first copy
  decoded at least 10 % of its frames, at most three; where none does, the coarse rows stand and
  the report says the controller would be on the tone floor there for every arm alike.
* Seeds from 100001, one a point. 400 payloads a point, the coarse pass's other settings.

## 5. The prediction

For a rung with payload B bytes a frame: p_k is the share of blocks whole after k copies (k = 1 to
4, from the fine pass). A block not whole after 4 copies counts as not delivered; the engine then
splits it, and that cost is the same for every arm, so leaving it out favours none. Expected
copies a delivered block: E = 1 + (1 − p_1) + (1 − p_2) + (1 − p_3), over p_4 delivered. With F
frames a transmission and an exchange time T (both from the baseline's harness runs at the point):

  delivered bytes a minute = 60 · F · B · p_4 / (E · T)

The D arms keep F and T: their frames are the same length. A prediction is called one only after
the 15 % calibration (`00-method.md` §3.5): W0's prediction at the A2 point against the steady
delivery of the beta.32 baseline's harness runs (from the spreading study, which runs them for all
three studies). Until then the numbers are reported as decode curves.

## 5a. The calibration's two quantities, fixed before any candidate is predicted (2026-12-28 16:13Z)

Written after the beta.32 baseline came in and W0's MPG A2 rows of the coarse pass were read, and
before any D arm's rows were read or any prediction was made for a candidate.

* **F/T** is the baseline's data frames sent a second, pooled: every trial's data frames (the
  sender's sidecar, measurement frames left out) over the time from its first to its last data
  frame, the median over the trials: **MPG 0.614, MPP 0.594 frames a second**. The medians of F
  and T taken apart (12/17.5 and 11/15.7) give 0.686 and 0.701, which overstate it: the trials
  with more frames a transmission are not the ones with the longer exchanges.
* **The steady delivery** is the rate between the moments 10 % and 90 % of a trial's bytes were
  delivered (the receiver's sidecar: data frames decoded alone or by combining), the median over
  the trials: **MPG 2,110 B/min, MPP 1,788 B/min** (19 trials each with both sidecars). It leaves
  out the call, the first rung choice and the last, part-full transmission.
* **W0's prediction** weights each rung's predicted bytes a frame sent (B·p_4/E) by the share of
  data frames the baseline sent at that rung (its table), over the rungs the coarse pass has (7 to
  12 on MPG: 96.6 % of the frames). At the fine pass the same weights apply to the fine-pass rows.
  A candidate's prediction uses the same F/T and, for a fair comparison at fixed rate control, the
  same weights over its twin rungs, and is also reported at its best single rung.
* For the record, the baseline's bytes delivered a data frame sent are 54.2 (MPG) and 50.5 (MPP);
  W0's coarse figure on MPG is 61.5. The model sees no rate-control tries, re-encodes or pieces.

## 6. Equal peak

The method asks that a candidate be "not lower than the baseline's at the equal-peak point". A
denser grid does not change the OFDM signal's crest factor, so the equal-peak point is the A2 point
5.5 dB harder for every OFDM arm alike. That is not taken as proof. At equal peak this study
reports, for each arm, every rung whose fine-pass first copy decodes at least 10 % (the rungs the
controller could choose there), with its predicted delivery, and judges the best of those against
W0's best.

## 7. Fit with the method

* The 500 Hz air is not judged (method §6).
* The D arms need a way for two stations to agree on them. Bit 7 of the call and the acceptance is
  the dense rungs'; a new bit or the one protocol change shared by the three studies would carry
  it. Older stations then connect as today, with today's rungs.
* ARDOP Burst's published design (about 1,870 data cells a second, pilots 1 in 12) is the reason
  D12 is in the list. Its bench numbers stay out of this repository.
