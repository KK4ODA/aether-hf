# ADR-0152: The FM digipeater relays inside the master's schedule

**Status:** proposed, 2026-12-16 (the author chose "one session, relay slots" on 2026-12-16, after
the design proposal at <https://claude.ai/artifact/K67rP5WX55Ck3bc286k6FY>). Accepted when §6's
criteria pass. Nothing is built yet. FM only; HF unchanged. It reverses the FM proposal's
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

The FM control frame's flags byte has one free bit, `0x10` (the callsign's length uses the low four
bits): `relayed`. In A's header it says the transmission belongs to a relayed session; in C's
header it says this is a relay. The engine's seven bytes do not change. No HF frame changes.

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
  (median of three draws), and a chat line from caller to called in 4.5 s or less (median).
- **D4, nothing else changes.** HF's granted and link vectors, and every direct FM session in the
  vectors and the harness, byte for byte or within the baseline's ranges.
- **D5, a third station.** A station that hears only C holds its calls for the relayed session
  (the reservation, ADR-0120 §2.4) and never keys over it in the harness.
