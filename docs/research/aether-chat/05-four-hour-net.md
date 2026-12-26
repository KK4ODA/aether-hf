# Aether Chat: the four-hour net

Status: criteria written 2026-12-25, before any run. The first run passed all eight but simulated
3 h 22 min of net, short of the four hours ADR-0162 §5 asks for, so it does not meet the gate.
C9 and a paced rerun were added the same day; Facundo stopped the rerun ("the testing is
sufficient") and accepted the first run in place of the four hours.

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

C3 as first written set no length: the 12 rounds had only to finish inside the 15600 s budget.
ADR-0162 §5 asks for "a harness exercise of four hours", so a ninth line was added after the first
run and before the second:

| | Criterion | Pass line |
|---|---|---|
| C9 | Length | at least 14400 s of air from the first round's start to the last round's end |

A miss on any line is reported as a miss. C4 and C6 are this document's additions: the harness
judges only the last roll call (`roll_answered`), and its net check passes an empty table, so
both are read from the run's own lines (`roll call N of 6`, `net check N: …`).

Before the long run, a one-round copy of the net runs on the server as it was and on the server
with 3 workers. The harness takes its steps by the air clock read in wall time, so two runs are
two draws, not copies: they are compared on C1 to C8 and on air time, and the bit-for-bit check
above is what says the channel is the same.

## One round on both servers

`80m-chat-net-4h-500` with `repeat = 1`, the same daemon:

| | Server as it was | 3 workers |
|---|---|---|
| Verdict | PASS | PASS |
| Air | 1013.4 s | 1013.4 s |
| Wall | 1354 s (0.75 times real time) | 715 s (1.42 times real time) |
| Roll call | 6 of 6 in 90.5 s | 6 of 6 in 90.5 s |
| Net check | 6 rows, 6 with a status, 1 with a task, 6 acknowledged | the same |
| Export | 19 rows | 19 rows |
| Collisions | 0 | 0 |
| Keyings | net control 11, the others 2 to 5 each | the same counts, each within 60 ms |

The keyings differ by up to 60 ms because the harness lands a step a block or so apart from one run
to the next.

## The first run: 3 h 22 min

2026-12-25, 19:41 to 22:05 UTC, 8660 s of wall time for 12132 s of air (1.40 times real time).
All twelve rounds' steps ran in 12132 s of air, the whole net with its setup: 3 h 22 min. The
scenario's 15600 s is a budget, not a length. Each round's script ends with a fixed wait, and the
roll call allowed 400 s ended in 90.5 s, so a round took about 1010 s where the scenario's text
says every twenty minutes.

| | Criterion | Result | |
|---|---|---|---|
| C1 | Collisions | 0; radiated, VOX and guard overlap 0.0 s; no dial fault | pass |
| C2 | Harness invariants | none broken | pass |
| C3 | Rounds run | 12 of 12, in 12132 s of 15600 | pass |
| C4 | Roll calls | 12, each 6 of 6 in 90.5 s | pass |
| C5 | Net table | agreed with the journal at all 12 checks | pass |
| C6 | Net table filled | every check: 6 rows, 6 with a status, 1 with a task, 6 acknowledged the bulletin | pass |
| C7 | Exports | 12, 19 to 228 rows, each holding the journal | pass |
| C8 | Resources | memory −6 to +2 MB a daemon, open files 7 to 7, threads 5 to 5 | pass |

Net control keyed 132 times, WC4Y (the task's station) 60, ND1J and KE4QCM (the status
reports) 36 each, the other three stations 24 each.

## The first run's verdict

C1 to C8 pass: twelve rounds with seven stations, no collision, every roll call 6 of 6, the net
table right and full at each check, and no daemon growing. C9 misses: 12132 s against 14400. So
the four-hour gate of ADR-0162 §5 is not met by this run.

## The paced rerun

The scenario's last step is now `round-at 1200` (a harness step: wait until 1200 s of air after
the round began), so each round lasts exactly twenty minutes and the twelve make 14400 s. Same
seed, daemon and server. Started 2026-12-25 22:06 UTC and stopped at 22:21 at Facundo's word: he
judged the first run's 3 h 22 min sufficient. Step 6's gate is closed by his decision, with C9
not met.
