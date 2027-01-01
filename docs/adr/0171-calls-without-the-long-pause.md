# ADR-0171: Calls without the long pause, and six tries by default

**Status:** accepted, 2027-01-01. The author chose candidate R of the study of silences in a call
(`docs/research/faster-calling/04-plan-silences.md`, `05-silences-results.md`), accepted its
narrow miss without a rerun ("build R, no more testing"), and set the default **Call tries** to 6.
No wire change: only the caller changes. Owed: the air.

## 1. Context

A call made its tries one after another, each after the slot its acceptance would take, except
the last: before it came ADR-0126 §7's pause, 15 s and a random part of up to one try's length,
kept so that two tries would not fall in one slow fade and two callers who met on one try would
seldom meet on the next (§9). That pause was the longest silence in every call, 22 to 27 s,
while the operator waited. The author, calling RadioPost gateways on 2027-01-01, judged it too
much empty time; ARDOP, VARA and Mercury call at short intervals. A busy channel is welcome: other
stations hear it and stay off.

## 2. Decision

1. A call makes no pause. Each try goes as soon as the slot granted to its acceptance is over,
   plus the random part of §3. The plans are ADR-0126's and ADR-0169's as they were: C C C then
   both-ways tries for a station not heard lately, C C C then floor tries for one heard strong,
   floor tries for one heard weak. `call_pause_s` stays in the configuration only to describe
   callers of earlier versions.
2. **Call tries** is 6 by default (`GrantConfig.call_tries`, `[radio] call_tries`). An unanswered
   default call takes 77 s to a station not heard lately (nine tries), 59 s to one heard strong
   (eight), 57 s to one heard weak (six), at either bandwidth. Two tries take 15 to 27 s.
3. A scanning station keeps lingering as before. `call_gaps`, which sets a scan's dwell and linger
   (ADR-0129 §2.3), still counts the pause an earlier caller makes
   (`call_offsets(plan, paused=True)`), so a gateway of this version still waits long enough for
   such a caller. A lasting call (`call_s`) fits its tries to the time without a pause
   (`tries_lasting`), so it makes as many tries as before or more.
4. Configuration schema 25 (`six_call_tries`): a file that names `call_tries = 2`, the old
   default, gets 6. Setup writes every setting, so a file saying 2 is nearly always a station that
   never chose. Another number stays. The shell's `SCHEMA_HISTORY` gains `("0.3.0-beta.48", 25)`.

## 3. A random part in every gap

Without the pause two stations that start calling together keep in step: both tries of every
pair fall on each other. This happens. A call waits for a clear channel (`held_for_busy`), so
two stations waiting for one busy channel start the moment it clears. In the model, two calls
0 to 1 s apart connected in 0 of 24 draws without a random part; from 1.5 s apart they connected.

So each try but the last goes later than its slot allows by a uniform draw, `rng.uniform(0,
room)`, with `room = min(call_jitter_s, longest_gap − gap, longest_silence − silence)`.
`call_jitter_s` is 1.5 s. `longest_gap` and `longest_silence` are the longest gap between two
tries' starts and the longest silence between tries of any call this engine makes without the
pause (`jitter_room`, over every plan of 2 to 15 tries): 13.0 s and 6.6 s on both airs. The first
bound keeps every gap within what a scanning gateway lingers for (`call_gaps().0` is the same
13.0 s); the second keeps the longest silence in a call at 6.6 s. The draw is taken at every try
sent but the last, even when the room is 0, so the model and the port draw alike.

Checked in the model before it was built into the port: 240 of 240 pairs of calls connected
(500 and 2300 Hz; the station called not heard, heard at −14 dB and at 20 dB; the calls 0, 0.3,
0.6 and 1.0 s apart; ten seeds each). `test_simultaneous_calls_resolve_to_one_session` again
starts both calls at once.

## 4. Evidence and the miss accepted

On the harness (`05-silences-results.md`, 360 calls an arm, one daemon build with a bench switch,
without §3's random part): the longest silence fell from 22.1 to 24.1 s to 4.6 to 6.6 s; scanning
gateways 120 of 120 connected, median 9.9 s as today; good one-channel paths 40 of 40, median
6.0 s as today; no invariant fault, no radiated overlap. Weak paths: five cells of six equal or
better, 85 against 82 connected over all six. One narrow miss: a weak fixed-dial Moderate 2300 Hz
call connected 10 of 20 against 14, the line 12. The paired difference had an interval of −11 to
+78 s, and the Good cell, the slow fade the pause was for, went the other way (13 against 10).
The author accepted the miss and asked for no rerun. Those runs had two tries; six tries call a
weak station for longer than either arm did.

## 5. Consequences

- The default call holds the channel for up to 77 s unanswered, where it held it for about 49 s.
  The author's rule: channel time for an unanswered call does not matter.
- ADR-0058's move to 500 Hz now applies to the default call: a 2300 Hz call of six tries to a
  station not known to run 2300 Hz goes on at 500 Hz for its last tries after four full tries
  (the quick tries do not count). With two tries it never did.
- The manual shows a call's tries in time (`tools/manual/figures.py` `calls`, drawn from the
  model) in *Call*, and **Call tries** says 6 is the default.
- Removed: `pause_before_next` and the pause in a call this version makes. Added:
  `call_jitter_s`, `jitter_before_next`, `jitter_room`, `call_offsets`'s `paused`. The granted
  vectors carry both forms of every plan's offsets and the jitter's room, and the sessions that
  call draw the random parts.

## 6. Tests

Model: `test_a_call_nobody_hears_leaves_no_long_silence` (2 and 6 tries, every silence at most
7 s), `test_a_call_makes_six_tries_by_default`, `test_a_try_goes_later_by_its_random_part_alone`,
the offsets test (paused and not), `test_simultaneous_calls_resolve_to_one_session`. Port:
`granted_vectors.rs` replays the calls and compares offsets, gaps and room. Daemon:
`a_file_with_the_old_default_of_two_tries_gets_six` and the fixture
`0.3.0-beta.47-calls.toml`.
