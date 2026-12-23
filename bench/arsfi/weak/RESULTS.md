# Path B on the harness, 2026-12-22

Path B sends 32,000 B at 0 dB on MPG and MPP and asks for 1,500 B/min. On the harness,
0.3.0-beta.24 delivers every trial at about 900 to 1,050 B/min with each change tried below.
None reaches the target. The noise is set against the tone frames, as in `BASELINE.md`, since
at 0 dB the link runs on them. Three draws a profile (`link_weak.py --seeds 3`), call to the
last byte delivered.

| Build | MPG, B/min | MPP, B/min |
|---|---|---|
| beta.24 as released | 901 (911, 920, 872) | 914 |
| Cheap try across the floor's edge (`cheap-try.patch`, `AETHER_ACROSS_TRY=3`) | 930 | 955 |
| Transmissions up to 75 s (`--max-key-s 75`) | 959 (976, 975, 949) | 1,000 on one draw |
| Both | 1,060 (1,057, 1,054) on two draws | not finished |

The link runs on rung 5 (tone100-153: 153 B a frame, 5.36 s). With the 30 s key watchdog a
transmission holds four frames and an exchange takes 26.2 s, 82 % of it data. First copies
decode 75 to 85 % at this S:N. At four frames and every copy decoded, rung 5 would carry
1,374 B/min, so the target is out of reach on rung 5 alone without longer transmissions.

The link's tries of OFDM rung 7 decode 8 to 21 % of their frames here, and each try costs
four copies of a whole transmission before its blocks are cut onto the floor: about 100 s with
30 s keys, more with 75 s keys. The cheap try caps a try at three frames.

`spread_model.py` spreads the four codewords of a transmission over its four frames (time
diversity), on the model's ITU Good and Poor channels, 80 codewords a point, bench S:N (OFDM
reference; ARSFI's 0 dB on tone frames is bench −5.5 dB):

| Channel, bench dB | −8 | −6.5 | −5.5 | −4 |
|---|---|---|---|---|
| Good, frames alone | 39 | 53 | 59 | 71 |
| Good, spread | 29 | 37 | 67 | 80 |
| Poor, frames alone | 15 | 36 | 54 | 71 |
| Poor, spread | 4 | 29 | 61 | 78 |

Spreading adds about ten points at 0 dB and loses below it. It would need a protocol change.

## The noise set against the OFDM frames (2026-12-23)

ARSFI's A2 sets 0 dB on the mean square of the modem's own transmit audio, and verifies each
point within ±1 dB. The harness measures exactly that per direction (`channel.json`,
`ionos.*.snr_db`); both directions share one noise. beta.24 unchanged, `link_weak.py
--reference ofdm`, call to delivery, B/min (A2 data direction measured):

| Noise | MPG | MPP |
|---|---|---|
| 0 dB on OFDM | 1,853 (2.3), 2,155 (0.8) | 1,693 (0.6), 1,623 (0.7) |
| -1.5 dB on OFDM | 1,791 (0.2), 1,369 (0.4), 1,108 (2.3) | 1,054 (2.7), 989 (0.5), 1,163 (3.3) |
| -1.5 dB, rung held at 7 | 1,086 (-0.7), 1,055 (-0.9) | |
| -1.5 dB, rung held at 8 | 1,349 (-0.7), 1,260 (-0.7) | |

A draw that falls back to the tone rungs runs slower and measures higher, since tone frames
carry 5.5 dB over the OFDM average. The answers (control frames on the tone floor) measured
3.6-6.2 dB. Holding the rung lower does not help: the rate controller's high rungs (first
copies 0-11 % at rungs 10-12) still deliver by combining. beta.24 sits at the pass line on
ARSFI's score; at equal peak power it is 901/914.

## Each direction at its own 0 dB, as Appendix A2 measures it (2026-12-23)

`link_weak.py --reference ofdm --back tone`: the data's direction set against the OFDM frames, the
answers' against the tone frames, each at 0 dB. beta.24, three draws a channel (base, s+1000,
s+2000), call to delivery, B/min (the data direction's measured S:N in parentheses).

| Channel | Controller choosing | Held at rung 8 | Held at rung 9 |
|---|---|---|---|
| MPG | 2,195 (1.06), 2,195 (0.56), 1,500 (3.01); pooled 1,914 | | |
| MPP | 1,086 (1.92), 1,405 (3.61), 1,506 (1.25); pooled 1,306 | 1,516, 1,437, 1,512; pooled 1,488 | 1,951, 1,773, 1,920; pooled 1,878 |

Every answer went on the floor (measured -0.5 to 0.8 dB). On MPP the controller sent 35 % of its
data frames at rungs 10-12, which decoded 0-5 % of first copies there (rung 11 0 of 171). A held
rung is an oracle, not a setting ARSFI allows ("the submitted build and fixed settings"): it says a
rate choice that stayed at rung 9 on this path would pass MPP by 25 %. The rate controller waits for
the air, so any change to it is the author's decision. The Winlink Express runs of record use
beta.24 as shipped.
