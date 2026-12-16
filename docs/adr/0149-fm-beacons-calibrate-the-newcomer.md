# ADR-0149: FM beacons calibrate a station that has never had a session

**Status:** accepted, 2026-12-12 (the author's choice: a ladder ahead of each beacon). This is
the architecture review's decision D5, network calibration in beacons, in the first FM release
(Phase D, step 10.4).

## 1. Context

Calibration (ADR-0117) finds a station's level from the far station's report on a ladder sent
ahead of a call try or an acceptance. A station that has never had a session has no report.
Its beacons, datagrams and alerts then go at the default level (−6 dB of the drive), which
may sit far over its limiter's knee or far under it. The review called this gap 4.

## 2. Decision

### 2.1 Every FM beacon has a ladder ahead of it

On the FM air a beacon goes with Stage 1's ladder ahead of it: 11 steps of 3 dB, 2.75 s,
centred on the level now. This is the same signal a call try carries. A beacon's ladder never
goes louder for being unanswered, since nobody answers a beacon. HF's beacons are unchanged.

### 2.2 The beacon's level section

After the position (ADR-0142), a beacon body may carry a level section:

| Bytes | Field |
|---|---|
| 1 | precision 0 (no position), only when the beacon states no position |
| 1 | tag 1 |
| 1 | the ladder's middle step, dB of the sender's drive, half decibels, signed |
| 1 | n, the stations named (at most 3) |
| 4 × n | each station: 2 bytes, the low 16 bits of the CRC-32 of its packed callsign; 1 byte, the level it is heard best at (dB of its own drive, half decibels, signed); 1 byte, the SNDR there (whole dB, signed) |

The newest stations heard go first. When the body would not fit the beacon's frame, the oldest
are left out. A reader of ADR-0142 reads the same position and stops there. For a body with no
position, precision 0 is one such a reader does not know, so it reads no position.

### 2.3 What a hearer does

- **Judging the ladder.** A station judges the ladder ahead of every beacon it hears, as it does a
  call try's. It keeps the sender's best level (the beacon's middle step plus the judged offset)
  and the SNDR there, for an hour. That judgement is not reported in any control frame.
- **A beacon that names this station.** It sets this station's level to the named level, kept
  1.5 dB under the ceiling for the probe.
- **A session's report wins.** A beacon's level never replaces a session's report, and a
  session's report replaces a beacon's.

### 2.4 An FM beacon states no bandwidth

On FM, the capability byte's bits 1 and 2 are the symbol rate (ADR-0119 §2.3). An FM beacon
leaves them at 0, which is 2000 Bd. A station on the FM air reports no bandwidth for a beacon
heard. Before this decision an FM beacon could not be made at all: 2400 Hz has no bandwidth
code.

## 3. What this removes

- Gap 4 for every station named in a beacon it hears: its first broadcast goes calibrated.

## 4. What it adds

- 2.75 s more air for each FM beacon. Beacons repeat every 10 minutes at most, so that is under
  0.5 % of the channel.
- Up to 15 bytes in the beacon body.
- Two methods on the air boundary: `beacon_levels` and `heard_beacon`.

## 5. Checks

- `frames.rs`: the section reads back after each kind of position, or none. An older reader
  reads the same position. A cut section says no levels.
- `tests/fm_air.rs` `beacons_calibrate_two_stations_that_never_called`:
  1. A beacons. Nobody is calibrated.
  2. B beacons, naming A. A is calibrated between −30 and −14 dB under a −12 dB limiter.
  3. A beacons again, naming B. B is calibrated too.
  4. No two transmissions overlap.

## 6. Not done

- **Per-peer and per-radio profiles** (ADR-0118). Only one level is kept. A later beacon from
  another station that names this one replaces the level, whoever sent it.
- **On the air.** None of this has run with radios.
