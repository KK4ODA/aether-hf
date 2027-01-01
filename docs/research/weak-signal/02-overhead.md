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

## 9. The harness A/B (registered 2026-12-29, before any build is run)

The author's go of 2026-12-29 00:17Z: a bench-only daemon with the D12x2c grid, two daemons on
MPG and MPP at both 0 dB references, paired against beta.32. Nothing is released.

### 9.1 What is built

One build of v0.3.0-beta.32's tree (commit d158bd33) with an environment switch read once at
start, `AETHER_WS2`. Unset, the daemon is beta.32 byte for byte; both stations of a trial run the
same setting. With `AETHER_WS2=d12`, on the 2 300 Hz air:

* OFDM modes 1 to 10 (rungs 7 to 16) go out on the D12x2c grid of §4a: a pilot every 12th
  carrier, moved by 4 carriers from one symbol to the next (the same carriers every third
  symbol), both band edges always pilots, and full pilot symbols at data symbols 0 and 16. The
  frame is as long as today's (34 symbols, 1.054 s). The payload is scrambled as the dense rungs'
  is. Each rung keeps its modulation and code rate, so a frame carries more bytes (§3, "spend on
  bytes"); the link learns the bytes a frame from the PHY, as it does for every rung.
* The receiver of those frames is the dense rungs' receiver (ADR-0164: a Wiener estimate in time,
  then across frequency) with the grid's pilot period (3 symbols) and its second full pilot
  symbol, as the model's `GridReceiver` is.
* Mode 0 (rung 6), modes 11 to 13 (rungs 17 to 19), the dense rungs 20 to 25, the tone rungs,
  the control frames, the call, the protocol and the rate controller and its tables are
  unchanged.

**One difference from the model's arm: the mode's name.** The model gave the grid's frames chip
sequences of their own, two symbols long, named against the ordinary ones (§4a). The build keeps
each mode's ordinary chip sequence and sends its parts 0 and 2 on symbols 0 and 16, where a LONG
frame sends them too. The receiver reads the chips of symbols 0, 8, 16 and 24 from each symbol's
own pilots and takes the hypothesis with the largest correlation, normalised by the chips it
spans: symbols 0 and 16 for modes 1 to 10, all four for the others. That keeps one sequence table
and today's rung numbers. A grid frame is named from two symbols of chips, as in the model; a
product would agree the grid at the call instead (§8). Before any run, a unit test checks that
every mode's frame comes back named and decoded on a clean path, and the naming's false rate on
noise is measured and reported.

### 9.2 Runs and order

1. **Equivalence.** Switch unset: the station example `air_identity` gives the same output as
   beta.32's own build, and 3 draws a channel at the A2 point are each within 5 % of study 1's
   same-seed trial. Otherwise the build is not beta.32 and nothing runs.
2. **The A2 point.** `link_weak.py --seeds 20 --reference ofdm --back ofdm`, seeds 400 + 1000k
   (MPG) and 401 + 1000k (MPP), paired with study 1's beta.32 trials (`baseline-beta32`). Pass:
   the method's harness pass (R1, its §5): aggregate goodput ratio at least 1.10 on both MPG and
   MPP, every trial the baseline delivered delivered, no radiated overlap. 1.05 to 1.10 is a
   narrow miss for the author.
3. **The per-point reference.** The same at MPG −1.18 dB and MPP −0.99 dB (`--snr`), paired with
   `baseline-beta32-pp`'s trials on the same seeds. Judged by the same lines and reported beside
   step 2, since which reference defines 0 dB is still the author's decision. A pass at one
   reference and a miss at the other goes to him with both.
4. **Equal peak.** `--reference tone --back tone`, 20 draws a channel, the same seeds, paired with
   study 3's switch-off trials (`study3-harness/off-peak`, beta.32 by its own equivalence check).
   Pass: ratio at least 0.97 on both.
5. **No loss.** The method's §4 sets (strong speed points, typical paths, short messages,
   survival) with their bounds, reruns and draw counts, paired with study 3's switch-off runs on
   the same draws (`study3-harness/noloss/off-*`).

Steps 3 to 5 run only if step 2 passes or misses narrowly. Reported always: the aggregates at
both references beside 1,500 B/min with study 1's caveat (paired ratios are the claim), the
in-trial S:N, the rung use, the seeds and the radiated overlaps. A failing line stops the arm; it
is explained with a trace before anything changes, and nothing is retuned between runs.

## 10. The harness A/B: results (2026-12-29)

**At A2's clean-path 0 dB the grid passes R1 on both channels: MPG ×1.345, MPP ×1.216, 40 of 40
trials delivered, no radiated overlap.** Facundo chose that setting of 0 dB as the main ARSFI figure
on 2026-12-29 (the equal-peak result goes beside it). This is our own harness, not ARSFI's test.

The build is `bench/study2-grid.patch` on v0.3.0-beta.32 (`docs/research/weak-overhead/bench/`),
daemon SHA-256 `31f74bf28d114dab76dbfb9cb9ddf6c2a306d29f2e61ea9f7a199509faa4f5f1`. With the switch
off, `air_identity` prints exactly what beta.32's build prints, and three harness draws a channel
give study 1's goodput to the byte a minute (MPG 1,854, 2,154, 1,913; MPP 1,692, 1,623, 1,802).
With it on, every rung of the 2 300 Hz air round-trips with its count, and the receiver's SNR
reading stays within 0.5 dB of today's from −4 to +30 dB (`tests/study_grid.rs`, AWGN).

| 20 draws, A2 0 dB | beta.32 | grid | ratio | per-draw ratio (median, min, max) |
|---|---:|---:|---:|---|
| MPG, B/min | 1,945 | 2,615 | ×1.345 | ×1.373, ×1.002, ×1.808 |
| MPP, B/min | 1,648 | 2,005 | ×1.216 | ×1.206, ×0.788, ×1.734 |

One MPP draw (s17401) was slower than beta.32's (×0.79); no MPG draw was. The model had predicted
×1.31 and ×1.27. Data: `/mnt/project-files/weak-signal/study2-harness/d12-a2/`.

## 11. Equal peak and the no-loss sets: the grid fails on fast fading (2026-12-29)

**The grid fails the survival line on 10 Hz flutter: `15m-equatorial-flutter-2300` takes ×4.2
the air of beta.32 (bound ×1.25), because its pilots sample each carrier too seldom to follow
the fading.** Every other line passes. By §9's rule the failing line stops the arm: the weak
short messages and the per-point reference were stopped unfinished, and nothing was retuned.

| Set (paired with study 3's switch-off runs) | Runs | Result | Bound |
|---|---:|---|---|
| Equal peak, MPG | 20 | 913 vs 916 B/min, ×0.996, all delivered, no overlap | ≥ ×0.97 |
| Equal peak, MPP | 20 | 900 vs 890 B/min, ×1.012, all delivered, no overlap | ≥ ×0.97 |
| Strong speed points (9 × 5) | 45 | pooled ×0.999, worst point MPG +20 ×0.985 | each ≥ ×0.97, pooled ≥ ×0.99 |
| Typical paths (8 × 10) | 80 | 80 of 80, median air ×0.826, every scenario ×0.78–×0.995 | ≤ ×1.03 |
| Short messages, 2 300 Hz (2 × 10) | 20 | a message ×1.000 (Winlink exchange), ×0.983 (30 m QSB reply) | ≤ ×1.03 |
| Short messages, 500 Hz (2 × 10) | 20 | a message ×1.000 (P2P), ×1.030 (VarAC chat) | not judged, below |
| Survival (7 × 3) | 21 | 21 of 21 delivered, no overlap; flutter air ×4.216 | each ≤ ×1.25 |

No run of any set had a radiated overlap. The grid acts only on the 2 300 Hz air (`mode_layout`
needs the dense air), so the 500 Hz pair differs from beta.32 only by the harness's own spread,
which study 3 measured at ×1.078 with the same daemon run twice (03-reply.md §12); as there, the
500 Hz rule of §4 cannot be judged. The other survival scenarios: long-path echo ×0.833, VARA QRM
×0.806, AWGN ×1.029, good throughput ×1.038, band closing ×1.000, RTTY contest ×1.232 (inside
the bound by 2 %).

**The trace.** The flutter path is ITU flutter, 10 Hz, at +10 dB. On its three draws beta.32 sent
its data at rungs 8 to 11 and the receivers decoded 37 of 37 frames at rungs 8 to 10 (rung 11, 7
of 12). The grid's stations started at the same rungs and decoded 2 of 62 at rungs 7 to 10 (0 of
27 at rung 10, 2 of 23 at rung 7, 0 of 12 at rung 8); the rate controller then stepped down to the
tone rungs, which carried the message at 87–91 bit/s against beta.32's 430–937. The arithmetic
matches. An OFDM symbol is 31 ms. LONG puts a pilot on every fourth carrier in every symbol, so the
receiver sees each pilot carrier's fading every 31 ms and can follow it up to about 16 Hz. The grid
moves its pilots by four carriers a symbol, so a carrier is seen every third symbol, every 93 ms:
fading faster than about 5 Hz aliases, and 10 Hz flutter is twice that. The model study had no
flutter channel (its paths were ITU Good, Moderate and Poor and the IONOS channels, all under
2 Hz), which ADR-0080 had warned of: bench a receiver change on flutter too.

**What this leaves.** The grid's gain on the weak MPG and MPP paths stands (×1.345 and ×1.216 at
A2, no loss at equal peak, faster on typical paths), but as built it cannot be offered: a station on
a fluttering path would lose its OFDM rungs. Any successor must sample its pilot carriers in every
symbol, as LONG does (every second symbol follows only up to about 8 Hz), or fall back to LONG
where the receiver measures fast motion. Either is a new
arm with its own model screen, flutter included, before any harness run. Data:
`/mnt/project-files/weak-signal/study2-harness/{peak,speed,typical,short,survival}/` (each with
`JUDGEMENT.txt`); judges `bench/peakjudge.py` and `bench/nolossjudge.py`.

## 12. Study 2b: a fixed comb that follows fast fading (written 2026-12-29, before any run)

The coordinator asked, after §11, for the model study of a fixed version with fast fading added,
its goal, channels and pass lines written before the first run, and a report before any harness
run. This section is that record. Nothing below is changed after the first run.

**The goal.** Keep most of the grid's gain on the weak MPG and MPP paths while following 10 Hz
flutter as LONG does. A pilot carrier must be seen in every symbol (31 ms), as §11 requires.

**The arms.**

| Arm | Pilots | Data cells a frame | Against LONG |
|---|---|---:|---:|
| W0 | LONG today: every 4th carrier, full pilot symbols at 0, 8, 16, 24 | 1 176 | ×1.000 |
| D12x2c | §9's grid: every 12th, moved by 4 a symbol | 1 571 | ×1.336 |
| C8x2c | every 8th carrier (0, 8, … 56) in every symbol, chipped full pilot symbols at 0 and 16 | 1 519 | ×1.292 |
| C6x2c | every 6th carrier (0, 6, … 54) and carrier 56 in every symbol, the same full pilot symbols | 1 426 | ×1.213 |

Data cells are counted over the frame's 32 data symbols by the arms' own layouts. C8x2c and C6x2c
send each rung's modulation and code rate (`spend` "bytes"), as D12x2c did. Their receiver is
D12x2c's with two changes, both flagged `moving` in `scratch/arms.py`: the time filter is made
for the Doppler spread, of 1, 3, 6, 10 and 20 Hz (2σ), whose filter predicts each pilot best from
the others (the Wiener filter's leave-one-out error), where D12x2c's is made for 1 Hz always; and
the noise is the smaller of the time reading and the full pilot symbols' second difference across
carriers 40 Hz apart, which fast fading does not raise. Pilot carriers 320 Hz (C8) or 240 Hz (C6)
apart resolve delays up to 3.1 or 4.2 ms; LONG's 160 Hz resolve 6.2 ms.

**The channels.** The firmware's MPG and MPP, as §4. For fast fading the firmware has no profile,
so the model's own channel (`aether_model.channel`) on the baseband, its S:N in 3 kHz against the
frames' mean power (`ionos_frames.py` with a lower-case `--profile`):
- `flutter` (CCIR flutter: two rays 0.5 ms apart, 10 Hz), with a 25 Hz carrier offset, at +5,
  +10 and +15 dB: the harness's `15m-equatorial-flutter-2300` path is +10 dB.
- ITU `poor` (2 ms, 1 Hz) and `moderate` (1 ms, 0.5 Hz) at 0 and +5 dB.
- `high-moderate` (3 ms, 10 Hz) at +10 dB: reported, not judged (its delay is at C8's limit).

**The points.** Each point is 100 payloads sent 4 times (RV 0, 0, 2, 3), 4 frames a
transmission, 4 s apart, as §4a's coarse pass. The arms of a point share its seed, so they meet
the same fading and noise. Rungs 7 to 12 on every channel; at the equal-peak point (−5.5 dB
against OFDM, as §6) rungs 7 to 10. W0 and the two fixed combs run every channel; D12x2c runs
flutter only, as the check that the screen can fail. One more cell checks the receiver change
is off for D12x2c: §4a's coarse D12x2c point at MPG 0 dB rung 9 (seed 369) must give its old
decodes, 59/95/98/98, exactly.

**The measures.** For a rung: the share whole after the first copy, p₁, and the bytes a frame
sent, B·p₄/E (§5). On MPG and MPP, a rung mix's delivery is §8's: the beta.32 baseline's rung mix
(`summarize.py` MIX) over the rungs measured, times the baseline's frames a second.

**The pass lines.** A candidate passes the model screen if it meets all five.
1. Weak: at A2 0 dB, its delivery by the mix is at least ×1.10 W0's on MPG and on MPP.
2. Equal peak (−5.5 dB): its best rung's bytes a frame are at least ×0.97 W0's, or both arms'
   best rungs deliver under a tenth of the payload (both left to the tone floor, as in §8).
3. Flutter, each of +5, +10 and +15 dB: its best rung's bytes a frame are at least ×0.90 W0's,
   and on every rung where W0's p₁ is 50 % or more, its p₁ is no more than 10 points under W0's.
4. ITU Poor and Moderate, each of 0 and +5 dB: its best rung's bytes a frame are at least ×0.97
   W0's.
5. The off check above repeats exactly.

D12x2c is expected to fail line 3; if it passes, the screen cannot see what the harness saw, and
the study stops there. If both fixed combs pass, the recommendation is the one with the larger
weak gain; if neither passes, the study reports that and stops. Either way the result goes to
Facundo before any harness run.

Before this section was written, four smoke runs checked that the tool's model-channel path
works: 12 payloads at flutter +10 dB, rung 9, seed 3, two copies. W0, C8x2c and C6x2c decoded
12 of 12 first copies and D12x2c 0 of 12. They are not part of the screen (its seeds start at
200001), and nothing above was set from them. The driver is `scratch/screen2b.py`.

## 12.1. The screen's result: neither fixed comb passes (2026-12-29)

**Neither C8x2c nor C6x2c passes §12's screen: both follow 10 Hz flutter, better than LONG does,
but both lose on MPP, at the weak point and at equal peak.** By §12's rule the study stops here
and no harness run follows. The off check repeated D12x2c's decodes exactly (59/95/98/98), and
D12x2c failed line 3 at every S:N, so the screen sees what the harness saw.

| Line | C8x2c (every 8th carrier) | C6x2c (every 6th carrier) | Bound |
|---|---|---|---|
| 1 weak, MPG 0 dB | ×1.246 (2 727 vs 2 188 B/min) | ×1.227 | ≥ ×1.10 |
| 1 weak, MPP 0 dB | ×0.478 | ×1.054 | ≥ ×1.10 |
| 2 equal peak, MPG | ×1.066 | ×1.180 | ≥ ×0.97 |
| 2 equal peak, MPP | ×0.278 | ×0.627 | ≥ ×0.97 |
| 3 flutter +5 / +10 / +15 dB | ×1.384 / ×1.385 / ×1.253 | ×1.357 / ×1.400 / ×1.175 | ≥ ×0.90, p₁ ≥ W0's − 10 |
| 4 ITU Poor 0 / +5 dB | ×0.555 / ×0.543 | ×1.055 / ×1.116 | ≥ ×0.97 |
| 4 ITU Moderate 0 / +5 dB | ×1.212 / ×1.342 | ×1.232 / ×1.291 | ≥ ×0.97 |
| high-moderate +10 dB (report) | ×0.194 | ×0.452 | none |
| D12x2c on flutter (check) | ×0.162 / ×0.146 / ×0.144 | | must fail |

On flutter the fixed combs decode where LONG does and more: at +10 dB, rung 12's first copies
76 % (C8) and 85 % (C6) against LONG's 63 %, D12x2c's 0 %. The gain over LONG is the time filter
that picks its Doppler spread (LONG interpolates in time by a fixed rule); the pilots seen in every
symbol are what lets it follow at all.

**Why they lose on MPP.** MPP is two rays 2 ms apart fading at 1 Hz (the firmware's own
description). Its channel changes across the band about every 250 Hz (a notch every 500 Hz), so
the receiver needs pilots close together in frequency; it needs few in time, since 1 Hz changes
little across a 1 s frame. MPG (0.5 ms) changes across the band four times more slowly, and
flutter (0.5 ms, 10 Hz) needs the opposite: pilots often in time, sparse in frequency. A pilot
grid spends its pilots on one axis or the other. D12x2c spent them on frequency (each 4th carrier,
seen every third symbol) and lost flutter; the fixed combs spend them on time (every 8th or 6th
carrier, every symbol) and lose MPP and, for C8, ITU Poor; C6, at 240 Hz, is at the edge (it
passes ITU Poor by 6–12 % and misses MPP's weak line). LONG has both (every 4th carrier, every
symbol), which is why it costs 1 176 data cells where the others carry 1 426 to 1 571. The
high-moderate path (3 ms and 10 Hz together) shows the same: LONG ×1, C6 ×0.45, C8 ×0.19.

**What this leaves.** No single sparser grid keeps LONG's reach on every HF path in this model.
A layout that cuts pilots would have to change with the path: today's LONG wherever fast fading
and a long delay come together, and one of the sparser grids where the receiver measures that one
of them is small. That needs a measurement, a choice and its signalling between stations (a link
protocol change) and its own study. Data: `/mnt/project-files/weak-signal/study2b-model/`
(`screen.jsonl`, `JUDGEMENT.txt`); judge `scratch/judge2b.py`.

## 13. Study 2c: a pilot layout that changes with the path (written 2026-12-29, before any run)

Facundo asked, after §12.1, to test a layout that changes with the path, with a switch to revert
it, a link protocol change allowed since Aether is in beta. This section is the model study's
record, written before its first run; nothing below is changed after it. A build and a harness
run come only after the model result has gone to Facundo.

**The idea.** §11 and §12.1 found that a sparser grid gives up one axis: D12x2c follows delays up
to 5 ms but fading only to about 5 Hz, and C6x2c and C8x2c the reverse. A session can measure
which axis its path needs and send the grid that serves it, falling back to LONG when it needs
both or when the measurement is unsure.

**The reading.** Two numbers a receiver already computes from the pilots of each frame, whatever
its layout:
- the Doppler spread whose time filter predicts each pilot best from the others (§12's
  leave-one-out pick, of 1, 3, 6, 10 and 20 Hz), and
- the delay window the pilots across frequency are likeliest under (the dense receiver's
  `_delay_window`, of 0.8, 1.6, 3 and 5 ms).

A transmission's reading is the largest Doppler pick and the largest delay window of its frames.
On LONG frames the model reads them with LONG's pilot pattern (every 4th carrier in every symbol,
full pilot symbols at 0, 8, 16 and 24) through §12's moving receiver, arm `c4m`; that arm is used
only for the reading, since its mode naming is not today's air. On D12x2c and C6x2c frames the
readings are those arms' own; D12x2c's time filter keeps its 1 Hz design, and its pick is computed
only to be read.

**The arms.**
- **A2**, two layouts: D12x2c when the last reading's Doppler pick is 3 Hz or less, LONG
  otherwise.
- **A3**, three layouts: D12x2c as A2; otherwise C6x2c when the delay window is 0.8 ms; otherwise
  LONG.

The rule's thresholds follow from the grids, not from runs: D12x2c sees a carrier every 93 ms,
which follows fading to about 5 Hz, so a 3 Hz pick keeps a margin; C6x2c's pilots 240 Hz apart
lost the 2 ms paths of §12.1 and passed the 0.5 ms ones, so it is used only under the shortest
window. A session starts on LONG and its first reading decides; the model scores each point on
the layout the reading of the point's first transmission (four LONG frames) names, so a wrong
first reading costs the point all its delivery on the wrong layout. If A2 and A3 both pass,
A2 is recommended (one decision and one failure mode fewer), and A3's extra flutter gain is
reported.

**The points.** §12's points and seeds exactly (§12's rows are reused where an arm ran there,
since a point's seed fixes its fading and noise), plus D12x2c on every cell where §12 left it
out, plus `c4m` on every cell for the reading. Every row records its frames' Doppler picks and
delay windows. The judge is `scratch/judge2c.py`.

**The pass lines.** An arm passes the model screen if it meets all seven.
1. Weak: at A2 0 dB, its delivery by the mix (§8) is at least ×1.10 W0's on MPG and on MPP.
2. Equal peak (−5.5 dB): its best rung's bytes a frame are at least ×0.97 W0's, or both are left
   to the tone floor (§12, line 2).
3. Flutter at +5, +10 and +15 dB: its best rung's bytes a frame are at least ×0.97 W0's (§12's
   ×0.90 is raised: falling back to LONG must cost nothing), and §12's line on p₁.
4. ITU Poor and Moderate at 0 and +5 dB: at least ×0.97 W0's.
5. High-moderate (3 ms, 10 Hz) at +10 dB: at least ×0.97 W0's (reported only in §12; judged
   here, since the fallback is meant to cover it).
6. The reading leaves a wrong layout: on flutter and high-moderate, at least 95 % of D12x2c's own
   transmissions read a Doppler pick above 3 Hz; on high-moderate, at least 95 % of C6x2c's read a
   window above 0.8 ms. And it does not flap: on MPG, MPP, Poor and Moderate, at least 90 % of
   D12x2c's own transmissions read 3 Hz or less.
7. The reading changes no decode: the off check of §12 (D12x2c, MPG 0 dB, rung 9, seed 369)
   gives 59/95/98/98, and W0's and C6x2c's rows on three §12 points repeat exactly.

Line 6 stands in for what a session does after it switches: it keeps reading, and a reading that
names another layout moves it there. The model does not run a session; how fast a switch happens,
what it costs and what a path that changes mid-session does are the harness's, to be registered
before that run with the build's protocol.

**The protocol, for the build that would follow.** Not built in this study; written here so the
model's arms are what a build can carry. The receiver of data decides the layout it wants from
its own reading and states it in each answer (two bits: LONG, D12x2c, C6x2c, a fourth value
spare); the sender states in each header which layout its data frames use, so a lost answer never
leaves the two stations on different layouts. A station says it can switch with a capability in
the call and the acceptance, as the fast rungs did (ADR-0165), so an older station connects and
stays on LONG. The revert switch is a station setting that leaves the capability out, which keeps
every session on LONG. The coordinator asked that the same change leave room for study 3's
1.5 s reply with 15-frame transmissions (03-reply.md §12, on its own branch), which Facundo keeps
for one combined change; the capability, the switch and a link protocol bump, if one is needed,
are designed once for both, and study 3's part still needs Facundo's own yes.

### 13.1. The screen's result: one narrow miss, at MPP equal peak (2026-12-29)

**Both switched arms pass six of the seven lines and miss line 2 on MPP by 1 point: ×0.959
against ×0.97.** By §13 neither passes; the miss goes to Facundo with its numbers, as every narrow
miss does. The reading did what the rule needs on every path: the first transmission picked
D12x2c on all 40 slow points and LONG or C6x2c on all 24 fast ones, and the off check and 89 rows
shared with §12's screen repeat exactly.

| Line | A2 (LONG, D12x2c) | A3 (and C6x2c) | Bound |
|---|---|---|---|
| 1 weak MPG 0 dB, by the mix | ×1.322 (2 892 vs 2 188 B/min) | ×1.322 | ≥ ×1.10 |
| 1 weak MPP 0 dB | ×1.223 (2 468 vs 2 018) | ×1.223 | ≥ ×1.10 |
| 2 equal peak MPG | ×1.208 | ×1.208 | ≥ ×0.97 |
| 2 equal peak MPP | **×0.959** | **×0.959** | ≥ ×0.97 |
| 3 flutter +5 / +10 / +15 dB | ×1.000 each (LONG) | ×1.202 / ×1.400 / ×1.000 | ≥ ×0.97 |
| 4 ITU Poor 0 / +5 dB | ×1.236 / ×1.339 | same | ≥ ×0.97 |
| 4 ITU Moderate 0 / +5 dB | ×1.325 / ×1.428 | same | ≥ ×0.97 |
| 5 high-moderate +10 dB | ×1.000 (LONG) | ×1.000 (LONG) | ≥ ×0.97 |
| 6 D12x2c reads fast paths as fast | 597 of 600 transmissions | | ≥ 95 % |
| 6 C6x2c reads high-moderate's delay | | 150 of 150 | ≥ 95 % |
| 6 D12x2c reads slow paths as slow | 1 084 of 1 087 | | ≥ 90 % |

**The miss.** At −5.5 dB on MPP every OFDM rung of either layout delivers 7 to 11 bytes a frame
of 46 to 123: W0's best is rung 7 (75 of 100 whole after four copies, 10.9 bytes a frame),
D12x2c's rung 9 (32 of 100, 10.5); D12x2c's rung 7 got 46 of 100. It is the edge of OFDM, where
the session runs on the tone floor (§8 and §11), and each count has a binomial spread of about
±5 of 100. The harness's equal-peak runs of D12x2c (§11) measured MPP ×1.012 with the whole stack
choosing rungs. The model's line holds an OFDM rung that the session would not choose there.

**A2 against A3.** The same verdict. A3's third layout adds +20 % and +40 % on flutter at +5 and
+10 dB and nothing elsewhere; §13 recommends A2 when the verdicts are equal.

The reading costs little: one Doppler pick per frame from the pilots the receiver already has.
Smoke runs before the screen (seed 3, 8 payloads, rung 9 on flutter +10 and MPP 0 dB) checked that
every arm records its readings; nothing in §13 was set from them. Data:
`/mnt/project-files/weak-signal/study2c-model/` (`screen.jsonl`, `JUDGEMENT.txt`); driver
`scratch/screen2c.py`, judge `scratch/judge2c.py`.

## 14. Study 2c on the harness: the build and its pass lines (written 2026-12-30, before any build)

Facundo's go of 2026-12-30 01:18Z: build the two-layout rule (A2 of §13) bench-only, with a revert
switch, and test it on the harness against beta.32, the narrow miss of §13.1 accepted. Nothing is
released or merged.

### 14.1 What is built

One build of v0.3.0-beta.32's tree (d158bd33) behind an environment switch read once at start,
`AETHER_LAYOUT`. Unset, the daemon is beta.32 byte for byte and offers nothing new. With
`AETHER_LAYOUT=d12`, on the 2 300 Hz air:

* **Two layouts for rungs 7 to 16.** LONG as today, and D12x2c of §4a (a pilot every 12th carrier
  moved by 4 a symbol, both band edges always pilots, full pilot symbols at data symbols 0 and
  16, the payload scrambled, each rung's modulation and code rate kept, so a frame carries more
  bytes). The D12x2c frames carry chip sequences of their own on symbols 0 and 16, chosen against
  the ordinary ones as the model's were (§4a), so the receiver names layout and mode together
  from the frame, as in §13's screen. Study 2's build kept the ordinary sequences; this one
  cannot, since both layouts are now on the air.
* **The reading.** For each OFDM data frame of the other station, the receiver picks the Doppler
  spread among 1, 3, 6, 10 and 20 Hz whose Wiener filter in time predicts each pilot carrier best
  from its other pilots (leave-one-out), as the model's receiver does (§12, §13's `c4m` arm on
  LONG frames). A transmission's reading is the largest pick of its frames.
* **The rule (A2).** A station decides once a session which layout it wants for the other
  station's data: from the first transmission of the other station in which it reads any OFDM
  data frame, D12x2c if that transmission's reading is 3 Hz or less, LONG otherwise. Until then,
  and for good if no such transmission comes, it wants LONG.
* **Saying it.** The call offers the ability (bit 4 of the turnaround byte, which every earlier
  station reads under its mask), and the acceptance answers (byte 1, bit 1, which earlier
  acceptances leave clear). In a session where both offered it, every header and every answer
  carries the sender's wish in byte 6 bit 6, and the field it takes, `missed`, shrinks to two
  bits (0, 1, 2 frames, 3 for more or unknown). `missed` is only shown and recorded; no decision
  reads it.
* **Following it.** A station cuts its new blocks of rungs 7 to 16 in the layout the other station
  last asked for; a block keeps its layout for every copy, and a re-encoded block takes the
  layout asked for at the time. The rate controller is unchanged: it reads the bytes a frame of
  the layout in use carries, as in study 2's build.
* **The revert switch** is the environment variable here. In a product it is a station setting
  that leaves the offer out of the call and the acceptance; the station then sends and asks for
  LONG only. One switched station with an older one, or with one switched off, therefore runs
  LONG.

Study 3's 1.5 s reply and 15-frame transmissions need no bit of this: 15 fits the fast session's
four-bit count, and the reply wait is a setting. A product build of both would be one change.

### 14.2 Runs, order and pass lines

1. **Equivalence.** Switch unset: `air_identity` identical to beta.32's output, the granted
   vectors replay, and 3 draws a channel at the A2 point each within 5 % of study 1's same-seed
   beta.32 trial. Otherwise nothing runs.
2. **Older stations.** A unit test and two harness draws each way at the A2 point on MPG: a
   switched station with beta.32 connects, delivers, and sends no D12x2c frame.
3. **The A2 point.** `link_weak.py --seeds 20 --reference ofdm --back ofdm`, paired with
   `baseline-beta32` as in §9.2 step 2. Pass: aggregate ratio at least ×1.10 on MPG and on MPP,
   every trial delivered, no radiated overlap. ×1.05 to ×1.10 is a narrow miss for Facundo.
4. **Equal peak.** As §9.2 step 4: 20 draws a channel, ratio at least ×0.97 on both, paired with
   study 3's switch-off runs. MPP missed this line by a point in the model (§13.1); it is judged
   by the same bound, and a narrow miss goes to Facundo.
5. **No loss.** §9.2 step 5's sets with §11's bounds (strong speed points, typical paths, short
   messages, survival with `15m-equatorial-flutter-2300`), paired with study 3's switch-off runs.
6. **The rule on the air.** From the sidecars: in the A2 trials of step 3, the receiver wants
   D12x2c in at least 95 % of the session directions where it read a frame; on the flutter
   scenario, LONG in at least 95 %. Each session direction is counted once.

Steps 3 to 6 run only if 1 and 2 pass. A failing line stops the arm and is explained with a trace
before anything changes; nothing is retuned between runs. The per-point reference is not run:
Facundo chose A2 (§10). Reported always: the aggregates beside 1,500 B/min with study 1's caveat,
the layout and rung use, the seeds and the radiated overlaps.

### 14.3 How the build differs from §14.1

Four points of the build differ from §14.1's text. None changes a pass line.

* **The acceptance's bit** is byte 2, bit 6, not byte 1, bit 1. Byte 2 carries the SNR in its low
  six bits, and beta.32 reads it as `& 0x3F` (checked in its source), so the bit is left alone
  by an older station. Byte 1's bit 1 is in use. A unit test round-trips the call's and the
  acceptance's bits and checks that every older field reads the same.
* **The switch to D12x2c is a capacity swap.** When the other station's wish for the grid
  arrives, the table of bytes a frame carries, and the rate controller's copy of it, take the
  grid's values for rungs 7 to 16 for the rest of the session. A frame goes as a grid twin when
  its payload fills the grid's capacity. Blocks already cut at the long layout's size keep the
  long layout for every copy and every re-encode, so HARQ never mixes layouts within a block.
  §14.1 had a re-encoded block take the layout asked for at the time; here it keeps its own.
* **The receiver names grid twins only after its station asked for the grid.** The first build
  named both layouts in every session. Against a beta.32 caller, the new called station took one
  long-layout frame (MPG seed 400, 274.98 s) for a grid twin at acquisition confidence 1.11, lost
  that copy, and the session took another course (856.6 s against beta.32's 1,023.9 s). With the
  search gated, the same pair repeats beta.32's times to the tenth of a second (1,023.9 and
  879.7 s). Before its wish, a station's peer sends no grid frame, so nothing is lost by the gate.
  In the model (§8) joint naming lost up to 4 blocks in 100; the gate also removes that
  cost for every session that never asks.
* **`missed` in the daemon's frame log** is printed from the raw field, so in a layout session a
  set wish bit shows as "missed 4+". Only the display is wrong; no decision reads it.

### 14.4 Results (2026-12-30)

Daemon `aetherd-2c` (SHA-256 `90973d26…`), the switch set, paired with the runs §14.2 names.
Data: `/mnt/project-files/weak-signal/study2c-harness/<part>/`.

| Step | Runs | Result | Line | Verdict |
|---|---|---|---|---|
| 1. Equivalence, switch unset | `air_identity`, 3 draws a channel | byte for byte; B/min equal to beta.32 to the unit | identical, within 5 % | pass |
| 2. Older stations | 2 draws each way on MPG | delivered, times equal to beta.32's to 0.1 s, no grid frame | connect, deliver, no grid | pass |
| 3. A2 point | 20 a channel | MPG 2,575 against 1,945 B/min (×1.324), MPP 2,059 against 1,648 (×1.249); 40 of 40 delivered; no overlap | ×1.10 each | pass |
| 4. Equal peak | 20 a channel | MPG 914 against 916 (×0.998), MPP 882 against 890 (×0.991); 40 of 40; no overlap | ×0.97 each | pass |
| 5a. Strong speed points | 9 × 5 | 45 of 45; pooled ×0.993; WGN +25 ×0.963, WGN +30 ×0.948; every other point ×0.984 to ×1.011 | each ×0.97, pooled ×0.99 | **fail** |
| 6. The rule, A2 trials | 40 directions | grid asked in 40 of 40 | 95 % | pass |
| 5b. Typical paths | 8 × 10 | 80 of 80; median air ×0.854; scenarios ×0.806 to ×1.015 | ≤ ×1.03 | pass |
| 5c. Short messages, 2 300 Hz | 2 × 10 | 20 of 20; air ×1.001 (30 m QSB reply), ×0.893 (Winlink exchange) | ≤ ×1.03 | pass |
| 5c. Short messages, 500 Hz | 2 × 10 | 20 of 20; ×1.017 (P2P), ×1.054 (VarAC chat) | not judged (§11) | — |
| 5d. Survival | 7 × 3 | 21 of 21; flutter ×1.003; VARA QRM ×0.778; the rest ×0.997 to ×1.000 | each ≤ ×1.25 | pass |
| 6. The rule, flutter | 6 directions | long layout in 6 of 6 | 95 % | pass |

Per draw at A2 the ratio ran from ×1.039 to ×1.804 on MPG (median ×1.364) and ×0.959 to ×1.658
on MPP (median ×1.244). At the A2 point MPG and MPP both stand over 1,500 B/min; study 1's
caveat on what the harness's 0 dB means holds (baseline-beta32.md).

**Why the speed line fails.** No grid frame went on either WGN point: the sender used the dense
rungs 22 to 25, which have no twin, in all ten draws. What changed is where it started. The
called station read the caller's call (the robust OFDM connect request) 1.1 to 1.3 dB lower than
beta.32's call on every one of the ten WGN +25 and +30 draws (WGN +30: 20.08 to 20.34 dB against
21.33 to 21.62), stated 20 dB in its acceptance where beta.32's stated 21, and the sender's rate
controller opened at rung 22 where beta.32 opened at 23 (+25: 19.2 against 20.3 to 20.7). On a
120 kB message it climbed back a rung later each time: 5.2 % less on WGN +30, 3.7 % on +25. The
call differs from beta.32's in one bit (the layout offer, §14.3). At these SNRs the reading of a
frame is set by the waveform and the receiver, not the channel's noise, and it depends on what the
frame carries: the first data frames after the call read 0.3 to 0.8 dB higher in the new build
than in beta.32's, the other way. This is inferred from the ten draws' constant offset; it was not
isolated by a build that sends beta.32's call with the rest of 2c. By §14.2 the arm stops here;
nothing was changed or rerun, and the remaining sets were run to complete the record.

**A check of the trace (a diagnostic, not a pass line).** If the call's content sets the start, any
other change to the call's bytes should move it as much, and a callsign is such a change. The WGN
points ran again with the callsigns N4ABC and KD9QRS in place of W4ODA and KK4XYZ, 3 draws a
point, on the same daemon with the switch unset (beta.32 exactly, step 1) and set:

| WGN | Switch unset (beta.32), B/min | Switch set, B/min | Call read, unset / set |
|---|---:|---:|---|
| +20 | 41,174 | 41,072 | 17.6–18.0 / 17.8 dB |
| +25 | 49,013 | 50,432 | 19.3–19.9 / 20.1–20.6 dB |
| +30 | 50,491 | 53,215 | 20.2–20.3 / 20.9–21.0 dB |

With these callsigns beta.32 itself reads the call about 0.7 dB lower and loses what 2c lost with
the harness's callsigns (WGN +30 50,491 B/min, to the unit what 2c gave), and the layout's bit
turns it the other way (×1.054 at +30). The speed line's miss is the call's reading, which moves
by about a decibel with any change to the call's bytes, callsigns included; it is not the layout,
which sent no grid frame on these points. The same reading already makes beta.32's speed at
WGN +30 depend on the two stations' callsigns by 5 %.

**Verdict.** Every line the layout can act on passes: A2 ×1.324 and ×1.249, equal peak ×0.998
and ×0.991, typical, short and survival, the rule on the air both ways, no radiated overlap in
266 runs. The registered speed line fails on two WGN points, by 0.7 and 2.2 points under ×0.97,
for the reason above. Whether that miss stands is Facundo's decision (§14.2).

**Decision (Facundo, 2026-12-30 12:46Z).** The WGN speed miss is accepted as the call's reading,
not the layout: study 2c passes. The layout is a candidate for the one combined protocol change,
which needs his OK before any build. Nothing is merged or released.

## 15. The combined build under the open benchmark (written 2026-12-31, before any build or run)

Facundo paused the build of the layout with study 3's reply and longer transmissions until the
open benchmark was settled (2026-12-30 13:29Z). The method is `docs/spec/modem-benchmark.md`
(draft 0.2 on master; its tools, draft 0.3, in PR 87). The counted real-time campaign is paused
until Aether improves at 2300 and 500 Hz, so this change is judged by the method's route for two
builds of one modem: the lockstep harness (§4.7, §5.1), rows marked `lockstep`.

**The builds.** Arm B is the current release, v0.3.0-beta.40, the build the paused campaign's
seed-1 rows ran. Arm C is beta.40 with three changes behind one switch, `AETHER_LAYOUT`, read as a
list of words:

* `d12`: study 2c's layout (§13, §14), unchanged;
* `reply`: study 3's 1.52 s reply frame R1 for every floor control frame except the
  identification frames, and transmissions of up to 15 data frames (`03-reply.md` §12).

Both are offered in the call and the acceptance and used only when both stations offer them, so
a station without them connects as today. The switch unset is beta.40, and arm C's figures are
taken with `d12,reply`. Neither change acts at 500 Hz.

**The trial.** As §4 of the method: the call at time 0, more pseudo-random bytes queued than any
build sends, goodput the bytes delivered in order by 600 s of air × 60 / 600, connect time apart.
The harness has two departures, the same for both arms: the byte stream is the harness's own
seeded stream, not SplitMix64 of the seed, and time is the channel's air clock.

**The grid.** 2300 Hz: WGN, MPG, MPM and MPP at −10 … +30 dB in 5 dB steps, five seeds (§4.4's
forward and return seeds, the sender alternating by seed), 180 trials an arm. The noise of each
point is set once from each build's clean-path mean in 300–3300 Hz on that path and held fixed
(§2.3, D16); each trial records its measured mean S:N, `x_same` (§2.4) and its frame types'
levels. 500 Hz: the pilot's four points, one seed, both arms, to show the two builds identical
there.

**Pass lines.** All judged paired by seed (§5.1), on the receiver view unless named.

1. *Weak gain.* The ratio of medians is ×1.10 or more at MPG 0 dB and MPP 0 dB.
2. *No loss.* At every 2300 Hz point whose beta.40 median is 1,000 B/min or more, the ratio of
   medians is ×0.95 or more. Under 1,000 B/min (a few hundred bytes a trial) the ratio is
   reported, not judged.
3. *Same-radio view.* Each arm's curve (median goodput against median `x_same`, joined
   log-linearly) is read at beta.40's `x_same` points; arm C is ×0.95 of beta.40 or more wherever
   both are 1,000 B/min or more. This replaces the old equal-peak line.
4. *Speed points and the call's reading.* The call's bytes change, and §14.4 showed that any
   change to them moves the call's SNR reading by about 1 dB and the first rung with it, by up to
   5 % at WGN +25 and +30. So line 2 at WGN +20, +25 and +30 is judged on the pooled ratio over
   three callsign pairs (W4ODA/KK4XYZ, N4ABC/KD9QRS and a third fixed before the runs), five seeds
   each, and must be ×0.97 or more.
5. *Survival.* `15m-equatorial-flutter-2300` (not in the IONOS grid), three draws: completes in
   all, air ×1.25 of beta.40 or less.
6. *Older stations.* Arm C calls and is called by beta.40 with the switch unset, both ways, two
   draws each: 4 of 4 connect and deliver.
7. *Switch off.* `air_identity` byte for byte against beta.40, and the 500 Hz pilot points equal.
8. *No radiated overlap* in any run.

Lines 6–8 are checked before the grid. A failing line stops the arm; it is explained with a trace
before anything changes. Nothing is merged or released.

### 15.1 Result (2026-12-31): every line passes

The combined build passes all eight lines of §15. The reply frame, the 15-frame rooms and the
layout together deliver ×1.57 of beta.40 at MPG 0 dB and ×1.41 at MPP 0 dB on the lockstep
harness, and no judged point falls under ×0.966.

**What ran.** Arm C is v0.3.0-beta.40 with `bench/combined-beta40.patch` (in
`docs/research/weak-overhead/bench/`) and `AETHER_LAYOUT=d12,reply`; arm B is v0.3.0-beta.40. The
daemons' SHA-256 are 2a675e31… (C) and c9a54644… (B). The trial is the method's (§4): the call at
time 0 from A on odd seeds and from B on even ones, 900 kB queued, bytes the receiver was handed by
600 s of air. Scenario seed 100k gives the method's forward and return seeds (1000k + 1, + 2).
Noise was set once per build and path from the clean-path mean in 300–3300 Hz and held fixed:
both builds measured −14.93 dBFS on every 2300 Hz path (−14.94 on MPM). 2300 Hz: 36 points × 5
seeds an arm, and WGN +20/+25/+30 for two more callsign pairs (N0BNA/N0BNB, fixed before the runs,
and N4ABC/KD9QRS). Half the remaining points ran in a second cloud container with byte-identical
daemons (same SHA-256). Driver `bench/lockstep.py`, judge `bench/judge15.py`; rows in
`/mnt/project-files/weak-signal/combined/rows/`.

**Two faults found and fixed before the counted runs.**

* With the switch on at both ends, no call connected. The acceptance's new bit sat in byte 1, whose
  high bits must be zero for a frame to read as an acceptance, so the caller took it for an answer.
  The bit moved to byte 0 bit 2, which no build reads; a unit test holds the round trip.
* After the 600 s window, when the called station (the slave) aborted, the new build keyed over
  the master in 3 of the first 15 runs (MPG 0, MPP 0, MPG −5). The slave had reset its session and
  read the master's floor headers with the old format, 12-frame rooms and the 3.2 s floor control
  length, so its DISC answer overran the 1.5 s slot the master still granted. A station that left
  a session with the reply frame now keeps reading and answering in that session's terms until its
  leave is over (`left_long`). Those 15 runs were rerun on the fixed build: 0 overlaps. Window
  bytes were unchanged in the two draws checked by hand; seeds 1 and 3 of MPG 0 moved by run-to-run
  harness variation (26,356 → 28,834 and 35,283 → 26,847 B). The rerun rows replace the first ones.

**Line by line.**

1. Weak gain: MPG 0 dB 2,883 against 1,836 B/min, ×1.570; MPP 0 dB 2,060 against 1,460, ×1.411.
   Pass.
2. No loss, receiver view, where beta.40 is 1,000 B/min or more: lowest MPP +20 ×0.975, MPG +20
   ×0.985, MPM +20 ×0.986, MPM +30 ×0.988. Pass. Under 1,000 B/min (reported only): MPM −5 ×0.949
   (916 against 965), MPP −10 ×1.004, MPG −10 ×1.114, MPM −10 ×1.114, WGN −10 and −5 ×1.032.
3. Same-radio view, C's curve read at beta.40's `x_same`: lowest MPM +20 ×0.966, MPP +20 ×0.975,
   MPG +20 ×0.986. At +30 dB beta.40's `x_same` lies 0.04–0.14 dB past C's last point; the last
   segment extended gives MPG ×1.014, MPP ×1.020, WGN ×1.029. Pass.
4. WGN pooled over three callsign pairs (15 trials an arm): +20 ×1.028, +25 ×1.028, +30 ×1.029.
   Pass. By pair the ratios lie between ×1.021 and ×1.032.
5. Flutter `15m-equatorial-flutter-2300`, 3 draws: 3 of 3 complete; air 56.5, 76.3 and 55.5 s
   against beta.40's 56.4, 76.3 and 55.5 s (×1.00). Pass.
6. Older stations: C calling beta.40 and beta.40 calling C, `40m-winlink-exchange-2300` and
   `40m-good-throughput-2300`, two draws each: 8 of 8 connect and deliver, 0 overlaps. Pass.
7. Switch off: `air_identity` byte for byte against beta.40 (rechecked after each fix). 500 Hz pilot
   points with the switch on, one seed: WGN +30 53,868 B, MPG +10 28,072, MPP 0 8,190, MPP −10
   4,032, each equal to the byte. One 500 Hz clean-path level run (MPG) gave 53,466 B on C against
   53,734 on B; repeated, both builds gave 53,734 (two runs of B, one of C): run-to-run variation.
   Pass.
8. No radiated overlap: 0 in every arm C run on the final build (180 grid runs, 30 callsign-pair
   runs, the checks). Pass.

| Path | −10 | −5 | 0 | +5 | +10 | +15 | +20 | +25 | +30 |
|---|---|---|---|---|---|---|---|---|---|
| WGN | 1.03 | 1.03 | 1.33 | 1.33 | 1.53 | 1.03 | 1.03 | 1.03 | 1.03 |
| MPG | 1.11 | 1.33 | 1.57 | 1.31 | 1.30 | 1.23 | 0.985 | 1.03 | 1.01 |
| MPM | 1.11 | 0.95 | 1.40 | 1.34 | 1.26 | 1.04 | 0.986 | 1.02 | 0.988 |
| MPP | 1.00 | 1.06 | 1.41 | 1.33 | 1.28 | 1.17 | 0.975 | 0.993 | 1.02 |

The ratios of medians, arm C over beta.40, receiver view, at each nominal point; the measured mean
S:N of the two arms agrees within 0.2 dB at every point but MPG −5 (0.64 against 0.10) and MPP 0
(0.41 against 1.36), where the mix of tone and OFDM frames differs. Medians in B/min are in
`judge.txt` beside the rows.

**Found in beta.40.** In about a third of beta.40's runs a leaving slave keyed its DISC 0.45 s
into the master's next transmission (16 points, 1–2 a run, always after the 600 s window). The
slave reads the master's header after its session's reset with the plain format and misreads the
count. The new build's `left_long` reads it correctly, but only in a reply session; with the
switch off the fault remains. It is a separate fix for the release.

Not measured: the real-time bench (paused by the author), the air, and the 500 Hz part, which is
next.

## 16. The 500 Hz part on the same switch (written 2026-12-31 21:30Z, before any build or run)

Facundo folded the 500 Hz speed design (`docs/research/narrow-speed/00-brief.md` §8.5, branch
`claude/project-thread-936ap6`) into this change (14:03Z) and chose to add it after §15's result
(14:12Z). On 21:23Z he chose how its speed line is read while the real-time bench is paused: on
the lockstep harness now, provisionally, and finally on the open bench when he resumes it. His
fold of §8.5 is read as his yes to all three of its items, the rate controller's step included
(brief §5, "the rate controller rule").

**The change.** A fourth word, `narrow`, in `AETHER_LAYOUT`, offered in the call and the acceptance
as `reply` is; used at 500 Hz only when both stations offer it:

1. transmissions of up to 12 data frames at 500 Hz (`FAST_ROOMS`), where today's are 6;
2. a 500 Hz dense layout (ADR-0164's on the 12 carriers: 3 pilots a symbol, one full pilot
   symbol; 11 modes, QPSK 1/2 to 256-QAM 7/8), used only while the receiver's Doppler reading
   is 3 Hz or less (§13's switch), named by the session as §14's layout is;
3. the rate controller at 500 Hz may try the best-valued OFDM rung above the tone floor, not only
   the next rung, and reads a tone frame's S:N as a lower bound.

The 2300 Hz air is untouched by `narrow`. Arm D is §15's arm C with `d12,reply,narrow`; arm B is
beta.40, which is byte-identical to arm C at 500 Hz (§15.1 line 7).

**Lines.** The brief's P1 to P6, made exact for the harness. Paired by seed; a narrow miss goes to
Facundo with its trace.

- **P1, provisional.** The lockstep trial of §15 at 500 Hz, WGN +30, MPG +10 and MPP 0, five seeds,
  noise from each build's 500 Hz clean-path level held fixed: arm D's median is at least 10,074,
  3,838 and 1,375 B/min (×1.10 of VARA 500's pilot rows), measured S:N reported beside. Final only
  on the open bench.
- **P2, weak end.** MPP −10 at 500 Hz (the trial, five seeds) and the 500 Hz scenarios at or below
  0 dB: `40m-drifting-rig-500`, `40m-wle-p2p-500`, `80m-asymmetric-500`, `80m-capture-skips-500`,
  `80m-floor-top-start-500`, `80m-local-rfi-ladder-500`, `80m-varac-keyed-weak-file-500`,
  `80m-weak-500`, `80m-weak-both-ways-ladder-500`, three draws an arm. No median rate under ×0.97 of
  beta.40, no median air time over ×1.03, no scenario passing fewer draws. The two real-time
  scenarios at or below 0 dB are left out (wall-clock runs).
- **P3, survival.** `80m-flutter-500`, `80m-nvis-disturbed-500`, `80m-nvis-evening-500`,
  `80m-agc-carrier-outside-500`, `80m-trimode-client-vanishes-500`, three draws: every draw
  completes, median air ×1.25 of beta.40 or less.
- **P4, compatibility.** Arm D calling beta.40 and called by it on every non-real-time 500 Hz
  scenario, one draw each way: every one passes.
- **P5, bandwidth.** `tools/make_occupancy.py`'s measure of every new 500 Hz rung: 26 dB width at
  most 709 Hz, 99 % width at most today's widest 500 Hz OFDM rung's.
- **P6, model gate.** Met by the brief's screen (§8.1: ×1.10 to ×1.25 at the three points; flutter
  kept on LONG by the switch).
- **P7, 2300 Hz unchanged.** Arm D at 2300 Hz on §15's deciding points (MPG 0, MPP 0, WGN +30, five
  seeds): medians within ±3 % of arm C's, and `air_identity` with the switch off byte for byte
  against beta.40.
- **P8, no radiated overlap** in any arm D run.

Nothing is merged or released.

### 16.1 Result (2027-01-01): P1 at WGN +30, P4, P7 and P8 pass; P2, P3 and P5 miss by their letter

The 500 Hz part nearly doubles beta.40 on a clean strong path and gains a third to two fifths on
fading paths, but on the harness it costs on the weak end. WGN +30 passes P1; MPG +10 is 7 %
short of it and MPP 0 35 % short. One weak VarAC scenario fails P2. The longer transmissions
make OFDM rung 5 look better than the tone floor to the rate controller, and on that path rung 5
decodes about a third of its frames.

**What ran.** Arm D is beta.40 with `combined-beta40.patch` (this change in it) and
`AETHER_LAYOUT=d12,reply,narrow,jump`; arm B is beta.40. As built:

* `narrow` offers `CAP_FAST` on the 500 Hz air (12-frame transmissions, the fast control-frame
  format) and keeps a left session's fast format until the leave is over (`left_fast`);
* `jump`: from a floor rung the rate controller tries the usable OFDM rung above valued highest
  by its estimate (`RateController::with_floor_jump`). The first build valued it by its loss-free
  figure and tried 64-QAM ⅚ first; 24 frames, none decoded;
* with `d12` too, 500 Hz rungs 5–14 get grid twins on `NARROW_GRID` (ADR-0164's pattern on the
  12 carriers, full pilot symbols 0 and 16; 3 pilots a symbol against LONG's 4; ×1.20 bytes a
  frame, 137 to 165 B at rung 14), named by their own 16-chip sequences (correlation bound 0.5:
  forty such sequences cannot meet 0.45) that a receiver looks for only once its station asked
  for the grid; and two rungs above the ladder that only the grid has, 15 and 16 (256-QAM ¾
  and ⅞, 199 and 233 B), empty until the grid is asked for, their AWGN points estimated (the
  2 300 Hz dense ones less 5.2 dB). The rules check reads rungs 15 and 16 as rung 14's spectrum
  until they are measured (P5 below). The §13 Doppler switch decides the grid at 500 Hz as at
  2 300 Hz.

Found and fixed on the way: a slave aborting a 500 Hz fast session keyed its DISC over the
master (beta.40's fault, fixed on master as beta.42 by its own thread); the capabilities answer
indexed the 500 Hz threshold table past its 15 entries and crashed both daemons as a host
program attached; and the harness writes `max_mode = 14` for a 500 Hz station, which kept rungs
15 and 16 off until the driver set 16 (`bench/lockstep.py --max-mode`).

**P1, provisional** (lockstep trial, 5 seeds, cap 16; beta.40's rows the same trial):

| Point | Arm D | beta.40 | Ratio | Line | S:N measured D / B |
|---|---|---|---|---|---|
| WGN +30 | 10,408 | 5,387 | ×1.93 | 10,074: pass | 29.95 / 30.0 |
| MPG +10 | 3,574 | 2,526 | ×1.41 | 3,838: 7 % short | 10.5 / 10.7 |
| MPP 0 | 889 | 801 | ×1.11 | 1,375: 35 % short | 1.3 / 5.2 |

The steps one at a time, same points: 12-frame transmissions alone MPP 0 746 (×0.93); with the
floor step 771 (×0.96), MPG +10 2,950 (×1.17), WGN +30 6,271 (×1.16); with the twins 837, 3,365,
7,548; with rungs 15 and 16 as above.

**P2, weak end.** MPP −10: 404 against 405 B/min (×1.00). Scenarios, 3 draws an arm (median air
D / B, s): `40m-drifting-rig` 387/385, `40m-wle-p2p` 154/178, `80m-asymmetric` 258/268,
`80m-capture-skips` 325/314 (×1.04), `80m-floor-top-start` 331/304 (×1.09),
`80m-local-rfi-ladder` 319/338, `80m-weak` 160/159, `80m-weak-both-ways-ladder` 342/348; message
rates where measured equal or higher. `80m-varac-keyed-weak-file-500`: 1 of 3 draws pass (beta.40
3 of 3). Taken apart on that scenario: 12-frame transmissions alone 3 of 3 but 287–295 s of its
300 s for the 3,000 B message (beta.40 247–258 s); adding `d12` (with or without `jump`, with or
without twins on rungs 5 and 6) 1 of 3. In every variant the sender puts 18–32 frames at OFDM
rung 5, of which about a third decode, where beta.40 stays on the tone floor. The longer
transmissions raise an OFDM rung's value per exchange in C1's prior; the harness's weak paths do
not bear it out. Fails: one scenario short, two air times over ×1.03.

**P3, survival.** Air D / B: flutter 241/277, NVIS disturbed 264/264, NVIS evening 334/370, AGC
carrier outside 384/333 (×1.15), Trimode client vanishes 791/568 (D completed 3 of 3, beta.40
1 of 3). No overlap. `80m-agc-carrier-outside-500` misses its 300 s budget in 1 of 3 draws on
both builds (its known edge); by its letter the line fails there.

**P4.** Every non-real-time 500 Hz scenario (37), arm D calling beta.40 and beta.40 calling arm
D: 37 of 37 pass each way.

**P5.** Measured as `tools/make_occupancy.py` does, 8 frames a rung: the 26 dB width of every grid
rung is 697 Hz (limit 709, today's rungs the same 697): pass. The 99 % width is 498–510 Hz on the
grid against 486–492 Hz on the long layout: the line asks for no wider, and it misses by up to
18 Hz.

**P6** was met by the brief's screen. **P7.** Every 2 300 Hz session of `air_identity` is byte for
byte the same with and without `narrow,jump`; the three 500 Hz sessions differ, as they should.
**P8.** 160 arm D runs, 0 radiated overlaps.

Not measured: the real-time bench (P1's final reading), the air, and a fix for P2. The candidate
is the rate controller's: a try of an OFDM rung from the floor sized by today's room, or a prior
for OFDM at the weak end that the harness's paths bear out. That is the rate controller rule's
territory and Facundo's call.

### 16.2 The weak-end fix (written 2027-01-01 02:00Z, before its runs)

Facundo chose to try a rate controller fix for P2 (01:54Z) and accepted P5's 99 % width (498–510
Hz against 486–492; the 26 dB width is unchanged at 697 Hz). The fix: while the controller's
choice is a floor rung, an OFDM rung is priced with at most 6 data frames a transmission
(today's 500 Hz room, `RateController::with_floor_room`), in a 500 Hz session of two stations
that offer `narrow`; once on an OFDM rung the 12-frame room prices it as before. The word
`room12` turns the fix off, for the comparison. Judged on the lines already written: P2 whole
(MPP −10 and the nine scenarios, 3 draws), P1's three points, P3 whole; P4 stands (no wire
change); P7 and P8 as before. Arm D2 is `d12,reply,narrow,jump` on the fixed build.

### 16.3 Result of the weak-end fix (2027-01-01)

With the fix the 500 Hz part passes P2's completion test and keeps its gains; two air-time
readings stay over P2's ×1.03.

* **P2.** Every draw of the nine weak scenarios passes (3 of 3 each; the VarAC file was 1 of 3,
  its 3,000 B message now 252–283 s of its 300 s). MPP −10: 404 B/min (beta.40 405). Median air D2
  / beta.40: VarAC file 511/448 (×1.14, the reply of 1,500 B slower), floor-top start 328/304
  (×1.08, message rate equal at 84.6 bit/s), capture skips ×1.03, the other six ×0.89–1.01.
  Message rates where measured equal or higher. No overlap.
* **P1.** WGN +30 10,408 B/min (×1.93, passes 10,074), MPG +10 3,365 (×1.33; 3,574 without the
  fix), MPP 0 889 (×1.11, unchanged).
* **P3.** Flutter 245/277 s, NVIS disturbed 264/264, NVIS evening 299/370, all 3 of 3. Trimode
  client 1 of 3 on both builds. `80m-agc-carrier-outside-500` over ten draws: 9 of 10 on each
  build.
* **P4–P8** as §16.1 (no wire change since); P5's 99 % width accepted by Facundo.
