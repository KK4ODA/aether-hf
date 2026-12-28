# Baseline: v0.3.0-beta.32 at ARSFI's weak point

Measured 2026-12-28 for the three weak-signal studies ([00-method.md](00-method.md) §3.1). The
baseline meets ARSFI's 1,500 B/min on both channels at the A2 point: **MPG 1,945 B/min, MPP 1,648
B/min**, 20 of 20 trials delivered on each.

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

## Files

* `/mnt/project-files/weak-signal/baseline-beta32/`: `results.csv` (the harness's rows),
  `trials.csv` (this page's numbers per trial, from
  [scratch/read_baseline.py](scratch/read_baseline.py)), and `runs-sidecars.tar.gz`: every
  trial's folder with both stations' session sidecars, `channel.json`, `result.json` and logs.
  The passing runs' audio was not kept.
