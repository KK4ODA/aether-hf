# Rate review 5: harness results

*2026-12-22. Daemon `eccaaac` (0.3.0-beta.22) against three prototypes, ten paired draws of the
seven typical scenarios of `00-brief.md` §4, all on this container at four runs at a time.
Medians of the largest transfer's time; the paired ratio is the median over draws of candidate
over base. No run had a radiated overlap; every run passed.*

## The harness's fading paths are kinder than the field's

The base arm's own first copies on the two strong mail scenarios, against the five field
sessions, at the reading C1 held when it sent them (`scratch/calib3.py`, `scratch/cmpcal.py`):

| rung | harness: reading, decoded alone | field: reading, decoded alone |
|---|---|---|
| 11 | 8.7 dB, 0.91 (164 frames) | 8.6 dB, 0.77 (108) |
| 12 | 9.0 dB, 0.91 (165) | 10.4 dB, 0.79 (99) |
| 14 | 10.3 dB, 0.83 (874) | 10.6 dB, 0.56 (57) |

At the same reading ITU Moderate and Good on the harness decode about 3 dB better than the
K2MO and KK4ODA-1 paths did. On the harness rung 14 delivers more than rung 12 (242 against 197
bytes a frame sent); on the field they were level (163 against 171). The harness cannot show loss
(c), and a guess fitted to the field is too cautious there.

## Candidates

| scenario | base | F | G | H |
|---|---|---|---|---|
| 40m-strong-moderate-mail (21 kB) | 127.5 s | 169.0 (×1.32) | 127.5 (×1.00) | 127.5 (×1.00) |
| 40m-strong-good-mail (21 kB) | 134.0 | 173.0 (×1.22) | 134.0 (×1.00) | 134.0 (×1.00) |
| 30m-weak-qsb-reply (300 B) | 41.5 | 26.0 (×0.76) | 36.0 (×1.00) | 28.5 (×0.85) |
| 80m-steady-mail (AWGN) | 163.0 | 188.0 (×1.15) | 163.0 | 163.0 |
| 20m-dx-moderate (2 kB) | 19.5 | 27.0 (×1.57) | 19.5 | 19.5, one draw 28 to 76 s |
| 40m-winlink-exchange | 16.0 | 18.0 (×1.17) | 16.0 | 16.0 |
| 80m-weak-wide-test (file bit/s) | 167 | 168 | 165 | 167 |

* **F**, the four channels' mean read 1 dB over the reading on every 2300 Hz rung, offset floor
  −8 dB: fails K1 and K3.
* **G**, the same on the tone rungs only: changes nothing measurable (the harness's weak path
  loses its time at OFDM rung 7 on the fades' peaks, not at rung 5).
* **H**, the same on every rung whose AWGN 10 % point is under 0 dB (rungs 0 to 9;
  `scratch/candidate-h.patch`): the weak reply's mean 40.2 to 31.9 s, every other median
  unchanged, and one draw of `20m-dx-moderate-2300` (variant 1) 28 to 76 s for its 2 kB reply,
  repeated exactly on two reruns of each build: the reply's sender opened at rung 4 and climbed
  through the tone rungs, where the base opened at 9.

## Verdict

No candidate passes. F fails on the harness for the reason above; H helps loss (b) and costs one
mid-SNR draw in ten, from the jump in the guess between rungs 9 and 10. Loss (c) needs a harness
path that decodes as the field did at its readings before any candidate can be judged on it.
