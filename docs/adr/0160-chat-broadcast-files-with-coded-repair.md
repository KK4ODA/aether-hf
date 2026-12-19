# ADR-0160: Chat files to every station, in coded pieces repaired by count

**Status:** accepted 2026-12-18 (the proposal's step 5b; decision D7); built, tested in the chat
service. Not on the air.

## 1. Context

A net control station often has one file for every station on the net: an ICS-213 with a map, a
frequency list, a shelter roster. ADR-0159 carries a file to one station in a session. Sending it
to seven stations that way takes seven sessions, one after the other.

A datagram to every station reaches all of them at once, but each listener loses different
pieces: one fades at minute 2, another hears a neighbour's QRM at minute 5. If each listener asks
for the pieces it lost by number, the sender resends the union of every list, and the requests
themselves fill the channel. Two published designs answer this without asking by number. FLAMP
sends a file in blocks and lets any station that holds the whole file fill another's gaps.
Ragtime-style repair has listeners ask only for a count, and the sender answers with new coded
pieces, each of which helps every listener short of any piece.

Decision D7 (2026-12-18) chose coded pieces, repair by count, and any station may fill.

## 2. Decision

### 2.1 The code

A file is cut into `k` pieces of `P` bytes (`k` at most 256), the last padded with zeros. Piece
`i` for `i < k` is the file's own piece `i`. Piece `i` for `i >= k` is the sum, over GF(256)
with polynomial 0x11d, of the `k` own pieces, each multiplied by a coefficient drawn from `i`:
SplitMix64 seeded with `i`, eight bytes a draw taken least significant first, a zero byte
skipped. Any `k` pieces whose coefficient rows are independent give the file. Random rows over
GF(256) are independent with probability above 0.996 at the `k`-th piece, and almost surely one
or two pieces later.

The code hides nothing: the generator and the field are published, and the reference model
(`model/aether_model/chat/coding.py`) reads a file from its pieces with no key.

### 2.2 Records

Three record kinds, all with counter 0, name the file by its id, the first 4 bytes of its
SHA-256:

- **Seal** (kind 8): file id, piece count `k`, piece size `P`, pieces sent so far, and a window
  in tenths of a second (1 to 3000). A round is over; a listener short of pieces says so within
  the window.
- **Repair** (kind 9): file id and the number of pieces still needed (1 to 256).
- **Piece** (kind 14): file id, index (a varint of up to 5 bytes), and `P` bytes.

The offer is the ordinary file offer (kind 5) of the sender's broadcast series. Counter 0 lets a
station that did not offer the file still seal and fill it.

### 2.3 Sizes

Each piece goes in a datagram of its own, at the datagram rung (tone-36), at most two fragments:
`P` is the largest piece whose datagram fits, about 40 bytes. A file is then at most 256 pieces,
about 10 kB. Larger files go to each station in a session (ADR-0159).

### 2.4 Rounds

1. The sender sends the offer, then `k + ceil(k/10)` pieces, then a seal with the offer again
   for a listener that missed it. It hands the station two datagrams at a time and the next as
   each is reported sent, so the datagram queue keeps room.
2. A listener keeps every piece it hears, from any station, in a decoder.
3. A listener short at a seal sends a repair at a random moment in the first 70 % of the
   window, and none if it heard another repair asking as many or more. Each listener draws its
   moment from a generator stirred with its own journal's store number and the time, so two
   listeners that heard one seal draw different moments. A listener that heard pieces and no
   seal sends one repair 60 s after the first round should have ended, reckoned from the pace
   of the pieces it heard, never during that round. A repair that no piece, seal or fill
   answers within the window, 12 s, 30 s and 30 s more (102 s) is asked again, at a random
   moment in the next 21 s. A listener sends at most 4 repairs a file.
4. After the window and 12 s more, the sender sends `n + ceil(n/4) + 1` new pieces, where `n`
   is the largest need it heard, then seals again. A file goes in at most 4 rounds.
5. A listener that holds `k` independent pieces rebuilds the file, checks its SHA-256 against
   the offer, and keeps it in the sender's folder. It is never opened or run.
6. A station that holds the whole file (the sender after its rounds, or a listener) and hears a
   repair that no seal or piece of the file answers within the window, 12 s and 30 s more,
   sends up to 12 pieces with indexes from 2^16 upward (from a random start) and a seal with 0
   pieces sent.

### 2.5 Automatic transmissions

The first round is the operator's act and goes whatever the suspend switch says. Later rounds,
repairs and fills are chat's own: none goes while chat is suspended, and repairs and fills not
under automatic control or while the station does not offer chat.

### 2.6 Datagrams wait for a frame arriving

The roll call gate (03-step4-gate.md) found a receipt datagram keyed 5.5 s into net control's next
datagram: on a 0 dB fading path the busy detector's hangover ran out between the frame's fades.
A datagram that waits for a clear channel now also waits while the receiver has announced a
trusted frame arriving (`rx_until`). This adds a hold in the datagram queue and leaves the busy
detector unchanged.

## 3. Consequences

- A file reaches every listener at once. The air spent on repair grows with the worst
  listener's loss, not with the number of listeners.
- A file to every station is limited to about 10 kB.
- A filler sends at most 12 pieces a repair, so a listener far behind needs the sender.
- Repairs from several listeners can collide. The moments each listener draws, the suppression
  rule and the unanswered repair asked again make it rare and recoverable.

### 3.1 Amendment 2026-12-19: the first gate's two collisions

The first draws of `80m-chat-castfile-500` (draw s1515) held the file at 2 of 5 listeners. Two
faults: the listener at -8 dB used the 60 s rule while the sender was still sending its first
round back to back, and keyed over it; and three listeners keyed their repairs within 11 ms of
each other, since every listener's generator started from 0 and drew the same moment. The
sender heard none, so it ended after one round, and nobody asked again. Now the generator is
stirred with the store and the time, the 60 s rule counts from the round's reckoned end, and
an unanswered repair is asked again (§2.4 rule 3).

## 4. What it removes

Nothing: kinds 8, 9 and 14 were reserved for this. The refusal "a file goes to one station, in a
session" for a file to every station is gone.

## 5. Criteria

The harness gate: one sender and five listeners at mixed SNR on 80 m at 500 Hz. Every listener
holds the file whole, and the air spent after the first round (later rounds, repairs and fills)
is under 30 % of the first round's.
