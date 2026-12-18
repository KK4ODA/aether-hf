# ADR-0158: Chat outside a session, and the ordered roll call

**Status:** accepted 2026-12-18 (the proposal's step 4; decisions D3 and D5); built, judged on
the harness (`docs/research/aether-chat/03-step4-gate.md`). Not on the air.

## 1. Context

A net sends bulletins to every station, asks a station a question without a session, and calls
the roll. A session is one caller and one called station, and each costs a call and a closing.
ADR-0156 gave chat a datagram frame type of its own, so records can go outside a session. Three
things were left: how a message to one station outside a session is confirmed, how a broadcast
is answered without every station keying at once, and what a missed answer means.

## 2. Decision

### 2.1 Three kinds of datagram

- **A broadcast** (to nobody) carries a counter series of its own, asks no receipt and goes
  once. It is kept in the conversation `ALL`, sent and received; a receiver keeps it once by
  sender, store and counter.
- **A message to one station** uses that station's counter series, the series a session uses.
  The station answers with a receipt datagram that names the message (the receipt's referred
  counter) and says what it holds ("up to"). With no receipt, the message goes once more at
  half the time the operator allowed (60 s unless said, at most 600 s); at the full time it is
  **unanswered** and goes in the next session with that station, by the session's rules. Nothing
  is lost and nothing is shown twice, since the counter is the same.
- **A roll call** (kind 13) is a broadcast naming 1 to 32 stations in order, with a gap and a
  slot length in tenths of a second. Station *i* keys its check-in (kind 11, referring to the roll
  call) `gap + i × slot` after the roll call ends as it heard it, and may start up to 1 s late.

### 2.2 Slots

Net control sizes the slot from the air one check-in takes at the datagram rung (tone-36), plus
1.5 s for the keying's lead and tail, the receiver's deafness after its release, and clocks a few
tenths apart. The gap is 1.5 s, so the answering stations' receivers have finished with the roll
call. A check-in carries at most 16 bytes of words (the station's tactical call), so it fits its
slot. Seven stations at 500 Hz take about 88 s.

A station that heard a roll call, named or not, keeps its own chat datagrams off the air until
every slot has passed. Net control too: its first harness runs keyed a datagram into the third
slot.

A check-in keys in its slot without waiting for a clear channel; every other chat datagram waits
for a clear channel as any datagram does.

### 2.3 Missed answers

Net control marks a station answered when its check-in arrives, with the SNR and the words, and
missing when every slot and 4 s more have passed. A missing station is not called again by
itself: net control decides (step 6's table). A check-in asks no receipt.

### 2.4 Automatic transmissions

Receipts and check-ins are the station's own automatic transmissions (D6): none goes while chat
transmissions are suspended or the station is under automatic control. A broadcast, a message
and a roll call are the operator's own acts and go whatever the switch says.

### 2.5 Timers

The receipt's timer, the half-time resend, the roll call's end and the quiet after it run on the
station's clock (the audio's), not the wall clock, so a harness running slower than real time
and a card that stalls keep them in step with the air.

## 3. What it removes

Nothing on the air: frame type 3 was already chat's. A message to one station with no session up
no longer waits for a session to go: the operator chooses **In a session** or **On the air now**.

## 4. Judged

The criteria, set before the runs (proposal, *Gates*): with 7 stations at 0 dB, every answer heard
by net control in at least 9 of 10 draws, no two answers overlapping on the air; a directed
message to a station that does not answer reports no answer within its time. Results in
`docs/research/aether-chat/03-step4-gate.md`.

## 5. Not built

Broadcast files in pieces (step 5, D7). A roll call that names a tactical call rather than a
callsign. Calling a missing station again by itself.
