# ADR-0169: Quick tries first when the station called was not heard lately

**Status:** accepted, 2027-01-01. The author chose candidate M of the faster calling study
(`docs/research/faster-calling/`) and accepted its channel time of 33.7 s for an unanswered call
(§4). No wire change. Owed: the air.

## 1. Context

A call to a station not heard lately was ADR-0126's both-ways tries: `call_tries` H tries, each
the OFDM call and tone-24 back to back (6.41 s), about 11 s apart. Against a scanning gateway
(ADR-0129) a try reaches only when the gateway visits the caller's dial, so the call waited about
11 s for each chance. David ND1J's calls to KK4ODA-1 on 2026-12-31 met the gateway elsewhere at
both tries. Operators compare this with VARA HF, which they see call every few seconds.

## 2. Decision

A call to a station not heard lately starts with `QUICK_FIRST_TRIES` (3) quick tries (the OFDM
call alone, 1.05 s, about 2.9 s apart), then makes its `call_tries` both-ways tries as before. With
the default two: C C C H H. `call_tries`, a host program's `RETRIES` (ADR-0126 §12) and a lasting
call's count (ADR-0129 §2.5) count the both-ways tries; the quick ones come on top. A call to a
station heard lately keeps ADR-0126's plan (C C C S when heard strong, S S when heard weak).

A 500 Hz call makes no quick tries to a station not heard running 500 Hz in the last 15 minutes,
as ADR-0126 §11 has it for a station heard: a 2 300 Hz listener cannot read them
(`GrantedEngine::set_quick_first_tries`, set by the station before each call). The count is
`GrantConfig::quick_first_tries`, which tests of the both-ways try set to 0.

ADR-0058's move to 500 Hz waits for four both-ways tries, as before: the quick tries do not count
toward it (`GrantedEngine::call_quick_tries`, `narrow_after_tries`). A default call does not move.

A scanning station's dwell, linger and `scan_s` are unchanged: they come from the longest gap
before the pause over every plan (`call_gaps`), which is still a both-ways try's. Three dials:
linger 19.3 s, `scan_s` 54 s.

## 3. Evidence

The study's harness (`02-harness.md`, `03-mix.md`; paired by draw against beta.41):

* Calls to a gateway scanning 2 to 4 dials: median time to connect 11.0 s to 6.2 s, paired mean
  difference −5.7 s [−6.5, −4.9], every dial count faster.
* The default call to a gateway scanning three dials: 21 to 40 of 40 connected.
* One channel, good path: 8.2 s to 2.9 s.
* One channel, Moderate −16 dB: 9 to 10 of 20 connected; the first tone part starts 9.2 s later,
  so the calls that connect come up later (median +6.8 s at 2300 Hz), none within 20 s (today 7).
* A lasting call at −16 dB to a scanning gateway: 16 to 18 of 20.
* Two callers that cannot hear each other: radiated overlaps 64 to 62, collisions 46 to 58.
* No invariant fault in 310 runs.

All-quick tries (C C C H C, T4) were as fast but lost weak calls (4 of 20 where today connects 9).

## 4. Costs

* **An unanswered default call holds the channel 33.7 s**, against 24.1 s (both measured as ADR-0126
  R1′ counts it: from the first try to the end of the last try's listening, less the pause). The
  study's line was 30 s; the author accepted the miss. A lasting call keeps its `call_s`, with
  three tries more.
* A weak caller's first tone part goes 9.2 s later.

## 5. What this removes

The bench switch the study ran on, `GrantConfig::unheard_plan`, and the daemon's
`AETHER_UNHEARD_PLAN`; and the both-ways try first to a station not heard lately.
