----------------------------- MODULE RelaySlots -----------------------------
(***************************************************************************)
(* ADR-0152's relay slots: granted slots (GrantedSlots.tla in              *)
(* research/link_arch/tla) with a digipeater C between a master A and a    *)
(* slave B that do not hear each other. C hears both; A and B hear only C  *)
(* (in a relayed session an endpoint takes only relays: a direct frame of  *)
(* the other station is dropped unread, so hearing it changes nothing).    *)
(*                                                                         *)
(* One exchange:                                                           *)
(*   A keys for any length up to MLen. Its header states the end.          *)
(*   C, having decoded it, keys its relay at the end plus Gap, at most     *)
(*   Slack late (CLate in the planted fault), as long as A's transmission  *)
(*   (each frame keeps its place). Decoded too late, or C still on the     *)
(*   air with an earlier relay: the relay is dropped.                      *)
(*   B, having decoded the relay, keys at the relay's end plus Gap, at     *)
(*   most Slack late, for any length up to SLen; too late, it forfeits.    *)
(*   C relays B's transmission the same way.                               *)
(*   A anchors on the end of the relay of B (exchange id checked), or      *)
(*   when it hears nothing waits for the latest moment any of the three    *)
(*   could still be keying, reckoned from its own grant (WaitSlack slacks; *)
(*   the engine waits three, GrantedEngine._open_slot).                    *)
(*                                                                         *)
(* Every frame may be lost, so C may miss a whole header and A or B a      *)
(* whole relay; one that is not lost reaches its engine 0..LMax ticks      *)
(* after its last sample. One global clock: the relay's stated end is      *)
(* where all three reckon it.                                              *)
(***************************************************************************)
EXTENDS Naturals, FiniteSets

CONSTANTS Horizon, MLen, SLen, Gap, LMax, Slack, CLate, WaitSlack

ASSUME /\ MLen >= 1 /\ SLen >= 1 /\ Gap >= 1 /\ LMax >= 0
       /\ Slack >= 0 /\ CLate >= Slack /\ WaitSlack >= 0

Max(a, b) == IF a >= b THEN a ELSE b
Min(a, b) == IF a <= b THEN a ELSE b
None == 99999

VARIABLES
    now,
    aStart, aEnd,      \* A on the air, or None
    bStart, bEnd,
    cStart, cEnd,
    aNext,             \* when A keys next, unless a relay of B lets it go sooner
    xid,               \* A's exchange id, copied by B and by C's relays
    bLo, bHi, bXid,    \* B's window to key in, or None
    cLo, cHi,          \* C's relay window, or None
    cLen, cFrom, cXid, \* what the relay carries: its length, whose, the id
    inbox,             \* frames on their way: [to, at, from, end, len, xid]
    exchanges

vars == <<now, aStart, aEnd, bStart, bEnd, cStart, cEnd, aNext, xid, bLo, bHi, bXid,
          cLo, cHi, cLen, cFrom, cXid, inbox, exchanges>>

Init == /\ now = 0
        /\ aStart = None /\ aEnd = None /\ bStart = None /\ bEnd = None
        /\ cStart = None /\ cEnd = None
        /\ aNext = 0 /\ xid = 0
        /\ bLo = None /\ bHi = None /\ bXid = 0
        /\ cLo = None /\ cHi = None /\ cLen = 0 /\ cFrom = "A" /\ cXid = 0
        /\ inbox = {} /\ exchanges = 0

AOn == aStart # None /\ aStart <= now /\ now < aEnd
BOn == bStart # None /\ bStart <= now /\ now < bEnd
COn == cStart # None /\ cStart <= now /\ now < cEnd

(* A frame ends: lost, or reaches its engine 0..LMax ticks later. *)
Deliveries(to, from, end, len, x) ==
    {{}} \cup {{[to |-> to, at |-> end + l, from |-> from, end |-> end, len |-> len,
                 xid |-> x]} : l \in 0..LMax}

(* The latest A waits after its own transmission of length len, hearing nothing. *)
Latest(len) == len + Gap + WaitSlack + len        \* the relay of A
               + Gap + WaitSlack + SLen           \* B's slot
               + Gap + WaitSlack + SLen           \* the relay of B
               + Gap

AKey ==
    /\ aStart = None /\ now = aNext
    /\ \E len \in 1..MLen:
         /\ aStart' = now /\ aEnd' = now + len
         /\ aNext' = now + Latest(len)
    /\ xid' = 1 - xid
    /\ UNCHANGED <<now, bStart, bEnd, cStart, cEnd, bLo, bHi, bXid, cLo, cHi, cLen, cFrom,
                   cXid, inbox, exchanges>>

AEnd ==
    /\ aStart # None /\ now = aEnd
    /\ \E d \in Deliveries("C", "A", now, aEnd - aStart, xid): inbox' = inbox \cup d
    /\ aStart' = None /\ aEnd' = None
    /\ UNCHANGED <<now, bStart, bEnd, cStart, cEnd, aNext, xid, bLo, bHi, bXid, cLo, cHi,
                   cLen, cFrom, cXid, exchanges>>

(* C decodes a transmission of A or B and schedules its relay; still on the air with an
   earlier relay, or too late for the slot, it drops it. A later decode replaces a relay
   scheduled and not yet keyed, as the digipeater's single _due does. *)
CGets ==
    \E f \in inbox:
      /\ f.to = "C" /\ f.at = now
      /\ inbox' = inbox \ {f}
      /\ IF cStart = None /\ now <= f.end + Gap + CLate
           THEN /\ cLo' = Max(now, f.end + Gap) /\ cHi' = f.end + Gap + CLate
                /\ cFrom' = f.from /\ cXid' = f.xid /\ cLen' = f.len
           ELSE UNCHANGED <<cLo, cHi, cFrom, cXid, cLen>>
      /\ UNCHANGED <<now, aStart, aEnd, bStart, bEnd, cStart, cEnd, aNext, xid, bLo, bHi,
                     bXid, exchanges>>

(* C keys its relay at any tick of its window, for the length of what it relays. *)
CKey ==
    /\ cLo # None /\ cStart = None /\ cLo <= now /\ now <= cHi
    /\ cStart' = now /\ cEnd' = now + cLen
    /\ cLo' = None /\ cHi' = None
    /\ UNCHANGED <<now, aStart, aEnd, bStart, bEnd, aNext, xid, bLo, bHi, bXid, cLen, cFrom,
                   cXid, inbox, exchanges>>

CEnd ==
    /\ cStart # None /\ now = cEnd
    /\ \E d \in Deliveries(IF cFrom = "A" THEN "B" ELSE "A", cFrom, now, cLen, cXid):
         inbox' = inbox \cup d
    /\ cStart' = None /\ cEnd' = None
    /\ UNCHANGED <<now, aStart, aEnd, bStart, bEnd, aNext, xid, bLo, bHi, bXid, cLo, cHi,
                   cLen, cFrom, cXid, exchanges>>

(* B decodes the relay of A: its slot starts Gap after the relay's end; it keys at most Slack
   late, and forfeits a slot it decoded too late for. *)
BGets ==
    \E f \in inbox:
      /\ f.to = "B" /\ f.at = now
      /\ inbox' = inbox \ {f}
      /\ IF bStart = None /\ now <= f.end + Gap + Slack
           THEN /\ bLo' = Max(now, f.end + Gap) /\ bHi' = f.end + Gap + Slack /\ bXid' = f.xid
           ELSE UNCHANGED <<bLo, bHi, bXid>>
      /\ UNCHANGED <<now, aStart, aEnd, bStart, bEnd, cStart, cEnd, aNext, xid, cLo, cHi,
                     cLen, cFrom, cXid, exchanges>>

BKey ==
    /\ bLo # None /\ bStart = None /\ bLo <= now /\ now <= bHi
    /\ \E len \in 1..SLen: bStart' = now /\ bEnd' = now + len
    /\ bLo' = None /\ bHi' = None
    /\ UNCHANGED <<now, aStart, aEnd, cStart, cEnd, aNext, xid, bXid, cLo, cHi, cLen, cFrom,
                   cXid, inbox, exchanges>>

BEnd ==
    /\ bStart # None /\ now = bEnd
    /\ \E d \in Deliveries("C", "B", now, bEnd - bStart, bXid): inbox' = inbox \cup d
    /\ bStart' = None /\ bEnd' = None
    /\ UNCHANGED <<now, aStart, aEnd, cStart, cEnd, aNext, xid, bLo, bHi, bXid, cLo, cHi,
                   cLen, cFrom, cXid, exchanges>>

(* A decodes the relay of B's answer to its current grant: it keys Gap after it. *)
AGets ==
    \E f \in inbox:
      /\ f.to = "A" /\ f.at = now
      /\ inbox' = inbox \ {f}
      /\ IF f.xid = xid
           THEN /\ aNext' = IF aStart # None THEN aNext
                            ELSE Max(now, Min(aNext, f.end + Gap))
                /\ exchanges' = exchanges + 1
           ELSE UNCHANGED <<aNext, exchanges>>
      /\ UNCHANGED <<now, aStart, aEnd, bStart, bEnd, cStart, cEnd, xid, bLo, bHi, bXid, cLo,
                     cHi, cLen, cFrom, cXid>>

(* Time moves on only when nothing is due now; a window may be left open to its last tick. *)
Due == \/ (aStart # None /\ now = aEnd)
       \/ (bStart # None /\ now = bEnd)
       \/ (cStart # None /\ now = cEnd)
       \/ (aStart = None /\ now = aNext)
       \/ (bLo # None /\ bStart = None /\ now = bHi)
       \/ (cLo # None /\ cStart = None /\ now = cHi)
       \/ \E f \in inbox: f.at = now
Tick == /\ ~Due /\ now < Horizon /\ now' = now + 1
        /\ UNCHANGED <<aStart, aEnd, bStart, bEnd, cStart, cEnd, aNext, xid, bLo, bHi, bXid,
                       cLo, cHi, cLen, cFrom, cXid, inbox, exchanges>>
Done == /\ now = Horizon /\ ~Due /\ UNCHANGED vars

Next == Done \/ AEnd \/ BEnd \/ CEnd \/ AGets \/ BGets \/ CGets \/ AKey \/ BKey \/ CKey \/ Tick
Spec == Init /\ [][Next]_vars

(* ── properties ─────────────────────────────────────────────────────── *)
TypeOK == /\ now \in 0..Horizon /\ xid \in {0, 1}

(* I1 with a third station: no two of A, B and C on the air at the same tick. *)
NoOverlap == /\ ~(AOn /\ BOn) /\ ~(AOn /\ COn) /\ ~(BOn /\ COn)

(* Bounded recovery: A is never more than one relayed exchange from keying. *)
BoundedSilence == aNext <= now + Latest(MLen)

(* Liveness witness for the config that wants it: a relayed exchange can complete. *)
NeverAnExchange == exchanges = 0
=============================================================================
