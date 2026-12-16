# Aether FM: APSK and faster symbol rates for an experimental ladder

| | |
|---|---|
| Status | Criteria registered 2026-12-16, before any run. Results follow in §5 |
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

Not yet run.
