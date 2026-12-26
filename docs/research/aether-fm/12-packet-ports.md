# Packet ports for Aether FM: the plan and the bench's criteria

**Status:** plan, 2026-12-25. Roadmap rows P10-10 (an AGW port with AX.25 connected mode), P10-11
(the KISS port as a packet TNC) and P10-12 (both of RMS Packet's doors on one radio). The criteria
in §3 were written before any run, from the texts named beside each, as the project's rule asks.
They change only by the author's decision, recorded here.

## 1. What is built and what is missing

Built (ADR-0125 §6, read in the code on 2026-12-25):

- `aether-packet`: the 1200 Bd AFSK receiver and transmitter, HDLC, FX.25, IL2P, AX.25 addresses,
  and AX.25 2.0 connected mode as a sans-IO `Link` (`connected.rs`, modulo 8, SABM, I, RR, RNR,
  REJ, DISC, DM, UA; T1, T2, T3, N2). The `Link` has unit tests and drives RadioPost's packet
  Winlink against a stand-in. It has never run against another implementation.
- The FM air hears packet on every captured block and hands each frame to every KISS client.
- A KISS client's type 0 frame goes in AFSK, one frame a keying, after 45 flags (300 ms) whatever
  the client's TXDELAY, through the datagram queue: the client's DCD, P and SLOTTIME, the gate,
  and ACKMODE when the keying ends.
- Nothing of the station's own data goes while an Aether FM session is up (`feed_datagram`
  returns while the engine is not idle).

Missing:

| Row | What | Where it is decided |
|---|---|---|
| P10-10 | An AGW port: TCP, port 8000 by default, SV2AGW's frames that RMS Packet and packet programs use; AX.25 connected mode run in the modem, a `Link` per connection | ADR-0125 §2.4, ADR-0124 §2.3 |
| P10-11 | A window in one keying: a client's queued frames go together, up to the key limit, as a packet TNC sends them (03-rms-packet.md §3.2, decision 4) | 03-rms-packet.md §4 |
| P10-11 | KISS `TXDELAY` honoured on the packet air (today ignored: the modem's 300 ms) | 03-rms-packet.md §4 |
| P10-11 | 9600 Bd (G3RUH): not built at all, model or port | ADR-0125 §2.1 |
| P10-12 | Winlink priority off for packet frames on the FM air: RMS Packet never says `CHAT ON`, so its packet door is muted today whenever its VARA FM door is attached | 03-rms-packet.md §3.2, §4 |
| P10-12 | Packet heard holds an Aether FM call; an Aether FM session holds packet | ADR-0125 §2.3, K3 |

## 2. Design

### 2.1 The AGW port (P10-10)

A server like the KISS port's: a client of the control API, so it keys nothing a script could not.
`[agw] enabled` (off), `bind` (`127.0.0.1:8000`, never in a profile), only on an air that sends
packet. It answers the AGWPE frames packet programs send:

| Frame | Meaning | Answer |
|---|---|---|
| `R` | version | 2005.127, as AGWPE 2005 says |
| `G` | ports | one port, named for the radio |
| `g` | port capabilities | the port's baud rate and the client's settings |
| `X` / `x` | register / unregister a callsign | `X` with 1 or 0; a callsign held by another program refused |
| `C` / `v` | connect, connect via digipeaters | the `Link` connects; `C` "CONNECTED With Station" on UA |
| `D` | data on a connection | the `Link` sends it |
| `d` | disconnect | `d` "DISCONNECTED From Station" when the link ends |
| `Y` / `y` | frames outstanding on a connection / the port | the `Link`'s count / the packet queue's |
| `M` / `V` | unproto, unproto via | a UI frame |
| `K` | raw frame out | sent as it is |
| `k` / `m` | raw / monitored frames in | turned on for that client |
| `H` | heard list | the station's heard list |

Incoming connections: a SABM to a registered callsign makes a `Link` and a `C` frame to that client.
Frames go out through the packet queue with the client's channel access, the gate and the session
hold. AX.25's timers are the `Link`'s, sized by the frames' time on the air (T1) and held for the
other station's transmission (T2), so they suit the radio, which is why packet gateways prefer AGW
to KISS (03-rms-packet.md §4).

### 2.2 The KISS port as a packet TNC (P10-11)

- **A window in one keying.** Frames from one client waiting in the queue go in one transmission,
  flags between them, up to the key limit (`DATAGRAM_KEYING_S`, 25 s; 1200 Bd carries about 3 kB
  in that). ACKMODE acknowledges each frame when the keying ends.
- **TXDELAY honoured** on the packet air, in 10 ms units, at least the modem's own key lead.
- **9600 Bd** is a separate step (§4, question 1).

### 2.3 Both doors on one radio (P10-12)

- On the packet air, Winlink priority does not hold back packet frames. It stays as it is on HF.
- A packet frame heard holds this station's Aether FM calls and probes (the channel is busy).
- An Aether FM session holds packet frames (built; checked by K3).

## 3. Criteria, written before any run

Each says what is measured, how, the pass line, and what makes a trial valid.

### 3.1 In the cloud container, on the harness

Two FM daemons on the channel server, the packet air on, 1200 Bd AFSK, the default FX.25 format,
the harness's FM channel at 20 dB CNR unless a criterion says otherwise.

- **P1 (AGW connected session).** From ADR-0124 H3 and ADR-0125 K2's 10 kB. A scripted AGW client
  on each daemon; one connects to the other, sends 10 000 random bytes, receives 10 000 back, and
  disconnects. Pass: both directions byte-identical, both ends report the disconnect, in 3 of 3
  draws. Reported, not judged: the time, against 10 kB at 1200 Bd (67 s of bits each way).
- **P2 (KISS TNC with a window).** From 03-rms-packet.md §3.2 (Winlink Express at its defaults
  failed). A scripted AX.25 client (`aether-packet`'s `Link`, window 4, PACLEN 128, T1 at Winlink
  Express's FRACK 2 s and 5 retries) on one daemon's KISS port, the AGW port on the other; 10 000
  bytes each way. Pass: byte-identical both ways in 3 of 3 draws, and no frame sent more than twice
  on the clean channel.
- **P3 (sharing, ADR-0125 K3).** On the same channel, an Aether FM session between two daemons and
  a packet station sending a UI frame every 10 s. Pass: no Aether FM call or probe begins while a
  packet frame is on the air, and no packet frame is lost to a transmission the station started
  during it, over 3 draws of 10 minutes.
  How it is judged, settled before the first run (2026-12-25): station c is a third FM daemon
  whose KISS port gets one AX.25 UI frame (16 numbered bytes) every 10 s of air from the start;
  stations a and b run probe, call, a 3 000-byte message, a 600-byte reply and a disconnect, over
  and over, for 10 minutes. A packet frame's span is c's radiated interval for a transmission the
  channel server records with cause `packet`. A station can hold for a frame only once it can hear
  it: the channel's latency (0.25 s) and 0.1 s for the squelch and the key. So a fault is any
  radiated overlap between c's packet frame and a transmission of a or b whose keying began more
  than 0.35 s after the other's radiation began, either way round, or whose packet frame c keyed within 4 s of hearing the end of
  a or b's transmission in a session (the reservation's hold past a frame heard, ADR-0120 §2.3).
  That last clause was written into the judge after a 45 s try of one cycle, run to check the
  judge, showed such a frame; the try is not a draw. Calls and probes
  of a or b keyed inside a frame's span after those 0.35 s are counted apart. Pass: no fault in
  any of 3 draws. Valid when c sent at least 55 frames, no station's audio was dropped
  (`stall_dropped_s` 0) and the script ran to its end.
- **P4 (both doors, the container's part).** One daemon with a VARA-door stand-in attached (no
  `CHAT ON`) and a packet client on its AGW or KISS port. Pass: the packet client's frames go out
  while the VARA door has no session, and wait while it has one.
  How it is judged, settled before the first run (2026-12-25): station a is one FM daemon with a
  program on its external programs port that opens as Winlink Express does (`PUBLIC ON`,
  `MYCALL`, `LISTEN ON`, never `CHAT ON`) and a KISS client that writes one AX.25 UI frame every
  10 s of air from the start. Station b is a second FM daemon with the same kind of program,
  listening. a's program calls b's, sends 3 000 bytes, gets 600 back and hangs up; then 30 s of
  idle; over and over for 10 minutes. A fault is any transmission of a with cause `packet` keyed
  while a's own state was not `Idle` (the channel server records the station's state at each
  keying). The frames must also go out between sessions: every UI frame written more than 30 s
  before the script's end is heard at b (b's `packet: heard W4ODA` lines), else a fault. Pass: no
  fault in 3 draws. Valid when 55 frames or more were written, 5 or more sessions came up and
  ended, the program never said `CHAT ON`, no audio was dropped and the script ran to its end.
- **P5 (interoperability, ADR-0125 K2's Dire Wolf half).** Dire Wolf 1.7, built from source in the
  container, as the other station through the channel server's audio. Pass: UI frames both ways,
  and a connected session carrying 10 kB both ways byte-identical, in 1 of 1 trial each way.
  Dire Wolf is run, never read for code.
  How it is judged, settled before the first trial (2026-12-25): Dire Wolf 1.7 (tag `1.7`) with
  its defaults but `MODEM 1200`, `ADEVICE stdin` and an AGW and a KISS port, so it sends plain
  AX.25 as most stations do and decodes Aether's FX.25; Aether FM as in P1 and P2. The path is
  `wide` at 20 dB CNR in real time. `tools/direwolf_bench.py` is Dire Wolf's sound card on the
  channel server; Dire Wolf keys nothing, and the channel keys it while it plays. Five UI frames
  each way, 10 s apart: pass when 5 of 5 are heard each way (Dire Wolf's decoded lines, Aether's
  `packet: heard` lines). Then two sessions, each 10 000 incompressible bytes both ways: an AGW
  program on Aether calls one on Dire Wolf, then the reverse. Pass when each carries both
  directions byte-identical within P1's budget (667 s) and both programs hear the end. Valid
  when no audio was dropped and every part ran to its end. Dire Wolf's audio leaves through a
  `null` device that takes a frame at once, so it believes each transmission over before it is
  on the air: its timers start early, a limit of this bench, written beside the result. A check
  of the bench with one UI frame each way and no session runs first; it is not a trial.

A trial is valid when both daemons ran the build under test, the channel server logged no dropped
audio, and the scripts ran to their end. A failure is explained with its trace before anything
changes.

### 3.2 On a Windows PC, with the author

Scratch copies only, never the author's installs (CLAUDE.md, the RMS Packet bench). Times arranged
with the author: HAM-MiniPC is his live gateway.

- **W1 (ADR-0124 H3, P10-10).** Scratch RMS Packet with *Use AGW Packet Engine* on one FM daemon's
  AGW port; Winlink Express *Packet Winlink* through the other FM daemon's AGW or KISS port, its
  default timers. Pass: secure login, `FF`/`FQ`, a clean end, in 2 of 2 tries.
- **W2 (P10-11).** The same, RMS Packet on *KISS ACKMODE*. Pass as W1. This is the case that failed
  at rung 1 on HF.
- **W3 (P10-12).** Scratch RMS Packet on both doors of one FM daemon (VARA FM door on the host port,
  packet on the AGW port). A Pat VARA FM session, then a Winlink Express packet session, then the
  VARA session again. Pass: all three complete, and neither door is muted while the other is idle.

Not in this plan: ADR-0125 K2's NinoTNC half (hardware the project lacks) and on-air tests. Both
are the author's to schedule.

## 4. Questions for the author

Asked one at a time; answers recorded here.

1. 9600 Bd (G3RUH) in this work, or after it?
2. P5 builds and runs Dire Wolf (GPL) in the container as a test partner. Acceptable?
3. W1 to W3 need a Windows PC: which one, and when?

Answers so far (the project coordinator's calls, 2026-12-25; the author may change them):

1. After it: 1200 Bd first, 9600 Bd a later step.
2. Yes, as a test partner only: built and run, never read for code, nothing of it copied.
3. Open.

## 5. Built (2026-12-25)

- P10-11 and the FM half of P10-12: ADR-0125 §7 (commits 19ace76, 224c997).
- P10-10: ADR-0125 §8, the AGW port. Its library tests carry a connection between two ports over
  a perfect radio.

## 6. Results

### P1, passed 3 of 3 (2026-12-25)

`bench/scenarios/fm/packet/fm-agw-session.toml` with `tools/agw_client.py` on each daemon
(`agw-session 10000`, real time, seeds 41, 1041 and 2041): 10 000 bytes each way byte-identical
and the end heard at both ends in every draw. Reported, not judged: 508 s from the connection to
both sides having everything (against 67 s of bits each way), 5 collisions a draw.

The first draws failed, and the traces said why before anything changed (ADR-0125 §8):

- T1 counted from when a frame was handed to the modem, not from when it went. A SABM waiting for
  a clear channel timed out, a second SABM after the UA reset the link, and the sequence numbers
  parted (one draw carried 10 kB in 523 s with 7 collisions; others not at all).
- RRs made while the other station's window was still on the air went late and acknowledged only
  its first frames.
- T1 (4 s) ran out halfway through the other station's window of four frames (about 7 s at
  1200 Bd), so polls piled up behind it: 17 to 27 collisions a draw, 7.9 to 9.9 kB of 10 kB within
  the 667 s budget.

Fixed: a link's timers stand still while its frames wait for the air and T1 restarts when they
have gone; its next frames are made only then, each with that moment's N(R); T2 waits out the
other station's burst; T1 stands still while frames are heard. The three draws above ran on that
build.

### P2, failed 0 of 3 (2026-12-25)

`bench/scenarios/fm/packet/fm-kiss-session.toml` (`kiss-session 10000`, real time, seeds 51, 1051
and 2051), with `core/aether-packet/examples/kiss_link.rs` on one daemon's KISS port (T1 2 s,
5 retries) and `tools/agw_client.py` on the other's AGW port. In every draw the 10 000 bytes
crossed byte-identical both ways, the link ended as asked, and the AGW side heard the end, in
652 to 658 s. Each draw failed the second condition: of 79 I frames 15 were sent twice, and the
most-sent frame went 3, 3 and 4 times.

The traces say why. From the KISS station's release to its hearing the other station's answer took
a median 2.17 s (90th percentile 2.86 s) in all three draws, against T1's 2 s. The AGW station keyed
a median 1.5 s after the release: the channel's latency (0.25 s), the squelch's hang after the frame
(0.5 s), the group gathering (0.15 s), p-persistence 0.25 in 0.1 s slots, and the key. Its answer
then took about 0.6 s on the air. So T1 ran out before most answers arrived, the client polled
again, and a poll and the answer to the one before it often began within a fraction of a second of
each other (13 collisions in s1051). A window of four lost that way went again whole.

The three draws ran side by side, and one traced draw run alone had passed (most sends 2), so load
was suspected. It is not the cause: the three medians agree to 0.02 s, and the turnaround is the
modem's channel access, which the same build has whatever the load. The client's own fault, found
first, was fixed before these draws: it had let T1 run while its frames still waited in the modem.

### P2 after the shorter hang, passed 3 of 3 (2026-12-25)

The squelch held the channel busy 0.5 s after the last loud block of audio. A decoded FX.25 frame
is followed by 0.6 to 0.7 s more of its own audio (check bytes, closing flags and the tail), so the
hang began only after that. Now the loud blocks after a decoded packet frame, up to the first quiet
block, get a hang of 0.1 s; the next station's audio has the plain 0.5 s again (ADR-0125 §8).
Aether FM's own frames keep their hold, which the link sets.

The same three draws: 10 000 bytes byte-identical both ways, ended as asked, heard at the AGW side,
in 563, 579 and 570 s; of 79 I frames 16, 19 and 19 were sent twice, and none more than twice. The
KISS station's turnaround fell to a median 1.72 to 1.74 s (90th percentile 2.38 to 2.48 s), under
T1's 2 s. The failed draws above stay as the record of the build before. Frames sent twice remain
where a turnaround's tail passes 2 s.

P1 on the same build: passed 3 of 3, 10 000 bytes both ways in 516 to 529 s (508 s before).

### P3 on the build before, failed 0 of 3 (2026-12-25)

The three draws (seeds 61, 1061 and 2061) on master's build after the shorter hang: 20, 21 and 22
faults. No call or probe of a or b was keyed inside a packet frame. Every fault was c keying its
frame into the quiet of a session between a and b: an Aether FM session's master grants the other
station a slot, and the channel is silent until that station answers, so c's busy reading saw a
clear channel and keyed over the answer. The first fault of seed 61: c's frame radiated 24.51 to
26.02 s, over KK4XYZ's slot answer keyed at 24.17 s. Calls and probes already wait out such a
session: a station holds them 4 s past any frame of another session it hears (the reservation,
ADR-0120 §2.3). Packet frames and datagrams did not ask it.

### P3 after packet frames wait out a session, passed 3 of 3 (2026-12-25)

A packet frame or datagram that waits for a clear channel now also waits while the reservation
holds (`station/datagrams.rs`; ADR-0125 §8). The first three draws on it were invalid, not passed:
the script ended at 527 to 533 s, before its 10 minutes, and c sent 53 or 54 frames, under the 55
that make a draw valid. The script was lengthened (18 rounds, a 1 200 s budget) and the same seeds
run again: 64 frames sent in each, every one heard by b and 57 by a (a hears none while it
transmits), no fault, in 633 to 635 s. A frame that waits goes with the next ones, so the 64 went
in 31 to 34 transmissions.

The judge had a fault of its own, found in the second set: it counted the 4 s from the start of a
heard transmission, not from its end as the rule above says, and so charged c's frame keyed 0.01 s
after it could first hear W4ODA's call (seed 61, 420.55 s). Corrected before reading the verdict
and all nine draws judged again with it: before the change 20, 21 and 22 faults as above, the
invalid set invalid, the second set 0, 0 and 0.

P1 and P2 on the same build, three draws each: both passed 3 of 3, P1 in 527 to 539 s (516 to 529
before), P2 in 572 to 581 s (563 to 579 before). Neither has a third station, so nothing there
holds for a reservation.

### P4, passed 3 of 3 (2026-12-25)

Seeds 71, 1071 and 2071 on the build with packet frames waiting out a session. In each, a's program
(no `CHAT ON` in any draw) brought up and ended 12 sessions; the KISS client wrote 61 UI frames;
none was keyed while a's state was other than `Idle`; b heard 61, 60 and 61 of them, all of the
due ones. The frames that met a session waited for its end and went out together after it: 61
frames in 46 to 48 transmissions. 605 to 607 s each. A one-cycle try ran first to check the judge
and the scenario (it found the stations needed `host = true`); it is not a draw.

### P5 against Dire Wolf, passed 1 of 1 each way (2026-12-25)

Dire Wolf 1.7 (built from its `1.7` tag, run as a program) on one side, the branch's Aether FM
daemon on the other, through `tools/direwolf_bench.py` on the `wide` path at 20 dB CNR in real
time (scenario `bench/scenarios/fm/packet/fm-direwolf.toml`, seed 81). Five UI frames each way: Dire Wolf decoded
5 of Aether's (FX.25), Aether 5 of Dire Wolf's (plain AX.25). Aether's AGW program called Dire
Wolf's: connected in 3.1 s, 10 000 bytes each way byte-identical in 400 s, both programs heard the
end. Dire Wolf's AGW program called Aether's: connected in 5.9 s, the same in 359 s, the end heard.
Both are inside P1's 667 s budget. No audio was dropped. Dire Wolf's log holds 7 REJ frames over
the run, and the channel counted 18 overlaps; as in P1 they are reported, not judged.

The first trial was invalid, not failed. Its UI frames and Aether's call passed as above; Dire
Wolf's call reached the AGW program of the first session, which still held W4ODA at Aether 14 s
after the bench closed it. The fault was the bench's own `tools/agw_client.py`: it closed its
socket while its reader thread waited in `recv`, and on Linux the connection ends only when that
read returns. It now shuts the socket down first, and Aether logs the program gone within a
millisecond. The trial was then run again whole and judged on that run alone. Two faults of the
bench were found by its check before any trial (the station's first `READY`, and Dire Wolf's
refusal of a KISS port above 49151); neither touched a result.

Limit of the bench, as written before the runs: Dire Wolf's audio leaves through an ALSA `null`
device that takes a frame at once, so Dire Wolf believes each transmission over before it is on
the air, and its timers start early by up to a frame. On a radio its timers start later, which can
only make it more patient. Not checked here: 9600 Bd (Q1), Dire Wolf's own FX.25 transmit, a
digipeater in the path, and Dire Wolf on Windows (W1 to W3).
