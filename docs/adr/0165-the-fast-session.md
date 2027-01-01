# 0165: The fast session: agreeing on the dense rungs, and twelve frames a transmission

**Status:** accepted 2026-12-22; built in the model and the port. No link protocol change:
a station of an earlier version connects as before and gets what it had.

## 1. Context

The dense rungs (ADR-0164) are frames no earlier station decodes, so two stations must agree on
them. Raising the link protocol's number would do it, and would cut every station that has not
updated off from every one that has.

An exchange also costs about 2.6 s whatever it carries: the header, the gap, the answer, and the
gap back. Six frames are 6.3 s of data, so that is 29 % of the air. At six frames a transmission
the model's projection cleared ARSFI's slow-fading targets by 1 %; at twelve it clears them by 17 %
or more.

## 2. Decision

**One bit each way.** Bit 7 of the call's capability byte, zero until now in every call, says that
the caller has the dense rungs and reads twelve data frames a transmission (`CAP_FAST`). Bit 7 of
the acceptance's byte 2, zero until now, says the same of the called station, and is set only for a
caller that said it. A session where both did is a **fast session**. A station sends the bit at
2300 Hz only.

**In a fast session:**

- the ladder has 26 rungs; in any other it ends at rung 19, and the rate controller is built on the
  20 rungs that session has;
- a transmission carries up to twelve data frames, 15.9 s with a floor header, inside the 30 s a
  key may last;
- the control frame's `count` takes the reserved bit 3 of byte 6 as its fourth bit;
- the control frame's `n` is an index into 0, 1, 2, 3, 4, 5, 8 and 12 frames. In a header it is the
  room granted. In an answer it is what the sender has queued beyond the frames it is sending.

The sender may be granted eight frames when it asked for six. That costs no air when the answer is
heard, because an answer states its own length.

**The link timeout keeps its length.** It is reckoned on exchanges of six frames, so a link that
dies is noticed as soon as before.

What it removes: nothing. `n`'s table exists only because the field has three bits.

## 3. Evidence

The model's link simulator, 120,000 B on AWGN, B/min:

| SNR | Before | Fast session |
|---|---|---|
| +12 dB | 16,600 | 17,500 |
| +18 dB | 25,700 | 37,000 |
| +20 dB | 29,400 | 42,400 |
| +25 dB | 30,600 | 54,000 |
| +30 dB | 30,600 | 60,000 |

Two whole programs over the scenario harness (`bench/arsfi/link_speed.py`: ARSFI's channels, the
program's own audio both ways, 120,000 B timed from the call to verified delivery), three draws a
point, medians in B/min:

| Channel | SNR | Target | Fast session | Each draw |
|---|---|---|---|---|
| WGN | +20 | 44,000 | 40,979, misses | 41,072, 40,979, 40,979 |
| WGN | +25 | 44,000 | 50,279 | 49,587, 50,279, 51,687 |
| WGN | +30 | 44,000 | 53,176 | 53,215, 53,176, 53,097 |
| MPG | +20 | 23,650 | 27,767 | 27,767, 27,252, 28,777 |
| MPG | +25 | 31,350 | 36,660 | 36,697, 35,433, 36,660 |
| MPG | +30 | 41,250 | 43,011 | 41,072, 44,916, 43,011 |
| MPP | +20 | 24,200 | 26,354 | 26,345, 26,354, 26,451 |
| MPP | +25 | 26,400 | 32,535 | 32,847, 32,535, 32,418 |
| MPP | +30 | 37,400 | 37,855 | 40,381, 37,855, 35,785 |

ARSFI asks for two of the three SNRs on each channel, so every channel passes: WGN at +25 and +30,
MPG and MPP at all three. No run had a radiated overlap. Version 0.3.0-beta.22 delivered 28,800 B/min
on WGN +30 on the same harness.

With two Winlink Express clients at real time, one trial a point (`bench/arsfi/WINLINK-EXPRESS.md`),
0.3.0-beta.24 ran a median 5 % under those figures: WGN 38,830, 45,870 and 50,600 B/min at +20, +25
and +30 dB, MPG 27,015, 35,080 and 38,650, MPP 28,080, 30,980 and 36,530. Each channel meets its
target at two of the three.

Five trials a point, as ARSFI's screen asks, ran the same night: 45 of 45 delivered, and each channel
again meets two of its three points. Goodput over each point's five trials: WGN 38,560, 47,312 and
49,100 B/min, MPG 26,860, 34,907 and 39,956, MPP 24,568, 31,707 and 36,859. MPP +20 is the thinnest
pass, by 2 %.

Everyday paths: the 42 scenarios at 2300 Hz, two draws each, against 0.3.0-beta.23 on the same draws.
The sessions' air is ×0.98 at the median, no invariant broke, and no draw failed that beta.23
passed. A new station with a beta.23 one: 16 of 16 sessions complete, eight each way round.

Seven ordinary paths ran six draws each. Their air is ×0.935 at the median: ×0.84 on
`40m-good-throughput-2300`, ×0.90 on `80m-steady-mail-2300`, ×0.94 to ×0.98 on four more, and ×1.09 on
`40m-gateway-three-clients-2300`. That last one ran twelve fresh draws on each build and came out at
×0.99, so it is no slower.

One of the 84 new runs of the 42 scenarios had the only radiated overlap
(`40m-gateway-busy-when-called-2300`, seed 1062). A third station waiting to call lost the last frames
of a twelve-frame transmission to a fade. The busy detector's floor had risen to the signal, and the
hold on its calls ended 4 s after the last frame it had read, so it called 0.5 s before that
transmission ended. The hold now begins after the frames the last one read says follow it
(`Reservation::frames_follow`, `station/reserve.rs`): the same draw is clean with it, and overlaps again without it.

## 4. Limits

- A frame's own chips and sync blocks still count to three, so a transmission whose header is lost
  has its end placed by one of its last three frames, as before.
- A longer transmission meets more of a fade before its answer. The rate controller hears of a
  change half as often.
- An FM session is not touched: its own wide transmissions are ADR-0151's.

## 5. Amendment: the leaving station reads the session's frames (2026-12-31)

A station that leaves a fast session still reads and sends that session's control frames the fast
way until the leaving is over. Found in 0.3.0-beta.40 on the lockstep harness: when the called
station aborted, its session ended and its reading of the fast session went with it, so it read the
master's next header as an ordinary session's. A count of eight or more lost its fourth bit, and the
DISC that answers the header (ADR-0052) keyed 0.455 s into the master's next transmission. The engine
now keeps the left session's fast bit (`_left_fast`, `left_fast`) beside `_left`, from the session's
end or from the acceptance of a withdrawn call, and `fast()` answers with it while the station is idle
and remembers a left session. The daemon's recordings read control frames through the same call.

Measured before the change on ten draws of a 2300 Hz session at 25 dB, 600 kB from the caller, the
called station aborting after 90 s: 9 of 10 overlapped by 0.455 s on 0.3.0-beta.41 and none with
the change; every run ended with both stations idle and the caller's "peer disconnected". The model
test `test_an_aborting_slave_of_a_fast_session_answers_its_headers_in_their_slots` and the granted
vectors' `fast-slave-aborts` session hold it; the port without the change fails that session at the
DISC.
