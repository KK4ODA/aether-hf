# Baseline: v0.3.0-beta.32 at ARSFI's weak point

Measured 2026-12-28 for the three weak-signal studies ([00-method.md](00-method.md) §3.1). On the
harness at the operating point the method defines: **MPG 1,945 B/min, MPP 1,648 B/min**, 20 of 20
trials delivered on each. These are the studies' reference for paired ratios. They are not a claim
about ARSFI's 1,500 B/min: the real-time bench gives lower figures for the same modem (see
*Against the real-time bench* below).

## Set-up

* Daemon: v0.3.0-beta.32 (commit d158bd33), built from its tag in this container, SHA-256
  `c5192a00f5eecf5b4b88aa17e90a35f00d2f78ca94b57c3781817a0f94966053`.
* `python bench/arsfi/link_weak.py --seeds 20 --jobs 3 --reference ofdm --back ofdm` from the
  same tree: 32,000 incompressible bytes, a call, the bytes, a disconnect, each direction's noise
  set against the OFDM frames as A2 calibrates them (method §3.2). Seeds 400, 1400, ..., 19400 on
  MPG and 401, ..., 19401 on MPP.
* Goodput is ARSFI's: the bytes over the minutes from the call to the last byte delivered.

## Results

| | MPG | MPP |
|---|---:|---:|
| Trials delivered | 20 of 20 | 20 of 20 |
| Aggregate goodput, B/min | 1,945 | 1,648 |
| Per-trial goodput, B/min (min, median, max) | 1,678, 1,948, 2,265 | 1,210, 1,648, 1,947 |
| Median time to deliver, s | 986 | 1,165 |
| Data transmissions a trial (median) | 62.5 | 75.5 |
| Data frames a transmission (median) | 12 | 11 |
| Exchange, s (median of trial medians) | 17.5 | 15.7 |
| Radiated overlaps | 0 | 0 |
| S:N measured in the trial, data way (min, median, max), dB | 0.26, 1.18, 2.44 | 0.38, 0.99, 5.00 |
| S:N measured in the trial, answer way, dB | 3.94, 5.51, 6.29 | 5.06, 5.34, 5.59 |

The in-trial S:N is the channel's reading of the mean square over the whole trial. It is not
A2's check (A2 calibrates with the noise off, before scoring; bench/arsfi/weak/RESULTS.md). The
answer way reads about 5 dB higher because the answers are tone frames, sent 5.5 dB above the
OFDM mean.

Rung use, as a share of the data frames sent, and the share of sent frames the receiver filed
(detected) and decoded, each copy counted:

| Rung | MPG sent | filed | decoded | MPP sent | filed | decoded |
|---:|---:|---:|---:|---:|---:|---:|
| 5 (tone100-153) | 0.8 % | 101 % | 98 % | 1.8 % | 100 % | 100 % |
| 7 (BPSK 1/3) | 5.7 % | 96 % | 78 % | 7.3 % | 92 % | 76 % |
| 8 (BPSK 1/2) | 12.2 % | 95 % | 58 % | 14.6 % | 93 % | 45 % |
| 9 (QPSK 1/3) | 18.9 % | 95 % | 50 % | 19.0 % | 92 % | 37 % |
| 10 (QPSK 1/2) | 33.3 % | 94 % | 17 % | 33.5 % | 93 % | 7 % |
| 11 (QPSK 2/3) | 19.2 % | 95 % | 4 % | 17.8 % | 92 % | 0.3 % |
| 12 (8PSK 1/2) | 7.3 % | 94 % | 2 % | 4.5 % | 93 % | 0 % |
| 14 and up | 2.0 % | 97 % | 0 % | 0.7 % | 92 % | 0 % |

Rungs 9 to 11 carry 71 % of MPG's data frames and 70 % of MPP's. At rungs 10 to 12 a copy alone
seldom decodes; the blocks get through by combining copies (HARQ). Rungs 0 to 4 carry under 1 %.

Compared with beta.25 at the same point (rate review 6, 20 draws on other seeds): MPG 1,945
against 1,945, MPP 1,648 against 1,649.

## Against the real-time bench

The cable bench (bench/ab/ARSFI-COMPARISON.md, AriFacuPC, Winlink Express 1.8.6.0 driving the
v0.3.0-beta.26 daemon over virtual cables) gives lower weak-point figures. Read from its committed
results and method, not rerun:

| | Harness, this page | Bench, level-run rule (5 trials) | Bench, per-point rule |
|---|---:|---:|---:|
| MPG, B/min | 1,945 | 1,573 (trials 1,305 to 2,137) | about 1,338, 3 of 5 trials |
| MPP, B/min | 1,648 | 1,489 (trials 1,236 to 1,735) | not run |
| Data-way S:N measured in the trial, dB | MPG 0.26 to 2.44, MPP 0.38 to 5.00 | MPG 0.32 to 2.82, MPP 0.32 to 1.11 | 0 by construction |

Two differences, one explained and one not:

* **The noise reference explains the per-point figure.** The harness, like the bench's first
  rule, sets the noise against the sender's OFDM level measured on a clean path (A2's noise-off
  calibration). The bench's amendment of 2026-12-27 04:15Z, applied to Aether in the rerun, sets
  it so that the data frames' mean square measured in a trial at the point reads 0 dB. In these
  trials that mean reads 1.2 dB (MPG) and 1.0 dB (MPP) above the OFDM reference, because tone
  frames go out 5.5 dB louder. So the per-point rule runs Aether about 1 dB harder than this
  baseline. One decibel is a steep step here: beta.24 on the harness at -1.5 dB gave MPG
  1,108 to 1,791 B/min.
* **The rest of the gap is unexplained.** Under the first rule both setups ran at about the same
  measured S:N, yet four of five bench MPG trials fall under the harness's slowest of 20, and
  four of five MPP trials under its median. The version is ruled out: no link, PHY or host-port
  commit lies between beta.25 and beta.32, and beta.25 on this harness gave 1,945 and 1,649 B/min
  (rate review 6). Not checked: what Winlink Express's B2F handshake and reply times add over the
  harness's host stand-in, and what the real-time chain (virtual cables, the PC's timing) costs.

Which noise reference the weak-signal goal uses is a method decision, not settled here. The
three studies compare candidates with this baseline as paired ratios at one operating point, so
their verdicts hold either way; absolute figures wait for that decision.

## Second baseline at the per-point reference (registered before its run)

Written 2026-12-28 16:00Z, before the run, at the coordinator's request, so the studies can be
read at both references.

* **Target.** The bench's per-point rule carried onto the harness: per channel, the noise in both
  directions is raised by the data way's in-trial S:N measured at the first rule's 0 dB, so that
  the data frames' mean square reads 0 dB. One pass, no iteration, as the bench does.
* **Offset.** The median over this page's 20 trials of the data way's measured S:N
  (`channel.json` `ionos.a_to_b.snr_db`): MPG 1.18 dB, MPP 0.99 dB. The bench takes one
  calibration trial; one trial here would have read 2.33 dB (MPG, seed 400) or 0.63 dB (MPP,
  seed 401) out of a spread of 0.26 to 5.00 dB, so the median is used and the spread is said.
* **Run.** The same daemon and seeds: `link_weak.py --seeds 20 --jobs 3 --reference ofdm --back
  ofdm --snr -1.18 --only MPG`, and `--snr -0.99 --only MPP`.
* **Check.** Report the new trials' median data-way S:N per channel. More noise sends more tone
  frames, which are louder, so the median is expected above 0 dB; it is reported as measured,
  not tuned again.
* **Read.** Goodput and rung use as above, and each study's paired ratios at both references.

## Files

* `/mnt/project-files/weak-signal/baseline-beta32/`: `results.csv` (the harness's rows),
  `trials.csv` (this page's numbers per trial, from
  [scratch/read_baseline.py](scratch/read_baseline.py)), and `runs-sidecars.tar.gz`: every
  trial's folder with both stations' session sidecars, `channel.json`, `result.json` and logs.
  The passing runs' audio was not kept.

### Results at the per-point reference (2026-12-28)

Run by a helper session as registered above, one pass, the same daemon (SHA-256 c5192a00…66053).
Files: `/mnt/project-files/weak-signal/baseline-beta32-pp/`.

| | MPG (-1.18 dB) | MPP (-0.99 dB) |
|---|---:|---:|
| Delivered | 20 of 20 | 20 of 20 |
| Goodput, aggregate | 1,362 B/min | 1,240 B/min |
| Per-trial median | 1,301 B/min | 1,256 B/min |
| Median trial | 1,476 s | 1,529 s |
| Data-way S:N in trial, median (range) | 2.15 dB (-0.32 to 3.70) | 2.55 dB (0.14 to 4.41) |
| Frames a transmission, median | 10.5 | 6.5 |
| Data frames at rungs 7 and 8 | 30 % | 33 % |
| Data frames at tone rung 5 | 6 % | 18 % |

Both channels fall under 1,500 B/min at this reference; at A2 both were over it (1,945 and
1,648). The harness's MPG figure, 1,362, is within 2 % of the real-time bench's per-point
provisional 1,338 (3 of 5 trials), so the noise reference explains the MPG gap. No per-point MPP
bench run exists to compare.

The in-trial median S:N did not come out near 0 dB. It rose by about 1 dB over the A2 run while
the noise rose by 1 dB. With more noise the link sends more tone frames (5.5 dB louder than OFDM),
and those raise the data way's mean square. So a fixed offset taken from one run does not hold
the in-trial reading at 0 dB: the per-point rule and the link's choice of rungs move together.
Which reference defines 0 dB for the weak-signal goal is the author's decision.
