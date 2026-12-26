# Channel access: the spectrum-shape reading, design and pass lines

Status: approved by Facundo 2026-12-26 12:59Z, amended 18:10Z (last section) before the
count. Nothing here is counted yet. The figures in "What the prototype showed" come from data already seen (noise corpus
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

**Settings fixed before the count:** threshold 1.0 dB, window 2 s, hold 8 s, Q 4 s.
Amended before the count (next section): threshold 1.5 dB and four fixes. No change after
the count starts. If a line fails, the miss is explained with a trace and
brought to Facundo before any change, merge or beta.

**Unseen draws:**

* F4: corpus seeds 4 and 5, beta.26 run on the same clips.
* Harness lines: scenario seeds + 52700 (seeds +50000, +50500 and +51300 are seen; the
  harness steps seeds by 1000, so these sets never meet).
* I3: the same harness draws, beta.26 beside it.

## Amendments before the count (2026-12-26, approved by Facundo 18:10Z)

The pilot on seen draws (noise corpus seed 2, harness seeds +50000, +50500 and +51300) found
the design as written holding a clean channel too long under a pumping AGC: 362 s past 8 s on
seed 2, against beta.26's 186 s. Four fixes and a higher threshold were needed. Each is in
`core/aetherd/src/shape.rs`, named there.

* **A1, a rise of the whole band.** When the quietest reference bins rise with the channel
  (an AGC letting go, a noise step), the reading takes that rise out once it stands
  `REBASE_DB` (1.5 dB) over its value on quiet.
* **Reference bins near the channel's level.** A reference bin counts only if its level on
  quiet is within `FILTERED_DB` (15 dB) of the channel's: bins at the radio's filter skirts
  move with the gain by other amounts.
* **A2, relearn after a 6 dB rise.** A rise of the whole band of `RELEARN_DB` (6 dB) or more
  within the window, the channel risen no more than 6 dB over it and no gain cut read, means
  the levels on quiet were learned under a cut: the offset is learned again, the shape kept.
* **A3, the shape follows quiet.** While nothing holds the channel and no gain cut is read,
  each bin's level on quiet follows the band: a running mean, then a 30 s EWMA
  (`FOLLOW_S`). The channel's offset is the median of the last 20 s of quiet (`QUIET_S`).
* **A4, the gain from the upper quartile.** The gain is the upper quartile of the reference
  bins (never above 0 dB), not their median: a signal that leaves some bins (FT8 between
  slots) pulls a median down and reads as a cut.
* **Threshold 1.5 dB.** On the seen draws 1.0 and 1.5 dB gave the same harness results; 1.5 dB
  cut the false holds on seed 2 from 362 s to 161 s (beta.26 186 s).

Tried and dropped: a fast check of the last 0.2 s (6 dB over quiet holds 1.5 s) caught one
near-only draw but added false holds when an AGC let go between FT8 slots (161 to 315 s).

**One more counting rule (Facundo, 2026-12-26 18:10Z).** A try that begins within 0.5 s of the
start of the other signal it overlaps is listed apart, not counted (`judge.py`, `too_early`).
The radio delivers audio 0.25 s late and keying takes more, so the station decided before any
of that signal reached it. Seen draw s54504 (near-only) is such a try: the other station keyed
0.35 s before the call went on the air.

**Expected limit, from the seen draws:** I3 (a wide station at -3 dB) 4 to 5 of 10 draws
counted, as the known limit above says.

## The count on unseen draws (2026-12-26, build 1a8aafc0)

Harness seeds +52700 and noise corpus seeds 4 and 5, none seen before. Nothing changed during the count.

| Line | Result | Verdict |
|---|---|---|
| I1 (VARA 2300, VARA 500, PACTOR) | 0 of 60 counted | pass |
| I2 near end only | 1 of 30 counted (s73904: a try 1.5 s into a burst after 7.67 s of quiet) | fail |
| I3 weak station | 18 of 30 counted; beta.26 on the same draws 21 of 30 | reported, not a gate |
| I4 steady signal | 2 of 20 counted (held 25 s and 208 s, then called into it) | fail |
| I5 third Aether session | 6 of 20 at 2300 Hz, 3 of 20 at 500 Hz; every 2300 Hz try 1.6 s into the other session's closing identifier | fail |
| I6 FM Aether | 0 of 20 counted | pass |
| I6 FM packet | 0 counted, all 20 listed apart as too early (the script starts the call and the packet session together) | open with Facundo |
| F1 | median 0.31 to 0.33 s on noise and crashes; AGC carrier 2 of 20 never called in 300 s | fail |
| F2 | 13 releases 8.4 to 9.3 s; the other 7 tries came after 8 s of quiet | pass |
| F3 FT8 outside | median 5.25 s against 5 s | fail |
| F4 | seed 4 211.7 s against beta.26 181.3 s; seed 5 319.8 s against 182.5 s (D-crashes-mid 144 s: crashes pump the AGC 15 to 30 dB) | fail |
| N2 ARSFI g1/g1b/g1s | 9 of 9 | pass |
| N1, N3 | not run | |

The shape reading at 1.5 dB with A1 to A4 does not meet the agreed lines.
