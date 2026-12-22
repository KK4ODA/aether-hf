# Baseline: 0.3.0-beta.22 on Appendix A, 2026-12-22

*Draft: the weak screen is still running. The client here is Pat, which ARSFI does not name; this is a side result until the Winlink Express run.*

0.3.0-beta.22 fails both of Appendix A's screens with Pat 1.1.0 as the client. No speed trial
delivered 120,000 B within 10 minutes: the link carried 5,245 to 6,628 B/min at every point,
whatever the profile and the S:N. WEAK_SUMMARY The modem is not what holds it back. Pat writes
its data in step with the modem's `BUFFER` count, and Aether's count keeps Pat to about one
transmission's worth of data at a time. With the count changed in a scratch build, the same
trials delivered 120 kB in 8 of 9 tries at 13,200 to 20,500 B/min. That is still under A3's
targets.

The run: `840ef5d` (`v0.3.0-beta.22`), `core/target/release/aetherd`, the bench in this folder
as `README.md` describes it, `results.csv` its record. Trials ran two at a time on a four-core
cloud container.

## Speed screen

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
nothing. RERUN_NOTE The measured S:N stayed within ±1 dB of the set point on WGN (20.21 to
30.75) and MPP (19.88 to 31.01). On MPG it ranged from 19.66 to 21.46 at +20, 24.58 to 27.07 at
+25 and 29.50 to 31.53 at +30: one ten-minute stretch of the fading differs from its long-run
mean gain.

On WGN the link lost no frame in any trial. The rate is the same at +20 and at +30 dB, and on
WGN as on MPP. A link short of S:N would deliver less at +20 than at +30. This one delivers a
fixed amount per exchange.

## Weak screen

WEAK_TABLE

## Pat's pacing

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

## Side tests on a scratch build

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

WEAK_SIDE

## Against the earlier estimate

The gap analysis of 2026-12-22 ran the scenario harness, which hands the whole payload to the
modem at once, with no B2F turns. It found WGN at about 28,800 B/min and, at 0 dB, MPG at
1,324 and MPP at 1,409 B/min, with every transfer delivered in 22 to 25 minutes. With Pat the
same modem carries a fifth of that at high S:N. The ceiling the analysis found (rung 19 at
5,533 B/min of raw data, under A3's 5,867) still stands once the client is fed; the client's
pacing comes first.

## Verdict

As released, Aether fails both screens with Pat, and the cause is the interface between Pat and
the modem, not the waveform. Pat's pacing and Aether's `BUFFER` meaning, put together, cap a
session at about one transmission's worth of data per exchange. Fixing that is a change to
what `BUFFER` means, which ADR-0109 and the specification fix today. After it, the speed screen
still fails on the waveform's top rate, as the gap analysis found.
