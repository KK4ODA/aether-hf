# Baseline: 0.3.0-beta.22 on Appendix A, 2026-12-22

The baseline of record is a short check with two Winlink Express clients, as Section 3 and
Appendix A ask. On WGN at +30 dB, 0.3.0-beta.22 delivered the 120,000-byte attachment whole in
both directions within the 10 minutes, at 27,650 and 27,120 B/min. A3's target is 44,000, so the
point misses at 62 %. The modem's top rung is the limit: Winlink Express hands the modem its
whole B2F block at once, and every transmission went out full. Facundo stopped the screen
there (2026-12-22): the speed path needs a faster top-end waveform before the rest of it, and
the weak path, are run.

Superseded for the speed path the same day: 0.3.0-beta.24 (ADR-0164, ADR-0165) meets A3 at two of
three SNRs on every channel with Winlink Express, five trials a point
([`WINLINK-EXPRESS.md`](WINLINK-EXPRESS.md)). The weak path's figures below still stand.

## Winlink Express check

[`WINLINK-EXPRESS.md`](WINLINK-EXPRESS.md) has the set-up and the runs' files in full.

Two scratch copies of Winlink Express 1.8.5.0 (KK4ODA, WD5EMA) on HAM-MiniPC, each on its own
`aetherd` 0.3.0-beta.22 host port (8350, 8370), the channel this folder's IONOS WGN path at +30 dB
held to real time, modem compression off, the host trace on. The operator pressed Start by hand.
Time runs from Winlink Express's `CONNECT` to the message whole in the receiver's mailbox.

| | a to b | b to a |
|---|---|---|
| Time | 260.4 s (15:10:00.3 to 15:14:20.8Z) | 265.5 s (15:21:01.9 to 15:25:27.4Z) |
| Bytes, SHA-256 | 120,000, matches | 120,000, matches |
| Goodput | 27,650 B/min | 27,120 B/min |
| Channel S:N, data's direction | 30.23 dB (200.9 s of signal) | 29.95 dB (195.8 s) |
| Channel S:N, back | 29.83 dB | 31.68 dB |
| Receiving modem's reading | median 27 dB (16 to 29) | median 27 dB (20 to 29) |
| Ending | `DISCONNECT` from KK4ODA's program | `DISCONNECT` from WD5EMA's program |

Neither trial clipped or overlapped on the air. Each sender wrote its whole B2F block at once
(`BUFFER 121419`, `121424`) and then read the count fall about 4,374 bytes a step to 0.

Departures: one trial each way, not five, and on one point only. In the second trial KK4ODA placed
the call again (its window still held WD5EMA), so the data went b to a as the called station's
outbox; from WD5EMA's write of the message it took 246.1 s. The return direction of that trial
read 31.68 dB, 1.68 dB over the set point. The runs, logs and recordings are on HAM-MiniPC in
`C:\Dev\AetherBench\arsfi-wle\a_to_b` and `b_to_a`. Winlink Express takes a TNC port no higher
than 32000, and Winlink refuses a `.bin` attachment.

## Pat side result

ARSFI does not name Pat, so these runs are a side result. They ran the channel at up to four
times real time while Pat's own timers run on the wall clock.

The run: `840ef5d` (`v0.3.0-beta.22`), `core/target/release/aetherd`, the bench in this folder
as `README.md` describes it, `results.csv` its record. Trials ran two at a time on a four-core
cloud container.

### Speed screen

Each cell is five trials. A trial counts when the attachment arrives whole within 10 minutes.
None did, so the table gives what the receiving daemon's link handed to Pat per minute of the
10 (B2F's own lines included): the median of the five, and the lowest and highest.

| Profile | S:N | Target, B/min | Delivered whole | Link, B/min (median, range) |
|---|---|---|---|---|
| WGN | +20 | 44,000 | 0 of 5 | 5,701 (5,701 to 5,790) |
| WGN | +25 | 44,000 | 0 of 5 | 5,701 (5,701 to 5,937) |
| WGN | +30 | 44,000 | 0 of 5 | 5,701 (5,701 to 5,790) |
| MPG | +20 | 23,650 | 0 of 5 | 5,836 (5,625 to 6,565) |
| MPG | +25 | 31,350 | 0 of 5 | 5,790 (5,740 to 5,968) |
| MPG | +30 | 41,250 | 0 of 4 | 5,790 (5,701 to 5,879) |
| MPP | +20 | 24,200 | 0 of 5 | 5,333 (5,245 to 6,184) |
| MPP | +25 | 26,400 | 0 of 5 | 6,121 (5,333 to 6,400) |
| MPP | +30 | 37,400 | 0 of 5 | 6,362 (6,247 to 6,628) |

The fifth MPG +30 trial did not run: Pat's `compose` failed before the call, so it carried
nothing. The measured S:N stayed within ±1 dB of the set point on WGN (20.21 to
30.75) and MPP (19.88 to 31.01). On MPG it ranged from 19.66 to 21.46 at +20, 24.58 to 27.07 at
+25 and 29.50 to 31.53 at +30: one ten-minute stretch of the fading differs from its long-run
mean gain.

On WGN the link lost no frame in any trial. The rate is the same at +20 and at +30 dB, and on
WGN as on MPP. A link short of S:N would deliver less at +20 than at +30. This one delivers a
fixed amount per exchange.

### Weak screen

Each profile is five trials of 32,000 B within 40 minutes at 0 dB.

| Profile | Delivered whole | Aggregate goodput, B/min | Target |
|---|---|---|---|
| MPG | 1 of 5 (2,386.8 s, 804 B/min) | 160 | 1,500 |
| MPP | 0 of 5 | 0 | 1,500 |
| WGN | 5 of 5 (1,056 to 1,059 B/min) | 1,058 | record only |

The lost MPG and MPP trials were still moving data past the 2,400 s limit.

### Pat's pacing

Pat's VARA driver (Pat-Vara 1.2.0, `vara/conn.go`, `Write`) keeps a count of the bytes it has
handed to the modem. It adds each write to the count and replaces the count with each `BUFFER`
line the modem sends. It does not write again while the count is at least seven times the size
of the write. Its writes are B2F blocks of up to 127 bytes, so Pat stops with about 890 B
outstanding. The comment in its code says the aim: to match the transmitted data rate. That
fits a modem whose `BUFFER` falls as the bytes go out.

Aether's `BUFFER` counts the program's bytes not yet acknowledged by the other station
(`docs/spec/host-interfaces.md`). The bytes in a transmission stay in the count until the
answer comes back, a whole exchange later. Under granted slots a station also decides what a
transmission carries when it starts: bytes Pat writes after that wait for the next one. So each
exchange carried what Pat had written before it began, about 890 B plus what arrived late, and
then the count held Pat until the acknowledgement. On WGN at +20 dB the sender sent two
rung-17 frames every 10.9 s, one exchange, where a transmission holds six.

### Side tests on a scratch build

Two changes, each behind an environment variable in a scratch build of `840ef5d`
(`side-test-buffer.patch`), on the first trial of each speed cell (nine trials, the same seeds
as the baseline's):

| Build | What `BUFFER` says | Delivered whole | Link or message, B/min |
|---|---|---|---|
| beta.22 | bytes not acknowledged, said when the count changes | 0 of 9 | 5,257 to 6,412 |
| Counting ahead | less the bytes of the transmission on the air, at least 1 | 0 of 9 | 8,013 to 10,502 |
| Said again | as beta.22, said again at every reading above 0 | 0 of 1 (WGN +20) | 5,848 |
| Both | counting ahead, said at every reading | 8 of 9 | 13,245 to 20,472 |

Each change alone does little; together they let Pat keep writing. Counting ahead opens room
in Pat's count while a transmission is on the air. Saying the count again matters because Pat
adds every write to its own count and only a `BUFFER` line takes it down: when Aether's count
stands still, Pat's own count only grows. With both, WGN delivered 120 kB at 19,058 to
20,472 B/min, MPG at 13,245 to 19,950 and MPP at 13,733 to 14,688 (MPP +20 ran out of time). The
sender then sent four or five frames a transmission (three with counting ahead alone, two in
beta.22), against six possible, so Pat's 890 B still holds it back. These builds are for measurement only: the count is no longer what the
specification says it is, and other host programs (RMS Trimode, Winlink Express, VarAC) read
it too.

With both changes, one weak trial each: MPG delivered at 963 B/min (1,993.6 s) and MPP at
899 B/min (2,134.8 s).

## Verdict

With Winlink Express as the client, 0.3.0-beta.22 carries 27,000 to 28,000 B/min on WGN at
+30 dB, 62 % of A3's target. That matches the scenario harness's 28,800 and the top rung's raw
rate (rung 19 carries 5,533 bit/s of raw data; 44,000 B/min needs 5,867). The speed path needs a faster
top-end waveform. Pat's results say more about Pat's pacing than about the modem.
