# Part B recordings, 26 December 2026

The submitted build's sequence (`obw_rf.py make`, beta.26 model) played into an FTDX10 keyed into
a dummy load, received by an FT-710 on an NVIS wire antenna picking up the load's leakage, its USB
audio recorded in Audacity 4.0 at 48 kHz, 16-bit, mono. The dial was not recorded (the steps
named 7.101 MHz). Each `.flac` is the recording as received, lossless (the decoded samples match
the uploaded WAV's); each `.json` is `obw_rf.py measure --layout obw-rf.json` on it.

| Run | Transmitter | Receiver | In-band S:N (OFDM) | OFDM widths | Peak |
|---|---|---|---|---|---|
| 1 | about 5 W (see below) | USB, AGC on, 4 kHz | 7.7-10.2 dB | 2,238-2,291 Hz, three bursts at 2.7-3.0 kHz (noise) | under full scale |
| 2 | 5 W | DATA-U, 4 kHz | 29.6-30.7 dB | 2,261.7 Hz, all 20 | under full scale |
| 3 | 5 W | DATA-U, 4 kHz, RF gain changed | 15.4-16.1 dB | 2,262-2,320 Hz | rung 5 clipped |
| 4 | 9 W | DATA-U, 4 kHz | 22.1-23.5 dB | 2,261.7 Hz, all 20 | full scale, nothing clipped |
| 5 | 15 W | DATA-U, 4 kHz, RF gain a little higher | 19.9-20.9 dB | 2,261.7 Hz for 16; rungs 6-9 2,508-3,205 Hz | rung 5 clipped |

Every OFDM burst of every run is flagged by the procedure's checks (S:N under 30 dB, the
receiver's filter near an edge), so no run gives a verdict. In run 5 the noise above 2.8 kHz
measured 2 to 3.5 dB over the quiet stretch while keyed, where Aether sends nothing; its cause
(a station on the band, or the transmitter's own noise) was not identified.

Run 1's power was not written down when it was recorded. About 5 W is the operator's recollection
that day; the FTDX10 showed 20 W during the level check before it.

Run 2's recording started about 6 s after the transmitter was keyed, so it has no marker and no
quiet stretch before the bursts, and `obw_rf.py measure` refuses it. It was measured by hand: the
bursts placed from the first one's start (2.05 s), the receiver's noise taken from the 6.9 s
unkeyed tail, otherwise as the script does. That tail had a 31 dB hump at 2.7-3.5 kHz, so this
run's noise reference is the poorest of the five.

Other attempts that day were spoiled by stations on the channel and not kept.

SHA-256 of the uploaded WAV files:

```
6ae23ade0cf577245a59686c35b7bc6fac7304333a611278e490e0aaf0bc68fa  run 1
2f5dc854a35aadb67e032f9d0d388cd39f1e90ceb585ec1a0f02637308a81e5b  run 2
7ff7062b9a21934f371420fca28c8533cca2cde1f2e465bfe83c6defd06701ca  run 3
6616f4ba27305301d978da1027dd431a1551cf7991cfcc48cdea32cb24f3c358  run 4
9b04e630109aa9ac838731dbb46880ebce22e9928855da2a2637bec143ca2939  run 5
```
