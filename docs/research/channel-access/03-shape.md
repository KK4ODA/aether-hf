# Channel access: the spectrum-shape reading, design and pass lines

Status: proposed 2026-12-26, for Facundo's approval before any count. Nothing here is counted
yet. The figures in "What the prototype showed" come from data already seen (noise corpus
seeds 2 and 3, synthetic copies of I3) and decide nothing.

## The reading

The station reads the radio's whole audio passband every 25 ms block (1200-sample FFT at
48 kHz, 40 Hz bins). Each bin is compared with its own level on quiet, so the radio's
filter and the band's coloured noise cancel.

* **Channel bins**: 1300-1700 Hz at 500 Hz, 400-2600 Hz at 2300 Hz.
* **Reference bins**: inside the radio's receive passband and outside the channel and a
  guard each side.
* **Learned shape**: each bin's level on quiet, learned while the reading says quiet. It is
  never learned while the channel is held, so a signal cannot become the floor (fault 2 of
  01-trace.md).
* **Gain**: the median over the reference bins of (level - learned shape), never above
  0 dB. It follows the radio's AGC. A median ignores a strong carrier outside the channel.
* **Excess**: the channel bins' mean power over their learned shape, with the gain taken
  out, in dB, less its value on quiet.
* **Reading**: the median of the excess over the last 2 s.

The channel is **active** while the reading is 1.0 dB or more. It is **held** while active
and for 8 s after (the least hold already agreed). A call, probe or beacon waits while the
channel is held. The station's own session transmissions are not gated (N3).

**Listening time Q = 4 s.** After the daemon starts, or after a dial move of 10 kHz or more,
the shape is learned for 2 s and the reading needs its 2 s window. No try before then.

**What it removes.** The level detector's floor, its 60 s hold, its 6 dB margin and the
ADR-0078 gain reference are replaced by the one reading above. The `AETHER_SENSE=activity`
candidate goes. What stays: the 8 s hold, the decoded-frame reservation (ADR-0069 §5), and
the FM squelch path (FM is unchanged by this work).

## What the prototype showed (seen data, not a verdict)

| Measure | Shape, 1.0 dB | Level candidate | beta.26 |
|---|---|---|---|
| F4 quiet time held past 8 s, seed 2 | 114 s | 344 s | 186 s |
| F4 seed 3 | 126 s | 388 s | 183 s |
| I3-like synthetic draws clean (30) | 7 | not run | not run |

Most of the shape's remaining false hold is one clip whose noise rises 10 dB across the
whole band at 60 s (90 s): a rise in every bin reads as a signal, because the gain is never
read as positive.

**Known limit: a wide signal at -3 dB.** A signal that fills the 2300 Hz channel also fills
most of the reference bins, so the comparison finds little. At -3 dB it raises each bin by
1 to 2 dB, about as much as the noise wobbles. No energy reading tells it from noise.

## Pass lines for the count

Kept as agreed on 2026-12-25 unless marked. All on draws not seen while designing.

| Line | Pass | Note |
|---|---|---|
| I1 | 0 counted of 60 | as agreed |
| I2 | 0 counted of 30 | as agreed |
| I3 | **counted and reported, not a gate** | agreed as 27 of 30; changed by Facundo 2026-12-26 to a known limit |
| I4 | 0 counted of 20 | as agreed |
| I5 | 0 counted of 20 | as agreed |
| I6 Aether FM | 0 counted of 20 | as agreed |
| I6 packet | counted as agreed | its script waits on Facundo's answer; left as it is |
| F1 | median delay at most Q + 1 = 5 s, no draw over 15 s | Q stated above |
| F2 | 90 % within 15 s, none over 60 s | as agreed |
| F3 | as F1 | as agreed |
| F4 | quiet time held past 8 s no more than beta.26 on the same seed | as agreed; seeds 4 and 5 |
| N1 | as many pass as master, no radiated overlap, air inside baseline | as agreed |
| N2 | g1, g1b, g1s 9 of 9 | as agreed |
| N3 | own sessions unchanged | as agreed |

Counting rules as already decided: a try after 8 s or more of quiet is listed apart; the 8 s
after a signal on noise clips is listed apart; the 5 s validity rule is shown beside the
verdict and is not the verdict.

**Settings fixed before the count:** threshold 1.0 dB, window 2 s, hold 8 s, Q 4 s. No
change after the count starts. If a line fails, the miss is explained with a trace and
brought to Facundo before any change, merge or beta.

**Unseen draws:**

* F4: corpus seeds 4 and 5, beta.26 run on the same clips.
* Harness lines: scenario seeds + 52700 (seeds +50000, +50500 and +51300 are seen; the
  harness steps seeds by 1000, so these sets never meet).
* I3: the same harness draws, beta.26 beside it.
