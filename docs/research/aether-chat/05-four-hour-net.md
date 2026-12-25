# Aether Chat: the four-hour net

Status: criteria written 2026-12-25, before any run. Results follow below them.

The four-hour net (`bench/scenarios/chat/80m-chat-net-4h-500.toml`, ADR-0162 §5) is step 6's
last gate. On 2026-12-19 it stopped at 4497 of its 15600 s of air (`04-gates-5b-6.md`): the
channel server ran all 42 paths on one core, at about 0.6 times real time.

## The channel server's paths in processes of their own

`tools/channel_server.py --workers N` (and `session_matrix.py --channel-workers N`) forks N
processes after the paths are made and gives each a share of them. Each path keeps its own seeds
and state, so where it runs changes nothing it computes. The server sums the outputs in the order
it always has. With no `--workers` the server works as before.

Checked before trusting it, with the server's tick driven by scripted transmissions (random
bursts from random stations, a station moved off the dial, an outage) and every block each
station hears hashed:

| Scenario | Stations | Every block heard | Server's account |
|---|---|---|---|
| `chat/80m-chat-net-4h-500` | 7 | identical | identical |
| `40m-good-2300-rtty-crashes` | 2, with QRM and crashes | identical | identical |
| `40m-hidden-vara-2300` | 3, one path not heard | identical | identical |
| `fm/digipeater/fm-digi-chat` | FM, hidden legs | identical | identical |

The 7-station net's tick alone, no daemons: 1.03 times real time in one process, 1.70 with 2
workers, 2.25 with 3, 2.19 with 4 (four cores).

## Pass criteria

Set from the scenario's `[expect]` and the measures `04-gates-5b-6.md` reported for the one-hour
net. One run, seed 616 (the scenario's own), aetherd built from master `8575831`
(0.3.0-beta.28), the channel server with 3 workers.

| | Criterion | Pass line |
|---|---|---|
| C1 | Collisions | 0, and no radiated, VOX or guard overlap, no dial fault |
| C2 | Harness invariants | none broken (no daemon exit or panic, no key held over 32 s) |
| C3 | Rounds run | all 12 rounds' steps run within the 15600 s of air |
| C4 | Roll calls | each of the 12 answered by 6 of 6 |
| C5 | Net table | agrees with net control's journal at all 12 checks |
| C6 | Net table filled | at every check: 6 rows, 6 with a status, 1 with a task, 6 acknowledged the bulletin |
| C7 | Exports | 12, each holding the journal |
| C8 | Daemons' resources | from the first round's end to the last, every daemon: memory +50 MB at most, open files +10, threads +2 |

A miss on any line is reported as a miss. C4 and C6 are this document's additions: the harness
judges only the last roll call (`roll_answered`), and its net check passes an empty table, so
both are read from the run's own lines (`roll call N of 6`, `net check N: …`).

Before the long run, a one-round copy of the net runs on the server as it was and on the server
with 3 workers. The harness takes its steps by the air clock read in wall time, so two runs are
two draws, not copies: they are compared on C1 to C8 and on air time, and the bit-for-bit check
above is what says the channel is the same.
