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

## 8. Results (2026-12-28, fine pass and the paired check)

**Verdict.** Two arms pass the screen with room to spare. Pilots every 12th carrier with a second
chipped pilot symbol (D12x2c) predict ×1.31 on MPG and ×1.27 on MPP at the A2 point (0 dB), and
every 8th carrier (D8x2c) ×1.33 and ×1.23. The bar was ×1.10 on both. Both hold at −1.5 and +1.5
dB. At equal peak (−5.5 dB) no arm is worse than today's: the OFDM rungs barely decode there, so
the link sits on the tone floor for every arm alike. These are model predictions, reported as
paired ratios against W0. No absolute figure here is a claim that ARSFI's 1,500 B/min is met:
the harness's 0 dB reference is about 1 dB easier than the bench's per-point rule (method, and
the spreading study's baseline note).

**Calibration on the fine pass.** W0's fine rows by the §5a weights predict MPG 2,245 and MPP
2,046 B/min against the baseline's steady 2,110 and 1,788: +6.4 % and +14.4 %, inside §3.5's 15 %.
The coarse pass gave +7.4 % and +10.6 %. MPP sits near the edge: the model sees no rate-control
tries, re-encodes or pieces, which cost the harness more on MPP.

**The A2 points.** Each arm against W0 on the rungs both ran, weighted by the baseline's rung mix
(§5a), 400 payloads a point (4 pieces of 100), 4 copies, 4 frames a transmission. "Best" is the
best single rung's bytes a frame sent against W0's best.

| Channel | S:N, dB | D12x2c mix | D12x2c best | D8x2c mix | D8x2c best | D8x2c:rate mix | D8x2c:rate best |
|---|---|---|---|---|---|---|---|
| MPG | −1.5 | ×1.301 | ×1.308 | ×1.323 | ×1.373 | ×1.215 | ×1.199 |
| MPG | 0 | ×1.314 | ×1.356 | ×1.328 | ×1.384 | ×1.268 | ×1.318 |
| MPG | +1.5 | ×1.350 | ×1.410 | ×1.239 | ×1.266 | ×1.174 | ×1.275 |
| MPP | −1.5 | ×1.180 | ×1.127 | ×1.165 | ×1.126 | ×1.190 | ×1.199 |
| MPP | 0 | ×1.266 | ×1.246 | ×1.229 | ×1.259 | ×1.182 | ×1.239 |
| MPP | +1.5 | ×1.267 | ×1.267 | ×1.279 | ×1.298 | ×1.216 | ×1.320 |

The mix covers rungs 8–11 for D8x2c and D12x2c on MPG (83.6 % of the baseline's data frames),
8–12 for the others (89.4–90.9 %). The gain is mostly the cells: D12x2c carries 1,520 data cells a
frame against 1,176 (×1.29), D8x2c 1,454 (×1.24). No arm's first copies fall more than 2 frames in 400 below
W0's at any rung and S:N (the lowest: D12x2c MPP rung 8 at −1.5 dB, 99 against 101), and most are
above, so the sparser grid costs nothing measurable in estimation on these
channels at these S:N values. Spending the cells on a lower code rate (":rate") decodes more first
copies (MPG 0 dB rung 11: 114 of 400 against 41) but carries less a frame than spending them on
bytes; with HARQ, bytes win.

**Equal peak (−5.5 dB).** Only rungs 7 and 8 decode at least 10 % of first copies, and only for
some arms: MPG rung 7 delivers 532 (W0), 585 (D12x2c), 523 (D8x2c) and 605 (D8x2c:rate, rung 8)
B/min by the formula; on MPP only D8x2c:rate reaches 10 % (rung 7, 297 B/min), so the coarse rows
stand and the link would be on the tone floor for every arm. D8x2c's 523 against 532 is one point
of 400 payloads (65 and 103 first copies), within its spread; it is not counted as a loss, and not
as a gain either.

**Today's frames through the new receivers.** The 36 points of the coarse grid at 0 dB, rungs
7–12, rerun through each arm's receiver on W0's own seeds (the same payloads, channel and noise):
the first copies decoded are the same to the frame at every point. The joint mode naming (dense
against ordinary chips, §4a) misses some of today's frames that W0's receiver names: on MPG rung 12
294 named of 306 (3 wrongly), rung 10 195 of 209, and the blocks whole after four copies drop
95 → 91 and 99 → 95 there; elsewhere 0–1 in 100. That loss belongs to a receiver that has to guess
the grid. Two stations that agree on the grid at the call, as the dense rungs already do with bit
7 (ADR-0164), name every frame of the session in one grid only, as W0 does today, and lose
nothing. The `--long` rows of the coarse pass ran on other seeds and are superseded by this
check.

**What was not measured.** The harness: no arm has run two daemons. The rate controller's choices
on the new rungs (the model holds W0's rung mix fixed). Rungs 13–16 and the 500 Hz air. A
transmission's real F and T on the new frames (kept equal: the frames are the same length).
Short messages and strong signals are untouched by construction (the DENSE rungs 20–25 and the
tone rungs do not change), but the harness would have to show it.

**Recommendation.** D12x2c as the one candidate for the shared protocol change, with D8x2c as its
fallback if D12x2c's estimation fails on a harness path the model does not have (a delay spread
past 5 ms needs the pilots closer). Its next step is the harness A/B, which needs Facundo's OK.

## 8a. The per-point reference (rule written 2026-12-28 21:00Z, before it is computed)

The spreading study's second baseline (`baseline-beta32.md`, per-point reference: MPG −1.18 dB,
MPP −0.99 dB on the OFDM reference) moves the link's rungs lower: rungs 7 and 8 carry 30–33 % of
its data frames, tone rung 5 6–18 %. This study's grid has no point at those offsets, and no new
run is made for them. The verdict there is read from the −1.5 dB rows, the nearest point and the
harder one, as follows:

* The weights are the per-point baseline's data frames sent by rung, pooled over its 20 trials
  per channel (the sender's sidecar, as `read_baseline.py` counts them).
* An OFDM rung's bytes a frame sent (B·p_4/E) come from the fine rows at −1.5 dB where both W0 and
  the arm have one. Where either lacks one (rungs 7 and 12), both come from the coarse −1.5 dB
  rows, so a rung is always compared within one pass.
* A tone rung's frames are the same for every arm. They are given W0's value, which is unknown
  here, so the ratio is reported two ways: over the OFDM rungs alone, and diluted as if a tone
  frame carried as many bytes as W0's mean OFDM frame (an upper bound on the dilution, since a
  tone frame carries less).
* The screen's ×1.10 is applied to the diluted ratio.

**Result.** D12x2c still passes at the per-point reference; D8x2c and D8x2c:rate pass on MPP only
by a hair. The per-point baseline's mix is MPG tone rungs 9.0 %, OFDM rungs 7–12 90.6 %; MPP tone
20.0 %, OFDM 80.0 % (rung 7 15.5 % and 17.2 %, rung 8 14.7 % and 15.9 %). Rungs 7 and 12 come
from the coarse rows where the fine pass has none.

| Arm | MPG, OFDM rungs | MPG, diluted | MPP, OFDM rungs | MPP, diluted |
|---|---|---|---|---|
| D12x2c | ×1.295 | ×1.269 | ×1.198 | ×1.158 |
| D8x2c | ×1.289 | ×1.263 | ×1.132 | ×1.105 |
| D8x2c:rate | ×1.182 | ×1.165 | ×1.128 | ×1.102 |

The gain shrinks at this reference because a fifth of MPP's frames are tone frames, which the
arms do not change, and the low rungs gain less than rungs 9–11. The recommendation of §8
stands: D12x2c, with D8x2c as its fallback.
