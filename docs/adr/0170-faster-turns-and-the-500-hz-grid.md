# ADR-0170: Shorter answers, longer transmissions and the grid at both bandwidths (link protocol 14)

- Status: accepted (2027-01-01), built; released in 0.3.0-beta.45 with two 500 Hz misses the author
  accepted (*Results*)
- Deciders: KK4ODA
- Evidence: `docs/research/weak-signal/02-overhead.md` §13–§16 (branch `claude/project-thread-fsbdtw`),
  `docs/research/weak-signal/03-reply.md`, `docs/research/narrow-speed/00-brief.md`

## Context

Three weak-signal studies and the 500 Hz speed study each found a gain in how a session spends
its air, and each was measured on a bench-only build behind a switch (02-overhead.md §15, §16).
On the lockstep harness, paired by seed against beta.40:

* at 2 300 Hz, MPG 0 dB ×1.57 and MPP 0 dB ×1.41, no judged point under ×0.966, WGN +20 to +30
  ×1.03 over three callsign pairs, flutter unchanged, no radiated overlap (§15.1);
* at 500 Hz, WGN +30 ×1.93, MPG +10 ×1.33, MPP 0 ×1.11, MPP −10 ×1.00, every weak scenario
  completes every draw, survival as beta.40, no radiated overlap (§16.3).

Facundo chose to build it for release (2027-01-01 01:55Z) as a link protocol bump (02:48Z): every
station gets all of it, and a station of protocol 13 or earlier cannot connect to one of 14.

## Decision

Link protocol 14. In every session of two protocol-14 stations:

1. **The reply frame** (study 3, `03-reply.md` §12). On the 2 300 Hz air every floor control frame
   of a session except the identification frames and the acceptance is R1, the floor's control
   frame with its data at 100 Bd (tone100-control, 1.52 s against 3.22 s).
2. **Longer transmissions.** Up to 15 data frames on the 2 300 Hz air (`LONG_MAX_DATA`; the
   count's four bits end at 15) and 12 on the 500 Hz air (`FAST_MAX_DATA`, the fast control-frame
   format there too, ADR-0165).
3. **The grid** (study 2c, 02-overhead.md §13–§14; the 500 Hz part, §16). The receiver reads the
   Doppler spread of the first OFDM data transmission it hears; at 3 Hz or less it asks for the
   grid with the wish bit, and the sender then sends each rung that has a twin on the grid
   layout: rungs 7–16 of the 2 300 Hz air on `GRID12`, rungs 5–14 of the 500 Hz air on
   `NARROW_GRID`, and two 500 Hz rungs that only the grid has, 15 and 16 (256-QAM ¾ and ⅞). A
   twin is named by its own chip sequences, which a receiver looks for only after its station
   asked for the grid. Above 3 Hz the session keeps the long layout.
4. **The rate controller at 500 Hz.** From a tone-floor rung it tries the OFDM rung above valued
   highest by its estimate, not only the next one; and while its choice is a floor rung it prices
   an OFDM rung with at most 6 data frames a transmission, today's room (§16.2).
5. **A station that left a session** keeps reading and answering the other station's frames in
   that session's terms (R1, the long rooms) until its leave is over, as ADR-0098's fix (beta.42)
   does for the fast format.

The bench switch (`AETHER_LAYOUT`), the capability bits the bench build used to offer each part,
and the study's words (`d12`, `reply`, `narrow`, `jump`, `room12`, `twin7`) go. The configuration's
schema rises: a 500 Hz `max_mode` of 14 becomes 16.

## Gates

Written before the build (the author's rule of 2026-12-23). Each is judged on the release build
against the current release, paired by seed on the lockstep harness unless named.

1. **Model and port agree.** The PHY vectors carry every new frame (R1, each twin, rungs 15 and
   16 at 500 Hz) and the granted vectors sessions with the reply frame, the long rooms, the grid
   at both airs and a station leaving such a session; the port replays them input by input. CI
   green on all its jobs.
2. **The 2 300 Hz deciding points:** MPG 0 and MPP 0 ×1.10 or more; WGN +20, +25, +30 ×0.97 or
   more; five seeds.
3. **The 500 Hz points:** WGN +30, MPG +10, MPP 0 ×1.10 or more; MPP −10 ×0.97 or more; five seeds.
4. **Weak end and survival:** the scenarios of 02-overhead.md §16 P2 and P3, three draws: no
   scenario completing fewer draws than on the current release; air within ×1.25 on survival.
5. **The nightly's scenario set,** one draw: every scenario the current release passes, passes.
6. **No radiated overlap** in any run.
7. **Protocol 13 refused and said so**: a call between a protocol-13 and a protocol-14 station is
   ignored with the mismatch banner, both ways (`note_version`).
8. **Occupancy measured:** `tools/make_occupancy.py` regenerates the table with the new rungs and
   frames; every 500 Hz rung at most 709 Hz by the 26 dB measure (the 99 % width of the 500 Hz grid,
   498–510 Hz, accepted by the author on 2027-01-01).

The speed figures of gates 2 and 3 are the lockstep harness's; the open benchmark's real-time
reading comes when the author resumes it.

## Results

Measured on 2027-01-01 against 0.3.0-beta.44 (link protocol 13) on the lockstep harness, paired by
seed, noise set from each build's clean-path level and held fixed; B/min is the median goodput in
the 600 s window.

1. **Model and port agree.** The PHY and granted vectors replay input by input; the core's tests
   and clippy pass. CI judges the rest on the pull request.
2. **2 300 Hz, pass.** MPG 0 ×1.656, MPP 0 ×1.249, WGN +20 ×1.035, +25 ×1.035, +30 ×1.031.
3. **500 Hz, two misses.** Five seeds a point, and five fresh ones more where a point missed:

   | Point | This build | beta.44 | Ratio | Line |
   |---|---:|---:|---:|---:|
   | WGN +30 | 10,408 | 5,387 | ×1.93 | ×1.10 |
   | MPG +10 | 3,415 | 2,431 | ×1.41 | ×1.10 |
   | MPP 0 | 775 | 780 | ×0.99 | ×1.10 |
   | MPP −10 | 388 | 404 | ×0.96 | ×0.97 |

   The bench build of 02-overhead.md §16.3 gets 784 at MPP 0 on the same ten seeds, so the port
   lost nothing: §16.3's ×1.11 on five seeds was a draw. At MPP −10 the floor jump's tries cost
   the air: 10 tries at rung 5, none decoded, and 153 rung-3 frames against 124 at the same decode
   rate. On that path the station lives on the tone floor, and the OFDM rungs never carry more.
   The author accepted both misses (2027-01-01).
4. **Weak end and survival, pass.**
5. **The nightly's set, pass.** Two scenarios failed one draw on this build:
   `80m-agc-carrier-outside-500` (seed 31, a draw that fails on either build in other runs) and
   `80m-trimode-scans-two-bands-busy-2300`; on three draws the latter passes 3 of 3 here and 1 of
   3 on beta.44.
6. **Two radiated overlaps,** in `40m-scanning-gateway-unread-dial-2300` (1.075 s) and
   `40m-wle-program-callsign-2300` (0.455 s). beta.44 has the same two on the same draws; none in
   gates 2 and 3.
7. **Pass.** A protocol 13 and a protocol 14 station each ignore the other's call and say so.
8. **Pass.** The 500 Hz rungs measure at most 697 Hz. The 2 300 Hz air's reply frame R1 measures
   2,027 Hz, and a floor session's control frames are R1: near a segment edge a wide station no
   longer runs the fast tones alone, and under the power reading of §97.3(a)(8) a wide automatic
   station has no frame to answer with outside the §97.221(b) segments. The 500 Hz air keeps its
   tone rungs there.

## Consequences

Every station must update to talk to one that has. The release notes open with "Update
required" (`tools/protocol_notice.py`) and the shell's `LINK_PROTOCOL` is 14.
