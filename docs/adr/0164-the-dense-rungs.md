# 0164: The dense rungs, 20 to 25 at 2300 Hz

**Status:** accepted 2026-12-22 (Facundo: build the waveform ARSFI's speed test needs); built in
the model and the port. Judged on the model's channels and the harness, not on the air. New
frames on the air, sent only between two stations that both offer them (ADR-0165).

## 1. Context

ARSFI's *Winlink HF Modem Acceptance Standard* (3 December 2026) asks for 44,000 B/min on a quiet
channel, 5,867 bit/s with every overhead counted. Aether's fastest rung, 64-QAM 5/6, carries 5,556
bit/s inside its own frame, and 0.3.0-beta.22 delivered 27,650 B/min (`bench/arsfi/BASELINE.md`).
No rule of the link could close that gap: the frame itself was too slow.

Two things held it there (`docs/research/arsfi-speed/00-findings.md`). The cyclic prefix, the
preamble and the pilots take 39 % of the air. And the receiver draws a straight line between pilot
carriers 160 Hz apart. On a path with an echo 2 ms late the channel ripples every 500 Hz across
the band, and the straight line misses by an amount that no increase in signal reduces.

## 2. Decision

**A new layout, DENSE**, beside LONG and as long: the same preamble, 57 carriers, 31 ms symbols and
34 symbols. It has one full pilot symbol instead of four. On the other symbols every eighth
carrier is a pilot instead of every fourth, and the pilots move by four carriers from one symbol
to the next, so that over two symbols they stand where LONG's do. It carries 1,503 data points
against 1,176.

**Six rungs on it**, OFDM modes 14 to 19:

| Rung | Mode | Bytes a frame | bit/s in the frame |
|---|---|---|---|
| 20 | 64-QAM 2/3 | 748 | 5,677 |
| 21 | 64-QAM 3/4 | 842 | 6,391 |
| 22 | 256-QAM 2/3 | 999 | 7,583 |
| 23 | 256-QAM 3/4 | 1,120 | 8,501 |
| 24 | 256-QAM 5/6 | 1,246 | 9,457 |
| 25 | 256-QAM 7/8 | 1,308 | 9,928 |

Rungs 23 to 25 hold more than one LDPC block can (8,448 bits), so they carry two equal ones, each
with its own CRC, interleaved together.

**A dense frame's payload is scrambled**, with DVB's energy-dispersal sequence (ETSI EN 300 421
§4.4.1). The last frame of a message is often a few bytes and then zeros. A block of zeros is a
codeword of zeros, so nearly every carrier of the frame went to the same constellation point. That
signal is a train of peaks, and the transmitter clips peaks. The first ARSFI run on the port showed
it: at +25 dB on a quiet channel the last frame failed at all four copies and cost 16 s. In the
model no such frame of rungs 21 to 25 decoded in 8 at +27 dB; scrambled, all 8 do. The receiver
also refuses a block that decodes to zeros, one block at a time now that no real one can.

**The mode is named by one symbol.** Twenty-four chip sequences of 42 chips, chosen apart from each
other and from LONG's, name the mode and the redundancy version, and their quarter turn the count,
as LONG's do. The preamble does not change, so the receiver tests the first pilot symbol of every
ordinary frame it finds: at 0.75 of full correlation or more the frame is a dense one.

**The dense receiver** (`model/aether_model/phy/dense.py`, `core/aether-phy/src/dense.rs`)
estimates the channel as a random process with known statistics, first along time on each pilot
carrier, then across frequency. This is the separable Wiener filter. It takes the Doppler spread as
1 Hz and the longest delay as 0.8, 1.6, 3 or 5 ms, whichever the frame's pilots are likeliest
under.

**The transmitter clips 256-QAM at 9 dB**, where 16- and 64-QAM stay at 7 dB: at 7 dB no frame of
rung 25 decoded in 12 at +25 dB, and at 9 dB all 12 did.

**The impulse blanker judges a segment by the louder of itself and the one before.** It had taken
up to 40 samples off the end of a frame's last symbol, where the signal stops inside a segment and
the segment's level reads as silence. 64-QAM lived with that; 256-QAM did not. This is in every
station's receiver, for every OFDM frame.

What it removes: nothing on the air, because a station of an earlier version still needs LONG's
rungs. In a session with the dense rungs, 17, 18 and 19 are no longer chosen: rung 20 carries more
than any of them from a threshold no higher than rung 17's.

## 3. Evidence

The SNR in 3 kHz at which one frame in ten fails, 60 frames a point, through the detector and the
whole receiver (`bench/baselines/phy_fer.csv`):

| Rung | AWGN | ITU Good | ITU Moderate | ITU Poor |
|---|---|---|---|---|
| 17 (LONG, 64-QAM 2/3) | 13.9 | 21.3 | 21.3 | 18.9 |
| 19 (LONG, 64-QAM 5/6) | 16.9 | 24.8 | 24.3 | 21.9 |
| 20 | 13.8 | 20.5 | 20.8 | 18.5 |
| 21 | 14.9 | 22.2 | 23.0 | 20.7 |
| 22 | 17.9 | 25.3 | 25.5 | 23.5 |
| 23 | 19.9 | 27.2 | 27.5 | 26.3 |
| 24 | 21.9 | 29.5 | 31.0 | 31.0 |
| 25 | 22.9 | 30.7 | 32.5 | 34.7 |

The 99 % occupied bandwidth is 2,258 to 2,262 Hz, as LONG's is, under the 2.4 kHz ARSFI proposes.
The peak-to-average ratio is 7.2 to 8.2 dB. None of 2,800 LONG frames was taken for a dense one.
The port reproduces the model's coded bits, carriers, symbols and noise variances
(`phy_vectors.json`).

## 4. Limits

- 256-QAM needs both radios, both sound cards and the level setting to keep distortion and hum
  about 25 dB under the signal. A station whose transmitter is driven into ALC will not reach
  rungs 22 to 25. The rate controller then stays below them.
- The estimate is made for a 1 Hz Doppler spread. On ITU's 10 Hz flutter the dense rungs do not
  decode, and nor do rungs 17 to 19.
- A delay past 5 ms is outside the cyclic prefix, for these rungs as for all of them.
- LONG's frames are not scrambled, because earlier stations could not read them. A nearly empty
  frame at rung 19 fails as it always has. ADR-0130 sends most of them at a slower rung.
- LONG's receiver keeps its straight line. The Wiener estimate gains on it too
  (`00-findings.md`), as a change to the receiver alone, and that is work of its own.
