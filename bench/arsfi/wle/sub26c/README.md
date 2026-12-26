# Our own run of ARSFI's Appendix A screen, Aether 0.3.0-beta.26

These are the trial records of run `sub26c` (2026-12-24, 03:57 to 23:10 UTC), our own run of the
software screen in Appendix A of ARSFI's *Winlink HF Modem Acceptance Standard* (3 Dec 2026).
The build was submitted to ARSFI with these results on 2026-12-26. ARSFI has neither run nor
accepted Aether.

## Bench

- One Windows PC, two scratch copies of Winlink Express 1.8.5.0 (KK4ODA and WD5EMA) in a
  peer-to-peer session, each on its own `aetherd` over the VARA-compatible host port.
- The two daemons joined by `ionos-stream` (a port of Ion HF's IONOS channel), the WGN, MPG and
  MPP profiles, a 300 to 3300 Hz band-pass. No radios and no sound cards: a simulated channel.
- The frozen build at both ends: `aetherd.exe` of 0.3.0-beta.26, SHA-256
  `70dc3967…47f8`. The driver is `../submission.ps1`, the verdicts `../verdict.py`.

## Files

| File | Trials |
|---|---|
| `sub26c-check.csv` | 2, the clean check at WGN +30 dB |
| `sub26c-speed.csv` | 45, Path A: 120,000 bytes, 5 trials at each of 9 points |
| `sub26c-weak.csv` | 40, Path B: 32,000 bytes at 0 dB, 20 on MPG and 20 on MPP; the first 5 of each are the screen |
| `sub26c-wgn0.csv` | 5, WGN at 0 dB, recorded as Appendix A asks |
| `invalid-sub26-sub26b.csv` | the two earlier attempts, declared invalid: a Winlink Express registration window opened before trial 2's call; the cause is not proven |

All 92 valid trials delivered their file whole (SHA-256 checked), with no automation fault, a
clean teardown, and no clipping, starved audio or collision.

## Results

Path A, goodput in bytes a minute against the standard's target:

| Profile | +20 dB | +25 dB | +30 dB | Points met |
|---|---|---|---|---|
| WGN | 38,631 of 44,000 (miss) | 46,231 of 44,000 | 49,532 of 44,000 | 2 of 3 |
| MPG | 26,134 of 23,650 | 34,519 of 31,350 | 40,018 of 41,250 (miss) | 2 of 3 |
| MPP | 26,125 of 24,200 | 31,430 of 26,400 | 35,173 of 37,400 (miss) | 2 of 3 |

The screen asks for 2 of 3 points a profile, so Path A passes. The three misses are 12 %, 3 % and
6 % under their targets.

Path B at 0 dB (the screen asks for 4 of 5 delivered and 1,500 B/min):

| Profile | Screen, first 5 | Our 20-trial extension |
|---|---|---|
| MPG | 5 of 5, 1,621 B/min | 20 of 20, 1,689 B/min |
| MPP | 5 of 5, 1,753 B/min | 20 of 20, 1,582 B/min (slowest trial 1,280) |
| WGN | recorded: 5 of 5, 4,068 B/min | |

The 20-trial extension mirrors the line ARSFI's own hardware test uses (18 of 20, 1,500 B/min
pooled). MPP clears it by 5 %.

## Section 4: B2F through an isolated test gateway

On 2026-12-25 the same build carried 35 counted Winlink (B2F) sessions through a scratch RMS
Trimode gateway and a radio-only RMS Relay with no Internet, on MPG at +20 dB: 5 each of a clean
send, a clean receive, both ways, the channel cut while sending, cut while receiving, the client
killed, and the gateway program killed. 33 delivered. 2 did not (both "client killed"): the
message stayed whole in the restarted client's Outbox, and none was corrupted, lost or delivered
twice. Every one of the 36 valid sessions ended gracefully. In those two, Aether at the client
held the dead session for about 70 s, the restarted Winlink Express cancelled its new call on the
busy channel, and the bench driver did not call again. The driver was fixed afterwards, and an
extra session of that kind delivered in 194 s; it is reported apart, not as a substitute.

## Limits

- A simulated channel on one PC. ARSFI's own test runs on hardware, where the results may differ,
  and the MPP margins are small.
- How ARSFI sets 0 dB on its bench has not been asked.
- The same build at both ends.
- Section 4's 99 % occupied bandwidth and gateway demonstrations are not in this run. They were
  measured apart: [`../../obw-beta26.json`](../../obw-beta26.json) and
  [`../../gateway/`](../../gateway/README.md).
