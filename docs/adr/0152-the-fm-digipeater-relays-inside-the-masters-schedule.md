# ADR-0152: The FM digipeater relays inside the master's schedule

**Status:** accepted, 2026-12-25, its §6 criteria met (§7.8); proposed 2026-12-16 (the author chose "one session, relay slots" on 2026-12-16, after
the design proposal at <https://claude.ai/artifact/K67rP5WX55Ck3bc286k6FY>). Accepted when §6's
criteria pass. Step 2, the model, and step 3, the port with its replay vectors and the relay
words on the air, are built (§7, §7.4), step 5, the daemon, the
host port, the control API, the panel and the manual (§7.5), step 4, the harness (§7.6), and the three-station formal check and the missed headers (§7.7). FM only; HF unchanged. It reverses the FM proposal's
Decision 5 for relaying through one digipeater and amends ADR-0124 §2.2 once built.

## 1. Context

DeKalb County ARES has used the Stone Mountain station's VARA FM digipeater for keyboard chat
between stations that cannot hear each other on 145.530 MHz. VARA FM's digipeater receives a
transmission, queues its data and sends it again on the same frequency; a program connects with
`CONNECT Source Destination via Digi1 Digi2` (VARA's published command list), two digipeaters at
most, and Winlink's release note says it has no collision protection. Nothing is published about
whether its acknowledgements go end to end or hop by hop. VARA stays a black box: only its
command syntax is taken here.

The FM proposal (`docs/research/aether-fm/00-proposal.md` §C.1) rejected link-level relaying for
two reasons: two-hop ARQ on one half-duplex channel doubles the air time, and it breaks granted
slots' timing. The first stands and is the cost accepted here. The second is answered by putting
the relay inside the master's grant.

Three designs were weighed (the proposal document, "Three ways to relay a session"): an audio
parrot (rejected: noise adds up, timing guessed), two sessions spliced at the digipeater
(rejected for now: `delivered` would mean only that the digipeater holds the bytes, against
proposal §C.2, and the digipeater would still have to schedule two hidden stations), and one
session with relay slots, chosen.

## 2. Decision

### 2.1 Words

A is the caller and the master (ADR-0069), B the station called and the slave, C the digipeater.
A *relayed session* is one session between A and B whose every transmission C sends again. A and
B may not hear each other; C hears both.

### 2.2 The rule

**A master's header may grant a relay slot to the session's digipeater. The digipeater keys only
in a relay slot granted by a header it decoded, and sends in it only frames it decoded from that
header's transmission.** Every other rule of granted slots holds for A and B unchanged, with C's
relay standing in for the transmission it repeats.

It restores the invariant ADR-0069's spec calls I1 (no two of the session's stations radiate at
once) on a path where A and B cannot hear each other, and moves no deadline on undecoded
evidence.

### 2.3 One exchange

1. A keys its header and data frames. The header, flagged as relayed, states the relay slot (it
   starts at A's end plus C's gap, as any slot starts, ADR-0069 §3.1) and B's grant as usual.
2. C, having decoded the header, keys in the relay slot: its own header (its own callsign in the
   FM header, ADR-0123; the session's fields copied; `count` restated for the frames it actually
   sends) and the data frames it decoded, each unchanged (same rung, same RV, same bytes), in
   their order. A frame it missed is not sent.
3. B reads C's relay as it would read A's transmission: its slot is anchored on the end of C's
   relay, at the level A's header stated, and its room is the grant's.
4. C relays B's answer in the slot after it, the same way.
5. A anchors on the end of C's relay of B. When it hears nothing, it waits until the latest moment
   any of the three could still be keying, computed from its own grant: its end, C's gap, its own
   length, B's gap, B's room, C's gap and B's room again, each with its slack. Then the exchange is
   a silent slot, handled as today.

A frame C missed is reported missing by B's acknowledgement and A sends it again: recovery stays
end to end. B may use A's frames when it hears A directly, but keys only in its own slot.

### 2.4 Rate and levels

One rung for both hops. C never re-encodes, so a block is the same frame on both hops and copies
combine at B as today. A's and B's rate controllers (ADR-0099) see the two hops as one path: they
count frames never detected as lost, so they learn the weaker hop. C states in its relay header
its own reading of the transmission it relays, for the reports.

FM's level calibration (ADR-0117) runs against the station that hears a station: A and B calibrate
toward C; C is calibrated once when it is set up. The model checks this first (§5 step 2).

### 2.5 The call

A's call names B and C: the connect body at the lowest rung is followed by a second frame carrying
C's callsign (`count` 1). C relays the call; it never answers it as a call to C. B's acceptance
goes back through C. Each acceptance states the station's turnaround (ADR-0069), and C states its
own in its relay of the call, so A can size every gap. The capped call's tries (ADR-0126) count
relayed tries.

### 2.6 Frames

A relay says so in each frame's word (ADR-0116 §8.2). The word codebook doubles: the 256 words
of today over a Chu sequence of root 3, and 256 relay words, the same Walsh-Hadamard rows over a
Chu sequence of root 13. A relay sends the word 256 above the original's. The receiver scores all
512 and knows a relay before it decodes the frame, so the endpoints drop a direct frame or an
echo of their own unread, and copies combine only with copies of the same hop. The engine's bytes
and the codewords do not change. No HF frame changes.

Root 13 is the odd root that keeps a relay word furthest from every other word: a real
correlation of 0.252 at most (roots 1 to 63: 0.252 to 0.5), so any two words stay 1.49 word
lengths apart in squared distance, where today's are 2. Today's words keep their distances among
themselves; a word's margin, the best score less the next, falls from about 1 to about 0.75 on a
clean frame. On the model (the lowest rung's frame and control frames, 40 of each kind a point),
direct and relay words alike read right 40 of 40 at the noise where the codeword decoded 29 and
30 of 40, and 29 and 34 of 40 where it decoded none.

The first draft put the mark in the control frame's free flag bit, `0x10`. It was built and
replaced the same day: a relayed call is two data frames with no control frame, and a frame that
does not decode says nothing of its control bytes, so the bit could not mark either.

A relay's control frame names the digipeater and carries no level report and no Δ: what C hears
of a station is no report the other station may act on. An endpoint reads no ladder and no probe
levels from a relay.

FM protocol 3 (version 35) carries it; a station of FM protocol 2 refuses a protocol 3 call as it
refuses any other version. One digipeater per path; two is a later ADR.

### 2.7 Timers

The link timeout counts relayed exchanges (about twice a direct one's): about 90 s where a direct
session's is about 46 s (ADR-0151 §2.4), still inside RadioPost's 300 s (RP-3 §8). The digipeater
leaves a session it has relayed nothing of for one relayed exchange after the last frame it heard.

### 2.8 The digipeater station

`[digipeater] enabled` and `callsign` (live, `Scope::Machine`). A station may be a digipeater and an
ordinary station at once: it answers calls to its own callsigns and relays sessions via its
digipeater callsign, one session at a time across both. Its relays go through the regulatory gate
as data at its dial; in the US §97.221(b) allows automatic control of data on 2 m, and the traffic
originates at controlled stations (§97.109(e)). Every relay identifies C by its FM header.

### 2.9 Programs

- Host port: `CONNECT <me> <them> VIA <digi>` on the FM air starts a relayed call; two digipeaters
  answer `WRONG`. The answer is `CONNECTED <me> <them> VIA <digi> NARROW|WIDE`, VARA FM's published
  form. HF still refuses `VIA`.
- Control API: `connect {remote, via: [<digi>]}`; `status` names the digipeater.
- Panel: Setup's *Digipeater* row; a banner while relaying.
- RadioPost (RP-4 `connect`'s `via`) is a later change.

## 3. What it removes

ADR-0124 §2.2's refusal of `VIA` on FM, for one digipeater. Nothing on HF.

## 4. Cost

From session F3's measured timing (frame 0.668 s, header keyed 0.88 s, turnarounds 0.70 and
0.35 s), both hops at one rung: a relayed exchange takes about 2.0 to 2.2 times a direct one; bulk
at rung 5 about 1.95 kbit/s against 3.97 direct; a chat line from caller to called about 3.8 s
against 1.5 s. Estimates; the harness replaces them.

## 5. Steps

1. This ADR.
2. Model: the relay slot and the digipeater role in `GrantedEngine`, the relayed call, a
   three-station simulator, and the formal model's no-collision check with a third station.
3. Port and vectors: relayed sessions in `granted_vectors.json`, replayed by the port.
4. Harness: per-pair paths in the channel server (A and B hidden), relayed scenarios.
5. Daemon, host port, control API, panel, manual.
6. Bench: Winlink Express's Digipeater connection and a chat program through three daemons.
7. Air: home to a third station via the mountain.

## 6. Criteria, set before any run

- **D1, no overlap.** No radiated overlap among A, B and C in any relayed run on the harness, and
  the three-station formal model finds no state where two radiate at once.
- **D2, completion.** A relayed session completes in every scenario where both hops carry the
  lowest rung, including C missing frames, a fade at C, and C missing a whole header.
- **D3, rate.** Bulk through one digipeater at least 0.40 times a direct session at the same rung
  (median of three draws), and a chat line through the digipeater, in each direction, takes at
  most 2.2 times a direct line on the same path (median; amended 2026-12-25, §7.8).
- **D4, nothing else changes.** HF's granted and link vectors, and every direct FM session in the
  vectors and the harness, byte for byte or within the baseline's ranges.
- **D5, a third station.** A station that hears only C holds its calls for the relayed session
  (the reservation, ADR-0120 §2.4) and never keys over it in the harness.

## 7. The model (step 2, 2026-12-16)

Built in `aether_model.link`: the relay slot in `GrantedEngine` (`connect(..., via=)`,
`_relay_start`, `_relay_reserve`, `_note_echo`), the digipeater role (`digipeater.Digipeater`), and
the simulator for any number of stations (`TwoStationSim(others=, hears=, link_snr=)`). The tests
are `model/tests/test_digipeater.py`. Building it changed four things against §2.

1. **C keeps each frame's place and its count** (§2.3 step 2 said C restates the count). C keys its
   relay at the same moment after A's end that all three stations compute, and sends each decoded
   frame at the offset it had in A's transmission. A frame C missed leaves silence where it was.
   So B's anchor, the end of C's relay, is where A, B and C each reckon it, whatever C decoded. A
   restated count would have moved B's anchor by the frames C missed, which A cannot know.
2. **The relayed call is two frames.** The connect body at FM's lowest rung (27 bytes) has no room
   for a third callsign. A relayed call sends the connect body with a new capability bit,
   `CAP_VIA` (0x20), and `count` 1, then a second `CONNECT_REQ` frame whose body is `ViaBody`: the
   caller's and the digipeater's callsigns, 14 bytes. A station of today reads that second frame
   as a connect body too short and ignores it.
3. **An open window holds the slave's transmission and its relay.** When the master leaves a
   window open for the slave to speak first, the slave keys only if its transmission and C's relay
   of it both end inside the window. The first build let the relay run past the window, and the
   master waited twice for every window: a chat line from B took 10.2 s median.
4. **The endpoints hear only the relay.** In a relayed session A and B drop every frame they hear
   from each other directly, and every relay of their own transmission (`_echo_until`). The
   session's timers count an exchange twice (`_exchange_s`).

The relay flag is an attribute of the simulator's frame (`TxFrame.relay`); on the air it is the
frame word (§2.6), FM protocol 3.

### 7.1 Results in the model

| Measure | Direct | Through C | Criterion |
|---|---|---|---|
| Bulk, 40 kB at 22 dB, median of 3 | 53 to 57 s | 115 to 124 s | ratio 0.469, D3 needs 0.40 |
| Bulk, 40 kB at 12 dB, median of 3 | 122 to 143 s | 272 to 292 s | ratio 0.471 |
| Chat line from A (caller), 18 dB, median | 5.32 s | 7.25 s | D3 asked 4.5 s |
| Chat line from B (called), 18 dB, median | 1.4 s | 5.3 s (8.57 s before §7.3) | |

No radiated overlap in any run. Every relayed session in the tests delivers both ways and ends
idle, with field stations' timing (keying lead up to 0.35 s, decode latency with a tail, 0.15 s
deaf after transmitting, two false detections a minute), with C hearing B 8 dB under A, and with A
and B also in reach of each other. A direct call beside a digipeater keys nothing at C. HF's
granted and link vectors and FM's vectors regenerate byte for byte (D4 in the model).

The tests catch a wrong relay time: C keying 0.6 s late overlapped B in 4 of 4 draws, and 0.6 s
early lost the session's data in 3 of 4.

### 7.2 The chat criterion

D3's chat half cannot pass as written. It came from §4's estimate, which assumed the master keys
a line as soon as it is typed. It does not: a master with nothing to send leaves the slave an open
window and waits it out, so a direct line from the caller already takes 5.3 s median in the model.
The relayed line from A, 7.25 s, is 1.36 times direct. The relayed line from B took 8.57 s against
1.4 s until §7.3's change, and takes 5.3 s with it. Changing the criterion is the author's
call (§6 was set before any run).

### 7.3 A relayed keepalive grants one frame

A master that has heard nothing from its slave for `keepalive_s` grants it an answer in place of an
open window (ADR-0069). Direct, that answer has no room: a line typed meanwhile goes as a request
for room, and the next exchange carries it. Relayed, that next exchange costs a whole relayed
exchange more, about 5.4 s, and it decided most of the slow lines from B. In a relayed session the
idle answer now grants one data frame. A slave with nothing to say still sends its header alone,
so an idle relayed link keys no longer. Direct sessions are unchanged. Lines from B: median 8.57
to 5.3 s; bulk unchanged (0.469 and 0.471).

What remains of B's 5.3 s is the relay itself (B's transmission, C's gap and C's relay, about 3.4 s
for a short line) and lines typed too late in an open window to fit with their relay, which go as
a request for room.

Not yet built in the model: the three-station formal check, C missing a whole header on purpose,
and D5's third station.

### 7.4 The port and the air (step 3, 2026-12-16)

`aether_link::digipeater` is the model's digipeater, `GrantedEngine::connect_via` the relayed
call, and the replay vectors carry three relayed sessions with the digipeater's own trace
(`fm-relayed`, `-weak-leg`, `-chat`). The FM air renders a `TxFrame` marked `relay` with the relay
word and hands the engine a heard frame's mark from its word (§2.6); the PHY vectors hold the 512
words and a relayed frame received through an echo.

Levels in a relayed session are not built. An endpoint reads no report from a relay, so A and B
keep the level they had: the default, or what an earlier direct session set. §2.4's calibration
toward C needs C to report each station's level in its relay of the other's transmission; that
waits for the bench (step 6), where the levels can be measured.

### 7.5 The daemon (step 5, 2026-12-16)

`[digipeater] enabled, callsign` (configuration schema 20, live, never in a profile: a relay is
a station's role, not a way of operating) makes the station's `Digipeater`; the callsign is the
station's own when left empty. The station feeds it every frame heard and every announcement
beside the engine, and its relays go out as `Outgoing::Relay`: keyed at `not_before`, dropped past
`not_after` by the same keying gate as an answer, the engine's accounting untouched (a
`KeyWindow` marked `relay` reports to the digipeater, not the engine). An abort leaves a relay on
the air alone: the session is not the station's. Only the FM air renders a relay; HF answers
"this air relays nothing".

A call through a digipeater is the control API's `connect` `via` (a callsign, or a list of one)
and the host port's `CONNECT A B VIA C` on the FM air, answered `CONNECTED A B VIA C NARROW` at
the caller; the station called is not told C's callsign. `status.via` and the `state` events name
it; `status.digipeater` says what the station relays. The panel's Setup step 5 has **Digipeater**
on an FM radio, and the manual's chapter 26 *A digipeater* says what it costs.

`core/aetherd/tests/fm_digipeater.rs` runs three daemons' stations, A and B each hearing only C,
through a seeded channel: the call connects at 17.3 s, 1 500 bytes one way and 400 the other
arrive whole by 28.5 s, the session ends by 38.9 s, C relays 7 transmissions and drops none, and
no two stations' transmissions meet at any receiver. A call through a station with no digipeater
is not answered, and HF refuses one.

### 7.6 The harness (step 4, 2026-12-16)

The channel server takes `heard = false` on a path: the receiver hears nothing of that sender, and
its deafness is judged against the station it does hear. A scenario station's `digipeater = "X"`
turns its `[digipeater]` on, `connect via=X` calls through it, and the run says how many
transmissions the digipeater relayed and dropped. `bench/scenarios/fm/digipeater/` holds five
relayed scenarios (chat, 20 kB bulk, one hop at 14 dB CNR, a 10 Hz Rician fade between A and C,
and a station D that hears only C and calls while the session runs) and two direct twins. Three
draws of each (seeds s, s+1000, s+2000):

| Scenario | Relayed | Direct |
|---|---|---|
| Bulk, 20 kB | 2 712, 2 712, 2 980 bit/s | 5 424 bit/s (all three) |
| Chat, caller to called | 4 s | 2 s |
| Chat, called to caller | 5 s | 2–3 s |
| Weak hop, 4 kB from A | 744 bit/s | |
| Weak hop, 1 kB from B over the weak hop | 55–64 bit/s | |
| Fade at A, 4 kB from A | 280–389 bit/s | |
| Third station, 6 kB | 2 553–2 759 bit/s | |

Every run completes with no collision and no radiated overlap (D1, D2). Bulk is 0.50 to 0.55 of
direct (D3's bulk passes). The chat line from caller to called takes 4 s, inside 4.5 s; the reply
takes 5 s, which §7.2's open question covers. The twelve direct FM scenarios of
`bench/scenarios/fm/` pass on this build with no collision (D4 on the harness).

D5 failed on the first run: D called 27.8 s in, over C's relay at 28.6 s. D's reservation
(`station/reserve.rs`) had learned only the 8.3 s gap between the call and its acceptance, and
A's 8.7 s data transmissions were hidden from it. A relayed frame now holds the station's own
calls `RESERVE_RELAY_S` (34 s: the longest exchange a relayed session has, with the gap margin)
past it, and a relayed DISC twice the plain DISC's hold (`Reservation::heard_relayed`). D then
waited for the session's end in all three draws.

Open: the weak hop's reply runs at a tenth of the strong direction's rate (B's rate controller
measures the hop B to C, which is the one at 14 dB, so the cost is the path's); not checked
against a direct session on a 14 dB path.

### 7.7 The formal check and missed headers (2026-12-25)

`research/digipeater/tla/RelaySlots.tla` is GrantedSlots.tla with C between A and B. A and B hear
only C; C relays what it decoded at the end plus a gap, at most the slack late, for the length of
what it relays, and drops a relay it decoded too late for or while still on the air; B keys at the
relay's end plus a gap, at most the slack late, or forfeits; A anchors on the relay of B's answer
(exchange id checked) or waits the latest moment reckoned with three slacks, as
`GrantedEngine._open_slot` does. Every frame may be lost, a whole header included. TLC finds no
state where two of the three are on the air at once (`_safe`: 16 638 states; `_safe_big`, longer
transmissions, two ticks of slack and decodes up to three ticks late: 317 303 states), and A is
never more than one relayed exchange from keying. The check can fail: C keying one tick past the
slack the others reckon with (`_clate`) and A waiting without the slacks (`_noslackwait`) each
overlap, and `_progress` shows an exchange completes. Its output is in `out/`. Not in it: the call,
open windows and keepalive grants, which the simulator and the harness cover.

`test_the_digipeater_missing_whole_headers_costs_a_silent_slot_and_nothing_else` makes C miss the
control frame of three of A's transmissions, then of B's: the session delivers 6 kB and 3 kB in
full, ends clean, and nothing overlaps. With A giving up its wait at the end of B's slot planted,
it fails both ways. D1 and D2 are met in the model, the formal check and the harness; D3's chat
half waits for the author's pass line (§7.2), and the bench (step 6) needs a Windows PC with
Winlink Express.

### 7.8 The chat criterion, settled (2026-12-25)

The author chose on 2026-12-25, before the rerun: a chat line through the digipeater takes at most
2.2 times a direct line on the same path, in each direction. 2.2 is §4's estimate of a relayed
exchange against a direct one, written before any run. It replaces "4.5 s from caller to called",
which judged one direction and an absolute time that the direct path itself does not meet in the
model (§7.2).

The method, written before the run. `fm-digi-chat` and its twin `fm-direct-chat` (the same path,
30 dB CNR on a 12.5 kHz channel, the same script: a call, then 120 bytes from A, 120 from B, 120
from A, 120 from B), three draws each (`--seeds 3`: seeds 11, 1011, 2011). A line's time is the
harness's: from the `send` on the sender's control API to the last byte counted delivered at the
other end, in air seconds, to the tenth (`session_matrix.py` had printed whole seconds). For each
direction, the median of the six lines of the three draws, relayed over direct, is the ratio; both
ratios at most 2.2 pass. A run that does not connect, deliver every line and end clean is a failed
run, not a slow line, and fails D2. Judged on this build's daemon, no other change.

The run (`0.3.0-beta.27`'s tree, 2026-12-25), every run connected, delivered every line, ended clean,
with no collision and no radiated overlap:

| Line | Through C, six lines | Direct, six lines | Median ratio |
|---|---|---|---|
| A to B (caller to called) | 4.0, 4.1 ×5 s | 2.0 ×6 s | 4.1 / 2.0 = 2.05 |
| B to A (called to caller) | 4.5 ×3, 4.6 ×3 s | 2.4, 2.5 ×2, 2.6 ×3 s | 4.55 / 2.55 = 1.78 |

Both directions pass. The three draws differ by a tenth of a second at 30 dB CNR, so the medians
say little about a weak path, which D3 does not judge. The model's 7.25 s line from A (§7.2) came
from lines typed at random moments of the session; the harness sends each line the moment the
last one arrived, so its lines do not wait out an open window. With D1, D2, D4 and D5 met (§7.6,
§7.7), the ADR is accepted; the bench (step 6) and the air (step 7) remain.
