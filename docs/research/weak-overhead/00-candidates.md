# Fewer pilots and less guard in the weak and middle OFDM rungs: candidates

2026-12-28. Candidates only. Nothing here has been screened: the goal and the method come from
the shared study method (thread "Spread weak-signal data over time"), and no run starts before
it is settled.

## Question

Can the 2300 Hz air's weak and middle OFDM rungs (7 to 16: BPSK 1/3 to 16-QAM 3/4, on the LONG
layout) carry more data per second of air with fewer pilots or less guard time, and does the gain
survive fading at 0 dB? The goal shared by the three studies: beat today's Aether at 0 dB on
MPG and MPP, aiming for 1,500 B/min, with no loss on strong signals or short messages, reported
at equal average and equal peak power.

## Where a LONG frame's air goes

A LONG data frame is 34 symbols of 31 ms (1.054 s) on 57 carriers 40 Hz apart. Each symbol is a
25 ms FFT and a 6 ms cyclic prefix (5 ms usable after the taper).

| Part | Share of the air |
|---|---|
| Cyclic prefix (6 of 31 ms) | 19.4 % |
| Preamble (2 of 34 symbols) | 4.7 % |
| Full pilot symbols (4 of 34) | 9.5 % |
| Comb pilots (15 of 57 carriers on 28 symbols) | 17.5 % |
| Data (1,176 cells) | 48.9 % |

So 1,116 data cells a second. Data cells a second for other grids, from
`scratch/cells.py`-style counts on the same frame:

| Grid | Data cells | Against LONG | Cells a second |
|---|---|---|---|
| LONG: comb every 4th carrier, 4 full pilot symbols | 1,176 | x1.000 | 1,116 |
| Comb every 4th, 1 full pilot symbol | 1,302 | x1.107 | 1,235 |
| DENSE: every 8th, moved by 4, 1 full (ADR-0164) | 1,503 | x1.278 | 1,426 |
| Every 8th, moved by 4, 2 full (symbols 0 and 16) | 1,454 | x1.236 | 1,380 |
| Every 12th, moved by 4, 1 full | 1,570 | x1.335 | 1,490 |
| Every 12th, moved by 4, 2 full | 1,520 | x1.293 | 1,442 |
| Every 16th, moved by 4, 1 full | 1,604 | x1.364 | 1,522 |

A cyclic prefix of 4.5 ms (36 samples) would give x1.051 more on any grid, and 3 ms (24) x1.107.

## Candidates, first tier (pilot grid only, same numerology)

- **W0, the control.** LONG with today's receiver (straight line across frequency, three-symbol
  average). Today's rungs 7 to 16.
- **W1, LONG with the Wiener estimate.** The model's `FrameReceiver` already has it
  (`channel_estimator="wiener"`). No change on the air. It goes first because any gain a sparser
  grid shows must be counted against the better receiver, not against the straight line, or the
  layout is credited with the estimator's gain. If W1 alone gains at 0 dB, it can ship with no
  protocol change.
- **D8, the DENSE grid with the robust modes.** ADR-0164's layout and receiver, carrying BPSK 1/3
  to 16-QAM 3/4: x1.278 cells.
- **D8x2, DENSE with a second full pilot symbol** at symbol 16: x1.236. The second symbol is for
  naming the mode (below) and for MPP's 1 Hz fades across a 1 s frame.
- **D12, every 12th carrier, moved by 4** (three phases; ARDOP Burst's published density is 1 in
  12): x1.335.

Each grid's extra cells can be spent two ways, and both are tried: the same code rate with more
bytes a frame, or the same bytes a frame at a lower code rate (a gain in decibels at the rung's
threshold). Near 0 dB the second may be worth more than the first.

## Second tier (new numerology; listed, not prepared)

- **A shorter cyclic prefix**, 4.5 or 3 ms: x1.05 to x1.11. MPP's 2 ms echo fits; field paths
  with 4 to 5 ms of spread that work today would not.
- **Longer symbols**, a 50 ms FFT at 20 Hz spacing with today's 6 ms prefix: the prefix falls from
  19 % to 11 % of the air, about x1.5 cells with a 1-in-12 grid. ARDOP Burst's published symbol
  is 42.7 ms with a 5 ms guard. The costs are frequency offset and drift tolerance, flutter, and a
  new demodulator, synchroniser and mode naming for the data symbols.
- **One preamble a transmission** in place of one a frame: x1.06. That is a link change and
  belongs with study 3 (longer transmissions).

## Risks to measure before any throughput number

1. **Naming the mode on one symbol at 0 dB.** A DENSE frame names its mode and redundancy version
   by the chips of its single full pilot symbol (`NAMED_SHARE` 0.75). ADR-0164 measured it over
   0.95 at 14 dB, where its slowest mode works; a LONG frame names on four symbols. D8 and D12
   need it at -3 to 0 dB, or a second full pilot symbol (D8x2), or the mode named elsewhere.
2. **The channel estimate at low SNR.** Fewer pilots mean noisier pilot values for the same
   smoothing. The Wiener filter along time and across frequency recovers part of it; MPP's 1 Hz
   fading limits how much time it can average.
3. **Data carriers worse than pilots.** The K2MO 40 m session of 2026-12-22 showed data carriers
   5.5 to 7 dB worse than the pilots, which the model does not reproduce. A sparser grid leans
   harder on the estimate, so this is an on-air question before a release.
4. **Equal peak power.** The grids do not change the frame's peak-to-average ratio unless pilots
   are boosted; each candidate's crest factor is measured, not assumed.

## Compatibility

Like ADR-0165's fast session, two stations would use new layouts only after both say so in the
call and the acceptance. Bit 7 of each is taken by the dense rungs, so a winner needs another
free bit or the one protocol change all three studies share. Older stations keep rungs 7 to 16
on LONG.

## Prepared

`scratch/proto.py` is ADR-0164's research prototype (`docs/research/arsfi-speed/scratch/`), made to
carry the modem's own BPSK, QPSK and 8-PSK constellations and any comb spacing and stagger
(`stag12`, `stag12x2` added). It checks out on three frames of BPSK 1/3 at ITU Good +10 dB on
comb4 (46 bytes, the fielded rung 7's size), stag8 (59 bytes) and stag12 (62 bytes): all decode.
Its receiver is not the modem's; the screen must use one receiver family for all arms (the
model's `FrameReceiver` for W0 and W1, its `DenseReceiver` generalised for D8, D8x2 and D12) and
genie and real mode naming both.
