# Winlink Express on Appendix A's speed screen, 2026-12-22

0.3.0-beta.24 with Winlink Express 1.8.5.0 as the client meets A3's speed target at two of the
three SNRs on every channel: WGN at +25 and +30 dB, MPG and MPP at +20 and +25 dB. That is one
trial a point, where the screen asks for five. The same morning 0.3.0-beta.22 had reached 27,650
B/min on WGN at +30 dB, where beta.24 reached 50,600.

## 0.3.0-beta.24, nine points

120,000 B from KK4ODA to WD5EMA. Time runs from Winlink Express's `CONNECT` to the message in the
receiver's folder. The set-up is the one under *Set-up*, below, with the daemons built from
`3885e263` and the noise set for each point (`wle/drive.py NAME MODE SNR`).

| Channel | S:N | Target, B/min | Time | B/min | Against the target |
|---|---|---|---|---|---|
| WGN | +20 | 44,000 | 185.4 s | 38,830 | misses, -12 % |
| WGN | +25 | 44,000 | 157.0 s | 45,870 | meets, +4 % |
| WGN | +30 | 44,000 | 142.4 s | 50,600 | meets, +15 % |
| MPG | +20 | 23,650 | 266.5 s | 27,015 | meets, +14 % |
| MPG | +25 | 31,350 | 205.2 s | 35,080 | meets, +12 % |
| MPG | +30 | 41,250 | 186.3 s | 38,650 | misses, -6 % |
| MPP | +20 | 24,200 | 256.4 s | 28,080 | meets, +16 % |
| MPP | +25 | 26,400 | 232.4 s | 30,980 | meets, +17 % |
| MPP | +30 | 37,400 | 197.1 s | 36,530 | misses, -2 % |

What the channel and the link did:

| Point | S:N measured, data's way | The other way | Data rungs | Blocks | Sent again |
|---|---|---|---|---|---|
| WGN +20 | 20.32 dB | 19.77 dB | 21 to 23 | 131 | 4 |
| WGN +25 | 25.39 dB | 24.76 dB | 20 to 25 | 110 | 1 |
| WGN +30 | 30.41 dB | 29.75 dB | 23 to 25 | 101 | 0 |
| MPG +20 | 20.41 dB | 19.73 dB | 20 to 21 | 162 | 37 |
| MPG +25 | 25.88 dB | 23.92 dB | 21 to 22 | 147 | 2 |
| MPG +30 | 29.88 dB | 28.95 dB | 22 to 23 | 123 | 10 |
| MPP +20 | 20.29 dB | 20.53 dB | 20 to 21 | 165 | 23 |
| MPP +25 | 25.38 dB | 24.94 dB | 20 to 23 | 137 | 33 |
| MPP +30 | 30.22 dB | 29.58 dB | 21 to 23 | 133 | 8 |

The rungs are the bulk of each session's; most opened with one to three frames lower down.

- Every attachment arrived whole, its SHA-256 the file's.
- No trial clipped at either station, overlapped on the air, or lost captured audio.
- The acceptance came 8.2 s after `CONNECT` in every trial, and Winlink Express wrote its message
  17 to 21 s after `CONNECT`. The sender's program sent `DISCONNECT` 6.6 to 6.9 s after delivery,
  and both stations' Morse identifiers went last.
- The median point ran 5 % under the scenario harness's for the same build
  (`link_speed.py`; +7 % to -10 % a point). MPG +30 and MPP +30 passed there by 4 % and 1 %, and
  miss here.
- The S:N sits within 1 dB of the set point in the data's direction. The return direction of MPG
  +25 and MPG +30 is 1.08 and 1.05 dB under it: it is measured over a few seconds of short answers,
  so one fade moves it.

Departures from Appendix A: one trial a point and not five, one direction only, and a call placed by
hand. A tenth call (`mpp30-24-1`) went out with an empty outbox, closed after 14 s with nothing
to send, and is not counted; `mpp30-24-2` is that point.

Each trial's scenario, channel report, ports and arrival record are in `wle/<point>-24-<n>`;
`wle/figures.py` reads the figures out of a whole run folder, logs and recordings included. Those
folders are on HAM-MiniPC in `C:\Dev\AetherBench\arsfi-wle\runs24\wle`.

## 0.3.0-beta.22, WGN at +30 dB

0.3.0-beta.22 with Winlink Express 1.8.5.0 as the client delivered 120,000 B within 10 minutes
in both directions on WGN at +30 dB, at 27,650 and 27,120 B/min. That is 63 % of A3's WGN target
of 44,000 B/min, so the point does not qualify. Every data frame went at rung 19 (QAM64 5/6) and
decoded at its first copy: the link ran at its top rate all session and lost nothing. What
stands between this and the target is the waveform's top rate, as the gap analysis found.

These were two trials, not the screen's five a point. They check one thing BASELINE.md could not:
whether ARSFI's named client paces itself on `BUFFER` the way Pat does. It does not.

### Set-up

- Two scratch copies of Winlink Express 1.8.5.0 (`C:\Dev\AetherBench\arsfi-wle\rmsx-a` as KK4ODA,
  `rmsx-b` as WD5EMA, copied from the 2026-10-07 P2P bench), each on its daemon's VARA HF host port
  in Vara HF P2P, bandwidth 2300, the VARA program a no-op stub with auto-launch off. Driven by hand.
- Two `aetherd` from `ab65b60` (0.3.0-beta.22), started by `wle/drive.py` through the scenario
  harness: the `ionos` path each way at WGN, the noise set for +30 dB against the OFDM frames from
  `calibration.json`, `realtime = true` (Winlink Express's timers are wall-clock), compression off,
  the host trace on.
- One message per trial, Send as *Peer-to-Peer Message*, with one 120,000-byte random attachment
  (`.dat`: Winlink refuses `.bin`). `wle/watch.py` watched the receiver's `Messages` folder and
  checked the attachment's SHA-256 against the file sent.
- Time runs from Winlink Express's `CONNECT` in the caller's host trace to the message file in the
  receiver's folder.

The runs' scenario, channel report, ports and arrival record are in `wle/a_to_b` and `wle/b_to_a`.
They were taken with an earlier `drive.py` that wrote to `C:\Dev\AetherBench\arsfi-wle` and chose
its ports at random; the copy here writes under `runs/wle` and pins the ports.

### Results

| | a to b | b to a |
|---|---|---|
| `CONNECT` | 15:10:00.3Z | 15:21:01.9Z |
| Message in the receiver's folder | 15:14:20.8Z | 15:25:27.4Z |
| Elapsed | 260.4 s | 265.5 s |
| Attachment | 120,000 B, SHA-256 matches | 120,000 B, SHA-256 matches |
| Rate | 27,650 B/min | 27,120 B/min |
| S:N measured, the data's direction | 30.23 dB over 200.9 s of signal | 29.95 dB over 195.8 s |
| S:N measured, the other way | 29.83 dB over 19.0 s | 31.68 dB over 26.5 s |
| Receiving modem's reading (`SN`) | median 27 dB (16 to 29) | median 27 dB (20 to 29) |
| Data frames sent, at rung 19 | 167 of 169, all first copies | 163 of 170, all first copies |
| How it ended | KK4ODA's program sent `DISCONNECT` 7 s after delivery | WD5EMA's program sent `DISCONNECT` 6 s after delivery |

No clipping and no overlap on the air in either trial. In the second trial KK4ODA placed the call
again (its session window still held WD5EMA), so WD5EMA's message crossed as the called station's
outbox, 19.4 s after the call. Timed from WD5EMA's write of it (15:21:21.3Z) it took 246.1 s.

### Winlink Express and `BUFFER`

Winlink Express does not pace itself on `BUFFER`, calling or called. Each sender wrote its whole
B2F block in one go (`BUFFER 121419`, `BUFFER 121424`) and then only read the count fall, about
4,374 B a step, to 0. It wrote nothing more until `FQ`. So the interface fault BASELINE.md found
with Pat does not touch ARSFI's own client, and the link carried 4.8 times Pat's 5,701 B/min on the
same path.

### What it leaves

At rung 19 the link carried 3,690 bit/s of attachment on a path that lost no frame. A3's WGN
target is 5,867 bit/s. The top rung's own rate is under that before any turnaround or header, so
no change to the link's timing passes this point. The speed screen needed a faster top of the
2300 Hz ladder, which ADR-0164 and ADR-0165 are.
