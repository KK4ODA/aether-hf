# Aether FM: the waveform on the model (Gate 3, ADR-0116)

| | |
|---|---|
| Status | A (SC-FDE) passes W1 to W5 against B as registered. The floor C is not added. Three numerology rules miss or cannot be read as written; each goes to the author with its numbers. Judged 2026-12-12 |
| Date | 2026-12-12 |
| Model | `model/aether_model/fm/{coding,waveform,profiles}.py`, on the FM channel model with Gate 2's fitted profiles (`scratch/gate2/fit-A7..D7.json`) |
| Bench | `tools/fm_waveform_bench.py grid`, judged by `tools/fm_waveform_judge.py` |
| Results | `bench/baselines/fm_waveform_static-drive.csv`, `fm_waveform_static.csv.gz`, `fm_waveform_fading_*.csv`, `fm_waveform_block.csv`, `fm_waveform_rate.csv` (gunzip the static grid before judging; the judge finds each `-drive.csv` beside its grid) |

## The verdict

A is chosen. Through every profile and recorded radio, static, A delivers 1.39 to 2.02 times
what B as registered delivers at every CNR from 9 to 30 dB (W1). Its peak MER through the
recorded radios is 13.8 dB on the median radio against B's 9.9 (W2). Its drive window is at
least B's on every profile and recorded radio (W3), with one exception on a synthetic case. On
fading its lowest rung reaches 10 % block error at or below B's CNR on all four conditions (W4).
At 8 dB CNR its lowest rung delivers 281 bit/s against B's 160 (W5).

Most of A's lead over B is B's numerology. An OFDM with 10 Hz carriers (B′, run beside B and not
registered) comes within 3 % of A's envelope on the voice profiles and 4 % ahead on the flat
port. What stays with A is the peak: 2.7 dB more MER through the radios' limiters than B′.

The FSK floor C is not added: on 13.5 Hz Rayleigh its lowest rung needs 14.9 dB, A's 7.5 dB.

Three numerology rules do not give an answer as written. The symbol-rate rule picks no rate:
no recorded radio's −3 dB band holds 2 000 Bd or the 1 600 Bd fallback with 50 Hz to spare.
Block length 512 loses more than 0.5 dB to 256 on two rungs, yet delivers 5 to 14 % more at every
CNR. The ladder's top, under the recorded radios' 90th percentile peak MER (14.4 dB), is 16-QAM
3/4, because that ceiling is the mountain station's audio path, not the radios.

## The bench

`grid` sends, for each family, link and modulation, codewords of every rung at five drives
around the best one, at CNR from 3 to 33 dB in 1.5 dB steps, and counts the codewords decoded.
A drive scan (`-drive.csv`) at four CNRs finds the best drive first. The links are:

- the three ADR-0115 profiles: wide voice, narrow voice and the flat port;
- the four recorded directions as Gate 2 fitted them, with each station's sound-card noise
  (*as recorded*);
- the same four without the card noise (`/radio`, *radios alone*), since Gate 2 found that the
  12 dB ceiling of the recordings is the mountain station's audio path.

The families:

- **A:** SC-FDE, 2 000 Bd, roll-off 0.2, centred at 1 650 Hz, blocks of 512 symbols with a
  32-symbol guard, MMSE frequency-domain equaliser.
- **B:** CP-OFDM as ADR-0116 §3.2 registered it, 40 Hz carriers, a 16 ms cyclic prefix.
- **B′:** CP-OFDM with 10 Hz carriers. Not registered; run to see how much of the gap is B's
  numerology.
- **C:** 4-FSK, the constant-envelope floor of §3.3, on the fading runs.

Every family has the same LDPC code (the NR base graphs, as HF), the same receiver effort (one
channel estimate a block from known symbols, the same soft demapper) and its own best drive.
The receiver used for every result here is the one with the pilot-aided channel tracking
(`waveform.py`); an earlier run with a block-constant estimate put B at 9.4 to 10.1 dB peak MER
and gave the same verdicts.

## W1 to W5

**W1, delivery.** A's envelope over B's, static, the worst CNR from 9 to 30 dB:

| Link | A / B | at CNR | A / B′ |
|---|---|---|---|
| wide | 1.75 | 21 | 1.03 |
| narrow | 1.76 | 27 | 1.04 |
| flat | 1.39 | 19.5 | 0.96 |
| d710-ftm6000 | 1.97 | 12 | 1.03 |
| ftm6000-d710 | 1.97 | 19.5 | 1.03 |
| ftm6000-ic9700 | 2.02 | 12 | 1.12 |
| ic9700-ftm6000 | 1.97 | 19.5 | 1.03 |
| the four, radios alone | 1.75 to 1.84 | | 1.03 to 1.04 |

W1 asks 0.97 or more: A passes against B everywhere. Against B′ it would miss on the flat port.

**W2, the limiter.** The peak MER over the drive at the top CNR:

| Radio | A | B | B′ |
|---|---|---|---|
| d710-ftm6000 | 13.9 | 10.0 | 10.9 |
| ftm6000-d710 | 14.6 | 9.9 | 11.4 |
| ftm6000-ic9700 | 13.7 | 9.8 | 11.0 |
| ic9700-ftm6000 | 13.7 | 10.1 | 11.3 |
| median, as recorded | 13.8 | 9.9 | 11.1 |
| median, radios alone | 29.3 | 25.1 | 25.6 |

A passes. The 4 dB is the single carrier's lower peak through the transmitters' limiters.

**W3, level tolerance.** The drive span over which the delivery the scan's MER predicts stays
within 10 % of its best, at the scan's top CNR:

| Link | A | B |
|---|---|---|
| wide | 10.5 | 6.0 |
| narrow | 10.5 | 3.0 |
| flat | 7.5 | 1.5 |
| d710-ftm6000 | 7.5 | 7.5 |
| ftm6000-d710 | 19.5 | 7.5 |
| ftm6000-ic9700 | 7.5 | 7.5 |
| ic9700-ftm6000 | 33.0 | 6.0 |
| d710-ftm6000/radio | 9.0 | 3.0 |
| ftm6000-d710/radio | 7.5 | 3.0 |
| **ftm6000-ic9700/radio** | **1.5** | **7.5** |
| ic9700-ftm6000/radio | 9.0 | 4.5 |

A's window is at least B's on every profile and every radio as recorded. It misses on one
synthetic case, the IC-9700's receive with the card noise taken out. There A's peak MER, 25.4 dB,
fits 256-QAM 5/6 (24.5 dB) at the best drive only, and the next rung down, 256-QAM 3/4, delivers
89.9 % of it, a tenth of a percent under the window's 90 %. The miss is the ladder's step at the top, not the waveform's
tolerance; it goes to the author as a narrow miss.

**W4, mobile.** The CNR at which the lowest rung (π/2-BPSK 1/5; C's 4-FSK 1/5) reaches 10 %
block error, wide profile, ±0 ppm:

| Fading | A | B | C |
|---|---|---|---|
| Rayleigh 13.5 Hz | 7.5 | 7.5 | 14.9 |
| Rayleigh 40 Hz | 9.0 | 13.4 | |
| Rician K 6 dB, 13.5 Hz | 7.4 | 7.4 | |
| Rician K 6 dB, 40 Hz | 6.0 | 6.0 | |

W4 allows A 0.5 dB more than B: A passes, and at 40 Hz Rayleigh it is 4.4 dB better.

**W5, clicks.** The lowest rung's delivery at 8 dB CNR, static: A 281 bit/s against B's 160 on
the wide profile and every radio, 225 against 125 on the narrow profile, 562 against 404 on the
flat port. A passes.

## The floor (§4.3)

C would need to beat A's lowest rung by 2 dB static and on 13.5 Hz Rayleigh. On Rayleigh it
needs 14.9 dB against A's 7.5: 7.4 dB worse. Static, every low rung of A reaches 10 % at the
same CNR point of the grid, the FM threshold, below which nothing decodes; a floor cannot gain
2 dB under a threshold that stops every waveform alike. C
is not added; the floor is A's π/2-BPSK.

## The numerology (§4.4)

**Guard.** 32 symbols (16 ms). At 16 symbols the 16-QAM rungs lost 0.9 dB on ftm6000-ic9700,
the longest recorded response. At 64 nothing gained anywhere. The rule asks for the residual
interference 10 dB under the top rung's need; the bench measured the loss instead, which is
what the residual costs.

**Block length.** On 40 Hz Rayleigh at +200 ppm, the 10 % CNR of each rung, 512 against 256:

| Rung | 512 | 256 | 512 loses |
|---|---|---|---|
| π/2-BPSK 1/2 | 10.8 | 10.5 | 0.3 |
| QPSK 1/3 | 10.8 | 10.2 | 0.6 |
| QPSK 2/3 | 12.5 | 12.0 | 0.5 |
| 16-QAM 3/4 | 15.9 | 14.9 | 0.9 |
| the other eight | | | −0.2 to +0.1 |

Two rungs lose more than 0.5 dB, so the rule as written picks 256. The delivery envelope says the
opposite: 512 delivers 5 to 14 % more than 256 at every CNR from 9 to 33 dB on the same runs
(6 156 against 5 625 bit/s at the top), because a 256-symbol block carries the same 32-symbol
guard. The rule measured one rung at a time; the criterion it serves is delivery. This goes to
the author. The recommendation is 512.

**Symbol rate.** The −3 dB band of each recorded direction, the response normalised to its
700 to 1 300 Hz level:

| Direction | −3 dB band, Hz |
|---|---|
| ftm6000-d710 | 498 to 2 596 |
| d710-ftm6000 | 686 to 2 748 |
| ftm6000-ic9700 | 416 to 1 840 |
| ic9700-ftm6000 | 686 to 2 795 |

2 000 Bd at roll-off 0.2 occupies 450 to 2 850 Hz; with 50 Hz each side it needs 400 to
2 900 Hz. No direction holds it. The 1 600 Bd fallback needs 640 to 2 660 Hz, and no direction
holds that either: three miss at the low edge by 46 Hz or less, or at the top by 64 Hz, and the
IC-9700's receive (its own FM-D USB audio, ADR-0115 §3) cuts at 1 840 Hz. Read literally, the
rule names no rate. Delivery through each radio decides it instead.

The delivery envelope at the same numerology but 1 600 and 2 400 Bd (centre 1 650 Hz, roll-off
0.2, blocks of 512 with a 32-symbol guard), CNR 18 to 33 dB, bit/s:

| Direction | 1 600 Bd | 2 000 Bd | 2 400 Bd |
|---|---|---|---|
| d710-ftm6000 | 4 925 | 5 541 to 6 156 | 6 638 |
| ftm6000-d710 | 4 925 | 5 531 to 5 848 | 5 888 |
| ftm6000-ic9700 | 4 925 | 5 848 to 6 156 | 5 888 |
| ic9700-ftm6000 | 4 925 | 5 531 | 5 888 to 6 638 |
| the four, radios alone | 9 677 to 10 425 | 11 156 to 13 031 | 11 138 to 15 637 |

1 600 Bd delivers 11 % less than 2 000 on every radio as recorded and 20 % less on the radios
alone. 2 400 Bd delivers 6 to 20 % more than 2 000 on three directions as recorded and up to 20 %
more on the radios alone; on the IC-9700's receive it delivers 2 to 4 % less. The equaliser
carries the band edges the −3 dB rule guards against, on these radios. 2 400 Bd occupies 210 to
3 090 Hz, 250 Hz or more past every measured upper edge, so its gain rests on three radio models.
The choice is the author's. The recommendation is 2 000 Bd, the proposal's rate, with 2 400 Bd
left for a later rung family once beacons report more radios' passbands.

**Preamble.** Two repeated sync blocks, the registered default. The model's receiver is given
the frame's start, so it has no detector to measure for 99 % detection and the false-alarm rate.
Both are owed to step 10.4's port, where the detector is built.

**The ladder.** Each rung's required MER, pooled over the eight recorded links: the lowest
0.5 dB bin from which the block error rate stays at or under 10 % for 2 dB.

| Rung | Required MER, dB | bit/s at 2 000 Bd |
|---|---|---|
| QPSK 1/2 | 3.5 | 1 781 |
| QPSK 2/3 | 6.5 | 2 406 |
| QPSK 3/4 | 8.5 | 2 719 |
| 16-QAM 1/2 | 9.0 | 3 656 |
| QPSK 5/6 | 9.0 | 3 031 |
| 16-QAM 2/3 | 10.5 | 4 906 |
| 16-QAM 3/4 | 11.5 | 5 531 |
| 16-QAM 5/6 | 14.5 | 6 156 |
| 64-QAM 2/3 | 15.5 | 7 406 |
| 64-QAM 3/4 | 17.5 | 8 344 |
| 64-QAM 5/6 | 19.0 | 9 281 |
| 256-QAM 3/4 | 22.5 | 11 156 |
| 256-QAM 5/6 | 24.5 | 12 406 |
| 256-QAM 7/8 | 26.5 | 13 031 |

The π/2-BPSK rungs and QPSK 1/3 are not resolved by MER (all at or under 1.5 dB) nor by the
static grid (all reach 10 % at the same CNR step, the FM threshold). Their order comes from the
fading runs, where they separate.

A ladder that keeps 1.5 dB and 10 % between neighbours: π/2-BPSK 1/5, QPSK 1/2, QPSK 2/3,
16-QAM 1/2, 16-QAM 3/4, 16-QAM 5/6, 64-QAM 3/4, 64-QAM 5/6, 256-QAM 3/4, 256-QAM 5/6. The rule's
ceiling is the recorded radios' 90th percentile peak MER. As recorded that is 14.4 dB, and the
ladder stops at 16-QAM 3/4 (5 531 bit/s). Gate 2 found that ceiling to be the mountain station's
audio path (hum at −40 dBFS and the card), not any radio; the radios alone reach a 90th
percentile of 30.2 dB, and the ladder goes to 256-QAM 5/6 (12 406 bit/s). Which ceiling the ladder
is cut at is the author's choice. The recommendation is to keep the rungs to 256-QAM 5/6 in the
table, since a rung the path cannot carry is never chosen by the rate controller, and to judge
the ceiling again on the first on-air sessions with a clean audio path.

## Limits

- One draw a cell (40 codewords a rung and drive in the static grid). A difference under 0.5 dB
  between two rungs is inside the grid's step.
- The fading runs are on the wide profile only, at 0 ppm except the block-length run.
- The ladder's required MER is pooled over eight links; on any one link it may differ by a bin.
- CTCSS on the flat port was not run.
- Detection and false alarms are not measured (no detector in the model).
