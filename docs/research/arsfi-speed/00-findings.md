# Can the 2300 Hz air pass ARSFI's speed path?

2026-12-22. Yes: with Winlink Express as the client, 0.3.0-beta.24 meets the target at two of the
three SNRs on every channel, five trials a point (*What was built*, below). What follows first is
the research that led there, as written before the build.

The model says yes: a new frame layout with 256-QAM and a better channel estimate
reaches the target at two or more of the three SNRs on WGN, MPG, and MPP, inside 2300 Hz. These are
model curves from a research prototype (`scratch/proto.py`), 20 frames a point, not a modem.

## Target

ARSFI's *Winlink HF Modem Acceptance Standard* (3 December 2026), Path A: 120,000 incompressible
bytes, timed from the call to verified delivery, meeting the target at two of +20, +25, and +30 dB on
each channel. Aether 0.3.0-beta.22 delivered 27,120 and 27,650 B/min on WGN +30
(`bench/arsfi/BASELINE.md`), 63 % of 44,000.

## What limits today's frame

* Pilots, preamble, and guard take 39 % of the air. Rung 19 (64-QAM 5/6) carries 5,556 bit/s, under
  the 5,867 bit/s target before any overhead.
* The estimate between pilot carriers is a straight line. MPP's two paths, 2 ms apart, make the
  channel ripple every 500 Hz, and a straight line across 160 Hz misses it. The error is a noise of
  its own that more signal does not reduce: with the sparser layout, 64-QAM 2/3 at +30 dB decoded 14
  of 20 frames.

## What the prototype changes

| Part | Today | Prototype |
|---|---|---|
| Pilot carriers | every 4th, every symbol | every 8th, moved by 4 on alternate symbols |
| Full pilot symbols a frame | 4 | 1 |
| Data points a frame | 1,176 | 1,503 (x1.28) |
| Top constellation | 64-QAM | 256-QAM, rate to 7/8 |
| Estimate across frequency | straight line | Wiener, delays within 5 ms |

The Wiener estimate took the 14 of 20 above to 20 of 20. The occupied bandwidth (99 %) is 2,258 to
2,262 Hz, under ARSFI's proposed 2.4 kHz.

## Projected result

Bytes a minute, from `scratch/project.py`. Its two constants are assumed: 11 s for the call, and
2.75 s of overhead an exchange, fitted to the beta.22 Winlink Express run. "Fixed" holds the best
single rung; "best choice" picks the best rung for each frame in hindsight, which no controller can.

| Channel | SNR | Target | Fixed, 6 frames | Fixed, 12 frames | Best choice, 6 frames |
|---|---|---|---|---|---|
| WGN | +20 | 44,000 | 37,373 | 43,603 | 37,373 |
| WGN | +25 | 44,000 | 48,082 | 55,935 | 48,082 |
| WGN | +30 | 44,000 | 48,082 | 55,935 | 48,082 |
| MPG | +20 | 23,650 | 22,910 | 26,834 | 31,601 |
| MPG | +25 | 31,350 | 31,784 | 37,138 | 40,167 |
| MPG | +30 | 41,250 | 41,610 | 48,491 | 46,158 |
| MPP | +20 | 24,200 | 28,387 | 33,199 | 32,122 |
| MPP | +25 | 26,400 | 37,373 | 43,603 | 40,143 |
| MPP | +30 | 37,400 | 41,610 | 48,491 | 45,516 |

With six frames a transmission MPG clears by 1 %, which is no margin. Twelve frames give 17 % or
more on every channel at +25 and +30 dB, so the design needs both.

## Not in these numbers

* The receiver is told the mode. Today the chips in four full pilot symbols name it; one symbol has
  a quarter of them.
* No peak clipping. At a 9 dB clip target 256-QAM 7/8 decoded 12 of 12 at +25 dB; at 8 dB 9 of 12; at
  today's 7 dB none (3/4 decoded 12 of 12 at all of them).
* Sound cards, the IONOS simulator's own arithmetic, and the rate controller's climb from the first
  rung. MPG's fades last longer than a transmission, so the controller matters most there.

## Compatibility

No link protocol bump is needed. The call's capability byte has bit 7 free, and the acceptance's
byte 2 has bit 7 free, as ADR-0155 used a free bit for Aether Chat. Two stations that both offer the new
modes use them; any other pair runs as today. The wide transmission's control frame exists already
for FM (ADR-0151).

## What was built

[ADR-0164](../../adr/0164-the-dense-rungs.md) is the frame: rungs 20 to 25, 64-QAM 2/3 to 256-QAM
7/8, 748 to 1,308 bytes in the 1.054 s every ordinary frame takes. [ADR-0165](../../adr/0165-the-fast-session.md)
is how two stations agree on it and send twelve frames a transmission. Medians of three draws each,
120,000 B from the call to verified delivery, `bench/arsfi/link_speed.py`:

| Channel | SNR | Target | Projected, 12 frames | Measured | Winlink Express |
|---|---|---|---|---|---|
| WGN | +20 | 44,000 | 43,603 | 40,979 | 38,830 |
| WGN | +25 | 44,000 | 55,935 | 50,279 | 45,870 |
| WGN | +30 | 44,000 | 55,935 | 53,176 | 50,600 |
| MPG | +20 | 23,650 | 26,834 | 27,767 | 27,015 |
| MPG | +25 | 31,350 | 37,138 | 36,660 | 35,080 |
| MPG | +30 | 41,250 | 48,491 | 43,011 | 38,650 |
| MPP | +20 | 24,200 | 33,199 | 26,354 | 28,080 |
| MPP | +25 | 26,400 | 43,603 | 32,535 | 30,980 |
| MPP | +30 | 37,400 | 48,491 | 37,855 | 36,530 |

The projection held one rung throughout. The program finds its rung as it goes, about one rung every
two transmissions, and MPP is where that costs most.

Two faults came out of the build. The impulse blanker read 256-QAM's peaks as impulses (ADR-0164).
A message's last frame, mostly empty, put every carrier on one constellation point: its peaks were
clipped so hard that it never decoded at rungs 21 to 25. The dense frames' bits are now scrambled,
and it decodes 8 times in 8.

The last column is one trial a point with two Winlink Express clients at real time
(`bench/arsfi/WINLINK-EXPRESS.md`), a median 5 % under the harness. WGN +20, MPG +30 and MPP +30 miss
there, by 12, 6 and 2 %. ARSFI asks for two SNRs of three, so each channel passes, WGN +25 by 4 %.

Five trials a point, as the screen asks, ran unattended that night: 45 of 45 delivered. Goodput is
all the bytes of a point's five trials over their total time.

| Channel | +20 | +25 | +30 | Points met |
|---|---|---|---|---|
| WGN | 38,560 (misses, -12 %) | 47,312 (+8 %) | 49,100 (+12 %) | 2 of 3 |
| MPG | 26,860 (+14 %) | 34,907 (+11 %) | 39,956 (misses, -3 %) | 2 of 3 |
| MPP | 24,568 (+2 %) | 31,707 (+20 %) | 36,859 (misses, -1 %) | 2 of 3 |

Every channel passes. MPP has the thinnest margin: 368 B/min at +20.
