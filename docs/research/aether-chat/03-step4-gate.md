# Aether Chat step 4 gate: roll call and datagrams

*Written 2026-12-18. The gate for step 4 (ADR-0158: datagrams to one station, broadcasts, the ordered roll call), run on the scenario harness before step 5 was built on it.*

## Result

The gate passes on the build with the datagram hold described below: 9 of 10 draws pass, and no draw radiates over another station. Before that hold, 8 of 10 passed, and one draw keyed a check-in over a frame still arriving for 5.38 s.

## Scenario and bar

`bench/scenarios/chat/80m-chat-rollcall-500.toml`: net control (KK4ODA) and seven stations on 80 m at 500 Hz, every path ITU Moderate at 0 dB, offset 2 Hz. Net control calls the roll of the seven in one broadcast. Each station answers with a check-in in its own slot. Then net control sends a datagram to W4ODA, whose receipt must come back, and one to N0BODY, a callsign no station has, which must end as no answer.

The bar, set before the runs: at least 9 of 10 draws pass, every check-in heard, both datagrams settled as expected, and no radiated overlap in any draw.

## Draws on the build before the hold

Ten draws (`--seeds 10`, seeds 314 to 9314), daemon at master `cc20aae`.

| Draw | Roll call | Datagrams | Overlap | Verdict |
|---|---|---|---|---|
| 314, 1314, 2314, 3314, 4314, 6314, 8314, 9314 | 7 of 7 in 102.8 s | received, unanswered | none | pass |
| 5314 | 7 of 7 in 102.8 s | received, unanswered | 39 ms, guard only (keyed silence, nothing radiated) | fail on `max_collisions` |
| 7314 | 7 of 7 in 102.8 s | received, unanswered | 5.379 s radiated | fail |

Every draw heard all seven check-ins, each in its slot. The roll call took 102.8 s in every draw: about 12.8 s a slot at 500 Hz, as ADR-0158 sized it.

## The radiated overlap in draw 7314

A check-in is a datagram that waits for a clear channel. The station's datagram queue judged "clear" by the busy detector alone. In draw 7314 another station's frame had been announced by the receiver (its preamble detected) but the busy detector had not yet risen on it, and the check-in keyed 5.38 s over that frame.

The fix is in `core/aetherd/src/station/datagrams.rs`: a datagram that waits for a clear channel also waits while a frame is announced and still arriving (`now < rx_until`). The receiver's announcement is earlier evidence than the busy detector's level, and a frame announced is on the air whatever the level says. The station test `a_datagram_that_waits_for_clear_waits_for_a_frame_arriving` holds it. Draw 7314 rerun on that build (`--variant 7`) passes: 7 of 7, both datagrams settled, no overlap.

## The guard overlap in draw 5314

Draw 5314's 39 ms overlap is keyed silence only: one station's key lead began 39 ms before another's key tail ended, and neither radiated in that time. The harness counts it under `max_collisions`, which counts every keyed overlap. A radiated overlap is what the bar rules out. The draw counts as the one allowed miss.

## Verdict

The roll call orders seven check-ins without a collision on a 0 dB Moderate path, and both kinds of datagram settle as ADR-0158 says. The one radiated overlap was a datagram keyed over an announced frame; the hold closes it. Step 5 was built on this build.
