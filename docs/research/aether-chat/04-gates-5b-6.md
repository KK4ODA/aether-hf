# Aether Chat gates for steps 5b and 6, and the emergency gate measured

*Written 2026-12-19. The gates for step 5b (broadcast files with coded repair, ADR-0160) and step 6 (net control, ADR-0162), and step 3's emergency gate run again with a judge that reads the sender's recording.*

## Result

All three pass on the build of 2026-12-19. A file sent to five listeners reached all five in 3 of 3 draws, with repair air at 3.4 % of the first round's (bar 30 %). An emergency written behind 5 kB of routine lines went in the sender's next transmission with new data in 20 of 20 draws. A one-hour net with seven stations called three rolls, each 6 of 6, with no collision. The four-hour net (`bench/scenarios/chat/80m-chat-net-4h-500.toml`) ran 75 minutes of its air before the container's two-hour limit on a job stopped it; those five rounds were clean.

## Broadcast file to five listeners

`bench/scenarios/chat/80m-chat-castfile-500.toml`: net control sends 1,500 bytes to every station on 80 m at 500 Hz, ITU Moderate fading. Its five listeners hear it at +9, +6, +3, -3 and -8 dB, and a 40 s outage a minute into the first round takes the same pieces from all of them. The bar, set before the runs: every listener ends with the file whole, and the air keyed for repair stays under 30 % of the first round's.

The first runs failed one draw of three (seed 1515): two of five listeners whole. Two faults caused it:

- A listener that had not heard the seal asked for repair in the middle of the round, before the round's last pieces had come.
- Every listener drew its moment to ask from the same random state, so their repair requests went at the same moment and collided.

Now a listener stirs its random state with its own store and the time, waits out the round's reckoned end before it asks without a seal, and asks again 102 s after a repair request nothing answered, at a moment of its own within 21 s (ADR-0160 §3.1).

| Draw | Listeners whole | Time | Repair air | Collisions |
|---|---|---|---|---|
| seed 515 | 5 of 5 | 549 s | 3.4 % | 0 |
| seed 1515 | 5 of 5 | 549 s | 3.4 % | 0 |
| seed 2515 | 5 of 5 | 549 s | 3.4 % | 0 |

The three draws ended alike to the tenth of a second. The scenario's seed changes the channel's noise; the stations' own random draws come from their callsigns, and at these levels the noise changed no decode. Three draws therefore test less than the count suggests.

## Emergency behind a backlog

`bench/scenarios/chat/80m-chat-emergency-500.toml` and `40m-chat-emergency-2300.toml`: station a calls b and writes 120 routine lines (about 5 kB); 20 s later it writes one emergency. The bar: the emergency in the first transmission with new data that a keys after it was written, in at least 19 of 20 draws.

Step 3's write-up reported 20 of 20, but its judge could not fail (`02-step3-gate.md`, correction). The judge now reads the sender's recording. The daemon records a `framed` event, with the message's reference, when the link puts the message's last byte into a frame. The judge counts only the sender's transmissions that carried new blocks and were keyed more than 0.5 s after the emergency was written: a transmission is cut about 0.35 s before its key. The link delivers in order, so an emergency can still arrive after resends of frames lost before it; the gate is on the sending.

| Build | 80 m, 500 Hz | 40 m, 2300 Hz |
|---|---|---|
| Handed only in the last 0.5 s before the master's cut | 10 of 10 | 7 of 10 |
| Handed in the last 1.5 s, only the new room of the next transmission | 10 of 10 | 10 of 10 |

Two changes made it pass (ADR-0157 §2.8). The master cuts its next transmission at the end of the slave's slot, and records handed earlier sat in the link's queue ahead of an emergency written in between: the engine now says how long until that cut (`proceed_in`), and the chat hands records over only in the last 1.5 s before it. Then two of the three misses left had handed a whole transmission's worth while frames lost earlier were still to go again; those took part of the next transmission, and the rest of the routine lines went one transmission later, the emergency behind them. The engine now says how much new data its next transmission carries (`transmission_new_bytes`), and the chat hands no more. The third miss had been written 0.33 s before the key, after its transmission was cut.

The cost to the backlog was small: the 120 routine lines took 14 to 40 s after the emergency at 2300 Hz (3 to 42 s before) and 167 to 226 s at 500 Hz (144 to 200 s before). No draw had a collision.

## One-hour net

A one-hour copy of `bench/scenarios/chat/80m-chat-net-4h-500.toml`: net control and six stations on 80 m at 500 Hz. Each round net control calls the roll, sends a bulletin that asks for an acknowledgement, assigns a task, and exports the net table.

| Measure | Result |
|---|---|
| Air | 3035 s |
| Collisions | 0 (no radiated, VOX or guard overlap) |
| Roll calls | 3, each 6 of 6 in 90.5 s |
| Net table at each check | 6 rows, 6 with a status, 1 with a task, 6 acknowledged the bulletin |
| Exports | 19, 38 and 57 rows |
| Memory, files, threads | flat at every station (30 to 40 MB, 7 files, 5 threads) |

## Four-hour net, first 75 minutes

Run on 2026-12-19 with aetherd 0.3.0-beta.16 in the cloud container. The channel server carries all seven stations on one core (100 % of it, the daemons about 10 % each), so the air moved at 0.6 times real time. The container stops a background job after two hours, which ended the run at 4497 s of its 15600 s of air, with the harness's own end-of-run judgement not made. What the files left show:

| Measure | Result |
|---|---|
| Air | 4497 s of 15600 |
| Collisions | 0 (no radiated, VOX or guard overlap, no dial fault) |
| Roll calls | 5, each 6 of 6 acknowledged and checked in at net control |
| Bulletins | 5 sent, 5 acknowledged by each of the six stations |
| Tasks | 5 to WC4Y, each answered |
| Exports | 4 written (the fifth round's was due after the stop) |
| Memory, threads | 29 to 39 MB and 5 threads a daemon at 64 minutes of air |

At this speed the whole net takes about 7.5 hours of wall time, over both this container's two-hour job limit and the weekly's 5-hour `long` job, so the scenario moved from `long/` to `chat/`, where neither the nightly nor the weekly picks it up. Running it whole needs a faster channel server (one process per receiving station) or a machine that can keep a job alive 8 hours.

## Verdict

Broadcast files reach every listener with little repair air, an emergency now goes in the next transmission that can carry it at both bandwidths, and an hour of net control leaves the table, the exports and the daemons as they should be. Five rounds of the four-hour net ran clean; its last three hours have not been run. On 2026-12-25, with the channel server's paths in worker processes, all twelve rounds passed in 3 h 22 min of air, short of four hours; a paced four-hour rerun is in `05-four-hour-net.md`.
