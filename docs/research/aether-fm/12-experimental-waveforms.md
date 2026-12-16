# Aether FM: APSK and faster symbol rates for an experimental ladder

| | |
|---|---|
| Status | Criteria registered 2026-12-16, before any run; run and judged the same day (§5): APSK and 2 400 Bd stay out, 8-PSK 3/4 enters by the rule |
| Date | 2026-12-16 |
| Origin | HB9TOB's NewModem V5 (`github.com/hb9tob/NewmodemV5`, GPL-3.0-or-later, read for its published frame specification only; no code taken), and the author's idea of an *Experimental* box that both stations tick |
| Model | `model/aether_model/fm/{coding,waveform,profiles}.py`, the FM channel model with Gate 2's fitted profiles |
| Bench | `tools/fm_waveform_bench.py grid`, judged by `tools/fm_experimental_judge.py` |

## 1. Context

NewModem V5 is a single-carrier broadcast modem for FM repeaters. Two of its choices differ from
Aether FM's ladder (ADR-0116, `05-waveform.md`):

- **APSK constellations** (DVB-S2's 16-APSK 4+12, 32-APSK 4+12+16 and DVB-S2X's 64-APSK
  4+12+20+28) where Aether uses square 16-, 64- and 256-QAM. Points on rings have fewer amplitude
  levels and a lower peak, which a transmitter's deviation limiter clips less. V5 also keeps
  8-PSK 3/4 profiles, which its bench found tolerant of a station overdriven by 15 dB.
- **Symbol rates above 2 000 Bd**: 2 400 Bd centred at 1 740 Hz and 2 666.67 Bd centred at
  1 900 Hz, the low edge kept near 300 Hz. Through the HB9MM repeater V5 lost 1 codeword in 6 762
  from 1 714 to 2 667 Bd at 20 to 22.5 dB median SNR. Gate 3 measured 2 400 Bd centred at
  1 650 Hz: 6 to 20 % more than 2 000 Bd on three recorded directions, less on the fourth.

The author proposed an experimental ladder that both stations enable. A candidate enters it only
when the model says it is no worse than the shipped ladder and better somewhere. These runs
decide which candidates enter. Graduation from the experimental ladder to the standard one is a
later decision, on sessions recorded on the air.

## 2. The candidates

**K, APSK.** Unit mean power; ring ratios as V5 states them for every code rate of an order:

| Name | Rings | Ratios to the inner ring | Phases |
|---|---|---|---|
| `apsk16` | 4 + 12 | 2.85 | inner π/4 + kπ/2; outer π/12 + kπ/6 |
| `apsk32` | 4 + 12 + 16 | 2.84, 5.27 | as 16-APSK; third ring π/16 + kπ/8 |
| `apsk64` | 4 + 12 + 20 + 28 | 2.4, 4.3, 7.0 | as 32-APSK; rings of 20 and 28 at π/20 + kπ/10 and π/28 + kπ/14 |

Every ring holds a whole number of points a quadrant. The first two bits of a label name the
quadrant (Gray); the rest are found by the binary switching algorithm at the rung's operating
point. These phases and labels approximate DVB-S2's, which the standard tabulates; the bench
measures this model's constellations, not DVB-S2's. Rates: 16-APSK 2/3, 3/4 and 5/6; 32-APSK
3/4 and 5/6; 64-APSK 3/4 and 5/6.

**P, 8-PSK** at 2/3, 3/4 and 5/6, Gray-labelled.

**R, rate.** The shipped ladder's modulations at 2 400 Bd, roll-off 0.2, centred at 1 650 Hz
(Gate 3's `A-r2400`) and at 1 740 Hz (`A-r2400-c1740`, V5's low edge near 300 Hz).

## 3. The runs

As Gate 3 ran them: `grid`, 40 codewords a point, CNR 33 to 3 dB in 1.5 dB steps, five drives
from 3 dB under to 3 dB over the best drive, static paths, on these links:

- the wide voice profile and the flat port;
- the four recorded directions as recorded (`d710-ftm6000`, `ftm6000-d710`, `ftm6000-ic9700`,
  `ic9700-ftm6000`);
- the same four without the station cards' noise (`/radio`).

One change: the drive scan that sets the best drive is run with each modulation, not only QPSK,
so that a constellation that tolerates more drive is measured at its own best. The baseline
modulations are rerun on today's model beside the candidates, so both sides share the receiver.

The delivery envelope of a ladder at a CNR is the most payload a second any of its rungs
delivers at any of the five drives. **L0** is the shipped ladder (`coding.LADDER`) at 2 000 Bd.

## 4. The criteria, registered before the runs

**L_K**, the APSK ladder: L0 with 16-QAM 3/4 and 5/6 replaced by 16-APSK 3/4 and 5/6, 64-QAM 3/4
and 5/6 by 64-APSK 3/4 and 5/6, and 32-APSK 3/4 and 5/6 added. **L_R** is L0's rungs at 2 400 Bd,
judged once for each centre.

- **E1, gain.** The candidate ladder's envelope over L0's, averaged over the grid's CNRs from
  12 to 24 dB, is at least 1.05 on at least two of the four directions as recorded, or on at
  least three of the four radios alone.
- **E2, no harm.** The candidate ladder's envelope is at least 0.97 of L0's at every CNR from 9
  to 30 dB on every link.
- **E3, the limiter (K and P only).** On each of the four radios alone, at the scan's top CNR:
  the APSK constellation's drive window (Gate 3's W3 definition, from its own scan) is at least
  that of the QAM of the same order, and its peak MER over drive is no more than 0.5 dB under the
  QAM's. 8-PSK is compared with 16-QAM.

K enters the experimental ladder if it passes E1, E2 and E3. R enters if it passes E1 and E2;
if both centres pass, the one with the higher mean ratio enters. P is not a ladder of its own:
its 3/4 rung enters only if it passes E3 and widens the drive window by 3 dB or more on at least
two radios alone. A candidate that misses a criterion by a tenth of its margin or less goes to
the author with its numbers. Any other miss keeps it out.

A candidate that enters is then run on the fading conditions of Gate 3 (W4) before it is built.

## 5. Results

Run 2026-12-16 on today's model (`fm_waveform_bench.py grid --scan-each`), judged by
`fm_experimental_judge.py`. The grids are `bench/baselines/fm_experimental_apsk.csv.gz` (family A
at 2 000 Bd, the shipped modulations and the candidates, 10 links) and
`fm_experimental_rate.csv.gz` (2 400 Bd at both centres, 9 links), each with its `-drive.csv.gz`
scan; gunzip them before judging.

    python tools/fm_experimental_judge.py fm_experimental_apsk.csv --rate fm_experimental_rate.csv

Departures from §3, none of which changes a verdict: π/2-BPSK was not run (it never sets the
envelope from 9 dB up); the 2 400 Bd families were not run on the flat port, whose 4 000 Bd
numerology the candidate does not change; E3 holds 32-APSK to 64-QAM, there being no QAM of its
order; the APSK labels are quadrant Gray with pairwise swaps that lower the bit-error cost at
11/14/17 dB, not DVB-S2's published tables.

### 5.1 APSK (K): out, no gain

| Link | L_K over L0, mean 12-24 dB | worst 9-30 dB |
|---|---|---|
| d710-ftm6000 | 0.998 | 0.923 at 13.5 dB |
| ftm6000-d710 | 1.017 | 0.974 at 24 dB |
| ftm6000-ic9700 | 1.018 | 0.950 at 13.5 dB |
| ic9700-ftm6000 | 0.994 | 0.946 at 22.5 dB |
| the four `/radio` | 1.000 | 1.000 |
| wide | 1.000 | 1.000 |
| flat | 1.042 | 0.975 at 19.5 dB |

E1 misses (0 of 4 directions as recorded, 0 of 4 radios alone at 1.05), E2 misses on three
directions as recorded (by 2 to 5 %, inside the scatter of 40 codewords a point), E3 passes. The
required MER (10 % block error, pooled over the radios alone) says why:

| Rung | QAM | APSK |
|---|---|---|
| 16, 3/4 | 13.5 dB | 13.5 dB |
| 16, 5/6 | 14.5 dB | 14.5 dB |
| 64, 3/4 | 17.5 dB | 17.0 dB |
| 64, 5/6 | 19.0 dB | 18.0 dB |
| 32-APSK 3/4, 5/6 | | 14.5, 16.0 dB |

At the best drive, the symbols reach the receiver through Aether's level calibration with the
same MER whatever the constellation, and APSK's denser rings buy at most 1 dB at 64 points. That
1 dB moves no envelope: above the FM threshold the MER sits on the radios' ceiling (about 29 dB
alone, 13 dB as recorded), and below it the MER falls about 1 dB for every 1 dB of CNR, so the
same rungs decode on both ladders at every grid point.

### 5.2 The limiter: constant-envelope symbols hold, rings barely

The drive scans show the limiter's effect directly. On `d710-ftm6000/radio` at CNR 33 dB:

| Drive | QPSK | 8-PSK | 16-QAM | 16-APSK | 64-QAM | 64-APSK |
|---|---|---|---|---|---|---|
| −36 (best) | 29.2 | 29.2 | 28.2 | 28.4 | 28.0 | 28.0 |
| −30 | 19.6 | 19.5 | 17.2 | 17.6 | 16.8 | 16.1 |
| −24 | 13.1 | 13.4 | 10.7 | 11.4 | 10.5 | 9.8 |
| −12 | 10.2 | 10.4 | 7.7 | 8.2 | 7.4 | 7.0 |
| 0 | 12.5 | 12.6 | 8.6 | 9.8 | 8.3 | 7.4 |

Overdriven, a phase-only constellation keeps 2.5 dB more MER than 16-QAM; 16-APSK keeps 0.5 to
1.2 dB of that; 64-APSK keeps none. The limiter clips the RRC-filtered waveform, whose peaks come
from the filter's overlap of symbols, not from the constellation's outer ring, so lowering the
ring's peak by 1.5 dB (16-QAM 2.55 dB peak to mean, 16-APSK 1.07 dB) helps little. What survives
is the symbols' phase.

### 5.3 8-PSK 3/4 (P): enters by the rule

E3 passes on all four radios alone (window 54.0, 46.5, 24.0 and 57.0 dB against 16-QAM's 24.0,
22.5, 18.0 and 49.5; peak MER 0.1 to 0.8 dB above 16-QAM's), and the window is 3 dB wider on all
four: by §4 its 3/4 rung enters. The gain is all away from the best drive. Predicted from the
scans at CNR 33 dB, L0 plus 16-QAM 2/3 plus 8-PSK 3/4 delivers 13 to 71 % more than L0 plus 16-QAM
2/3 at drives 6 dB or more over the best (16-QAM's) or 16 dB or more under it, on all four radios
alone and on three of four directions as recorded, and nothing within 6 dB of the best drive. ADR-0117's level loop keeps a station near its
best drive, so 8-PSK 3/4 is insurance for a station whose loop cannot reach it (a radio driven
from a fixed level, a ceiling under the far station's ask): the case V5's bench found.

### 5.4 2 400 Bd (R): out, loses where the FTM-6000 transmits

| Link | centre 1 650 Hz: mean 12-24 dB | worst 9-30 dB | centre 1 740 Hz: mean | worst |
|---|---|---|---|---|
| d710-ftm6000 | 1.148 | 0.793 at 9 | 1.097 | 0.793 at 9 |
| ftm6000-d710 | 0.784 | 0.750 at 24 | 0.792 | 0.750 at 24 |
| ftm6000-ic9700 | 0.732 | 0.713 at 30 | 0.732 | 0.713 at 30 |
| ic9700-ftm6000 | 1.123 | 0.793 at 9 | 1.031 | 0.793 at 12 |
| d710-ftm6000/radio | 1.151 | 0.885 at 9 | 1.154 | 0.998 at 15 |
| ftm6000-d710/radio | 1.154 | 0.960 at 9 | 1.144 | 0.885 at 9 |
| ftm6000-ic9700/radio | 1.085 | 0.885 at 9 | 1.082 | 0.885 at 9 |
| ic9700-ftm6000/radio | 1.150 | 1.024 at 13.5 | 1.131 | 0.962 at 9 |
| wide | 1.131 | 0.998 at 13.5 | 1.145 | 0.998 at 13.5 |

E1 passes at both centres (the radios alone gain 8 to 15 %, the 20 % more symbols less the
lower rungs a 1 dB poorer MER allows) and E2 misses at both. Where the FTM-6000 transmits, as
recorded, the peak MER falls 2.2 to 2.6 dB at 2 400 Bd (13.4 to 11.1 dB to the D710, 13.0 to
10.8 dB to the IC-9700): the wider signal meets more of the mountain audio path's noise under a
13 dB ceiling, a rung is lost, and the envelope drops a quarter. At 9 dB every direction loses 11
to 21 %, the price of 0.8 dB less energy a symbol. The 1 740 Hz centre changes nothing material.
Gate 3's finding (gains on three directions, a loss on the fourth) stands on today's model; the
fourth direction's loss is now two, and E2 keeps it out.

### 5.5 Verdict

APSK stays out: through Aether's level loop it is QAM's equal, and the limiter's harm falls on
the symbols' amplitude whatever the rings. 2 400 Bd stays out: it gains on clean paths and loses
a quarter where the transmitting radio's audio path is noisy, which is the path the mountain
station's recordings show. 8-PSK 3/4 enters the experimental ladder by the registered rule; its
benefit is at a drive the level loop avoids, so the next step for it is Gate 3's fading runs
(W4), then a decision whether an overdriven station is common enough to carry the rung.
