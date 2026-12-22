# Winlink Express on Appendix A's speed screen, 2026-12-22

0.3.0-beta.22 with Winlink Express 1.8.5.0 as the client delivered 120,000 B within 10 minutes
in both directions on WGN at +30 dB, at 27,650 and 27,120 B/min. That is 63 % of A3's WGN target
of 44,000 B/min, so the point does not qualify. Every data frame went at rung 19 (QAM64 5/6) and
decoded at its first copy: the link ran at its top rate all session and lost nothing. What
stands between this and the target is the waveform's top rate, as the gap analysis found.

These were two trials, not the screen's five a point. They check one thing BASELINE.md could not:
whether ARSFI's named client paces itself on `BUFFER` the way Pat does. It does not.

## Set-up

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

## Results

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

## Winlink Express and `BUFFER`

Winlink Express does not pace itself on `BUFFER`, calling or called. Each sender wrote its whole
B2F block in one go (`BUFFER 121419`, `BUFFER 121424`) and then only read the count fall, about
4,374 B a step, to 0. It wrote nothing more until `FQ`. So the interface fault BASELINE.md found
with Pat does not touch ARSFI's own client, and the link carried 4.8 times Pat's 5,701 B/min on the
same path.

## What it leaves

At rung 19 the link carried 3,690 bit/s of attachment on a path that lost no frame. A3's WGN
target is 5,867 bit/s. The top rung's own rate is under that before any turnaround or header, so
no change to the link's timing passes this point. The speed screen needs a faster top of the
2300 Hz ladder.
