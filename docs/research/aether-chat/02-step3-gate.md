# Aether Chat step 3 gate: precedence and a two-hour exercise

*Written 2026-12-18. The gate for step 3 (precedence pacing, operator acknowledgements, forms, incidents and the log export), run on the scenario harness before step 4 was built on it.*

## Result

The gate passes. An emergency written behind 5 kB of routine lines went in the sender's next transmission in 20 of 20 draws, and the two-hour exercise ran 7221 s of air with no collision, seventeen rounds, and every export holding the journal.

## Emergency behind a backlog

`bench/scenarios/chat/80m-chat-emergency-500.toml` and `40m-chat-emergency-2300.toml`: station a calls b and writes 120 routine lines (about 5 kB); 20 s later it writes one emergency. The bar, set before the runs: the emergency in the first transmission a begins after it was written, every routine line delivered once and in order, in at least 19 of 20 draws.

All 20 draws (ten at each bandwidth) passed. The emergency went first in every one, because the service hands the engine one transmission's worth at a time in precedence order (ADR-0157), so nothing queued ahead of it is already committed to the link.

## The two-hour exercise

`bench/scenarios/chat/80m-chat-exercise-2h-500.toml`: W4ODA (tactical EOC) and KK4ODA (tactical SHELTER-2) on 80 m at 500 Hz, ITU Moderate at +6 dB, offset 2 Hz, seed 313. Each round both stations write six lines, a calls b, the twelve lines cross, a disconnects, and both export the log as CSV. Seventeen rounds.

The bar: no collision; after every round each export holds every message of the journal once, with its time, state and exercise; memory, open files and threads flat.

| Measure | Result |
|---|---|
| Air | 7221 s |
| Collisions | 0 (no radiated, VOX or guard overlap) |
| Rounds | 17 of 17 connected, 12 messages each |
| Calls | 8.1 to 11.4 s |
| Exports | matched the journal after every round, 204 rows each at the end |
| Chat's own bytes | 17.9 % of the air |
| Overhead per round | 26.0 to 30.1 % (records, greeting, receipts) |
| Memory | W4ODA 35 to 36 MB, KK4ODA 34 to 40 MB |
| Open files, threads | 7 to 7, 5 to 5 at both |

The overhead is the ACP records' own framing, the greeting at the session's start, and the receipts. It falls from 30.1 % in the first round to about 26 % once the greeting is a small share of each round.

## Verdict

Precedence holds an emergency ahead of a backlog at both bandwidths, and two hours of exercise traffic leave the journal, the export and the daemons' resources as they should be. Step 4 was built on this build.
