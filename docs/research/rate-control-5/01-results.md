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

## A harness path that fades as the field did (2026-12-22)

The two field sessions behind loss (c) were read again with `tools/mer_reading.py`. On 80 m at
00:31Z the failures came in fades: readings of 10 to 14 dB with stretches at 2 to 4 dB lasting 30
to 90 s, in which nearly every frame failed. On 40 m at 22:52Z K2MO's data carriers met 5.5 to
7 dB more error than its pilots did (rung 12 6.9 dB, rung 14 5.5, the BPSK control frames 7.3);
the reverse direction and the 80 m session show 1.3 to 2.3 dB, and the model's Moderate and Poor
paths 0.8 to 1.5. That impairment touches the data alone, and no harness path has it. It is not
modelled here.

Two paths were built from the 80 m sessions (`bench/scenarios/rate5/`):

* `80m-strong-deep-fades-mail-2300`: ITU Moderate, 10 and 12 dB, fades of 8 to 10 dB lasting 30
  to 90 s, a 21 kB reply. Ten paired draws, reply time: base 175.5 s, F ×1.116, H and R
  unchanged, S (a measured rung judged by its own frames alone, no prior) ×1.104.
* `80m-strong-qsb-mail-2300`: the same with dips of 5 to 9 dB lasting 4 to 12 s every 10 to 25 s,
  as at 23:57Z, where frames that failed read about 4 dB under those that decoded. Its first
  copies decode as the field's did at the same rungs:

| rung | quick-fade path, first copies decoded | field, first copies decoded |
|---|---|---|
| 11 | 0.79 of 609 | 0.77 |
| 12 | 0.78 of 153 | 0.79 |
| 14 | 0.60 of 360 | 0.56 |

On it, with ten paired draws of the 21 kB reply:

| arm | median | paired ratio | range |
|---|---|---|---|
| base (C1 as built) | 186.0 s | ×1.000 | |
| every station pinned at rung 11 | 195.5 | ×1.056 | 0.98 to 1.25 |
| pinned at rung 12 | 186.0 | ×0.999 | 0.90 to 1.15 |
| pinned at rung 14 | 159.0 | ×0.871 | 0.78 to 1.00 |
| F | 206.0 | ×1.098 | 0.98 to 1.38 |
| H | 186.0 | ×1.000 | |
| R | 186.0 | ×1.000 | 1.00 to 1.01 |

R (`scratch/candidate-r.patch`) is the anti-swing rule: after a step down, no rung above is chosen
again until a fresh try of it, so a rung measured only before a fade does not pull the choice back
up. It changed no session's course on these two paths or on the seven typical ones (80 runs, every
median the base's).

No run of any arm had a radiated overlap.

## Verdict on loss (c)

On the path that decodes as the field did, rung 14 at 60 % of first copies is the best rung, 13 %
faster than the controller and 15 % faster than rung 12. A failed copy at rung 14 is not lost: it
combines with the next, and 291 bytes a frame against 217 pays for the extra copies. The climb to
14 is right. What costs the controller time is the time it spends at rungs 11 and 12 after each
dip (609 and 153 first copies against 360 at 14). Every candidate so far that makes the guess more
cautious moves the wrong way on this path.

## Candidates for the climb back (2026-12-22)

On the quick-fade path the base's ten draws split in two. In six the slave settles at rung 14 and
the reply takes 150 to 182 s, within 3 to 9 % of rung 14 held throughout. In four (seeds 12205,
14205, 6205, 9205) it sits at rung 11 for the whole reply, 190 to 209 s against 150 to 176 s held
at 14. The trace of seed 14205 shows why: failures in the dips push the OFDM family's learned
offset to 5 to 7 dB, the guess for rung 12 then falls to 1 to 65 %, and two frames of that guess
outweigh a try's three frames at the 78 % rung 12 really decodes.

Five candidates, each ten paired draws of the 21 kB reply (`scratch/candidate-*.patch`):

| candidate | quick fades | slow fades |
|---|---|---|
| U1: a lost try does not double the wait before the next | ×1.000 | ×1.000 |
| U2: a rung's account forgets at half-life 6 frames, not 12 | ×1.008 | ×1.105 |
| W: on 2300 Hz no guess under the four channels' mean read 1 dB over | ×1.000 | ×1.000 |
| S: a rung measured by two frames or more is judged by them alone | ×0.995 (0.79 to 1.10) | ×1.104 |
| X: the family offset capped at +3 dB | ×0.992 (0.91 to 1.01) | ×1.000 (0.86 to 1.20) |

S freed two of the four stuck draws and lost time on two others. X freed two (by 9 and 5 %) and
left two stuck. None clears the bar the brief set for a change, so none went on to the seven
everyday paths.

## Verdict of review 5

No change to the controller.

* Loss (c), the climb to rung 14, is right on a path that decodes as the field did: rung 14 held
  throughout is 13 % faster than the controller, and rung 12 is no faster than it. The real loss
  is draws that stay at rung 11 after fades. The candidates aimed at it gain at most 1 % in the
  median.
* Loss (b), the weak opening at rung 5: H shortens the weak reply's mean from 40.2 to 31.9 s and
  makes one mid-strength 20 m draw in ten 2.7 times slower. Not shipped.
* The 40 m session at 22:52Z showed K2MO's data carriers 5.5 to 7 dB worse than his pilots. That
  is an impairment of the signal itself, outside the controller, and no harness path has it. It
  is the next thing to read in new sessions.

## A threshold learned for each rung (2026-12-22, Facundo's question)

Candidate P (`scratch/candidate-p.patch`) keeps the family's offset and adds one for each rung.
A rung's own offset starts at its family's the first time the rung is sent at. After that it moves
by `gain × (p − decoded)` on that rung's own frames alone, and the rung's prior reads it. A rung
never sent at still reads the family's. The family's offset is updated as before, from the AWGN
curve at its own value.

| path | draws | base | P | paired median | P better / worse |
|---|---|---|---|---|---|
| quick fades | 20 | mean 178.9 s | mean 170.8 s | ×0.987 | 10 / 4 |
| slow fades | 20 | mean 177.5 s | mean 176.9 s | ×1.006 | 6 / 8 |

The seven everyday paths, ten draws each: nothing slower. 40 m strong mail on the Good path was
×0.983, 20 m DX file rate 922 to 952 bit/s, and the rest exactly the base. No run had a radiated
overlap. On the quick-fade path P freed the stuck draws 12205 (190 to 169 s), 9205 (209 to
168 s) and 5205 (198 to 181 s); 14205 and 6205 stayed at rung 11.

P is the first candidate of this review with a gain on the field-matched path and no loss
elsewhere: 4.5 % in the mean on quick fades, nothing measurable on slow fades or the everyday
paths.

## Built as ADR-0163 (2026-12-22, Facundo's go)

P is in the model and the port. Two more checks were made before the merge, both paired against
`eccaaac`. On the 500 Hz air (eight scenarios, four draws) the mean air was equal (300.3 and
300.2 s), with no overlap. The hostile 2300 Hz set (seven scenarios, three draws) passed 21 of 21
on both builds, total air 3795.6 and 3794.7 s. The VARA-class QRM median rose 11 % and the RTTY
contest's 20 %, inside the survival bound of 25 %. ADR-0163 §4 has the numbers.
