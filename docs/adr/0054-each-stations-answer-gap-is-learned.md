# ADR-0054: Each station's answer gap is learned from its asking again

**Status:** accepted, 2026-10-09. Daemon only (`station/gaps.rs`: `LearnedGaps`; `Station::answer_gap_s`,
`learn_gap`, `hand_over`; the stations-heard list's `answer_gap_ms`). No wire change, no configuration key.

## 1. Context

`[radio] answer_gap_ms` (ADR-0036) holds every transmission until a gap after the last frame heard, for
a station whose radio is keyed by VOX: its interface keeps the transmitter on, deaf, for its DLY time
after the audio stops, and an answer keyed into that hold is never heard. It is one number for every
station. KE4QCM's FT-100 (VOX, a USB codec, `ptt = none`) lost KK4ODA-1's probe answers and an
acceptance on 2026-10-09 with KK4ODA-1's gap at 500 ms, while the other testers need none: a number
long enough for his hold costs every exchange with everyone else.

The same morning his computer fell seconds behind its audio (189 slow passes, 27 s once, 21.6 s of
audio dropped; the receiver costs 0.08–0.10× real time here on noise and under every QRM model). A gap
cannot help that: the stalls come at random. The heartbeat (beta.95) now says which a slow pass is.

## 2. Decision

1. **A station's gap is learned from the one sign that the answer to it was lost: it asks again.** A
   caller whose call was accepted calls again — and each try the station answers with its acceptance
   again and is not heard says so again; a station whose probe was answered probes again within a
   minute (`PROBE_AGAIN_S`, `CALL_AGAIN_S`). Each raises that station's gap by `STEP_S` (250 ms), to
   `MOST_S` (2 s), and is logged: *answer gap for KE4QCM now 750 ms: it called again after its call was
   accepted*.
2. **A session whose first acceptance was heard eases it by `EASE_S` (25 ms)**, a tenth of a step, so a
   gap learned on one bad evening fades over ten clean sessions. A session that needed a second
   acceptance eases nothing.
3. **The gap used is the larger of the operator's and the learned one** of the station answered: the
   other end of the session, or — idle — the last station to call or probe this one.
4. **The learned gaps are kept in the stations-heard list** (`answer_gap_ms`, by base callsign: the gap
   belongs to the radio, whatever SSID it calls under) and seeded at start, as bandwidths are.

A repeated call is not only ever a VOX hold — an acceptance may simply fade — but a step costs a
quarter second on that one station's exchanges and nothing on anyone else's, and clean sessions take it
back.

## 3. Measured

The scenario harness, `80m-vox-caller-learned-gap-500` (the caller's radio holds 900 ms after its audio,
deaf, with 100 ms of recovery; the called station's gap 0; five sessions of a call, 200 bytes and the
caller's disconnect), four seeds:

| build | passing | air | collisions |
|---|---|---|---|
| beta.94 | 0/4 (most calls never connected in 240 s) | 2400 s (ran out) | 53+ |
| learned, easing 100 ms | 1/4 (the 4th session lost its message in three) | 386–730 s | 24–34 |
| **learned, easing 25 ms** | **4/4, 20/20 messages** | **313–345 s** | **15–17** |

In every seed the gap reaches 1000 ms within the first call (four lost acceptances) and eases to 900 ms
over the next four sessions. At 100 ms a session it fell to 700 ms by the fourth, under the hold.

## 4. Not done

* The VOX station saying its own hold in its calls: only it knows its DLY, and that is the complete
  answer, but it needs a protocol change and the operator to enter the number.
* A gap for a station that only ever receives from this one: nothing it does says an answer was lost
  until it asks again.

## 5. Amendment (2026-11-18): asking again counts from the answer on the air

Report 19 §7 (`docs/research/link-architecture/19-radiopost-p2p-40m-beta164.md`): the house learned
a longer gap for `WD5EMA` at each of the mobile's both-ways calls (ADR-0126), 75 → 325 → 575 ms over
two sessions. A both-ways try is accepted at its OFDM part, and the acceptance keys once its tone part
has ended. The tone part is decoded after the acceptance was decided and before it went out, and
`called` read it as the caller asking again: the decode time against the decision.

Now each answer is watched from the moment it is keyed. A call or probe says the answer was lost only
when it began on the air after that keying, within `CALL_AGAIN_S` or `PROBE_AGAIN_S` of it. An answer
decided and never keyed (the rules refused it, its slot passed) says nothing.

* `LearnedGaps::aired(Answer, at_s)`: the first keying after the decision is the answer's.
  `called` and `probed` take the frame's start on the air (`SoftFrame::t_start`), not the time it was
  decoded.
* The station notes what each rendered transmission answers (`answer_in`: an acceptance, a
  `CONNECT_ACK`, a `PROBE_ACK`; `Station::answer_rendered`) and tells the gaps when it keys it.
* Removed: counting a repeat from the decision.
* Tests: `a_call_begun_before_the_acceptance_went_out_did_not_miss_it` and
  `an_answer_never_keyed_was_never_missed` (`gaps.rs`), and
  `a_both_ways_try_heard_whole_teaches_the_called_station_no_gap` (`station.rs`, two stations over
  real audio; it fails on the rule before).

No wire change, no configuration key. A gap already learned this way is eased by clean sessions, as
any other.

## 6. Amendment (2026-12-11): a raise waits for the caller's word on the path

KK4ODA-1's learned gap for KG9NI stood at 1925 ms on 2026-12-10 and went to the 2 s ceiling at
05:04Z on 12-11, after two of its acceptances on the tone floor were lost. KG9NI declares a
700 ms turnaround. Its headers in the session that followed said it heard KK4ODA-1 at -21 dB, and
its disconnect at -21 dB; the stations-heard history shows it at -16 to -21 dB on 80 m on other
evenings too. The tone floor's control threshold is -19.5 dB, its 10 % frame-error point. The
acceptances were lost to the path, and each raise cost every later exchange with KG9NI 0.25 s.

Now a raise from a lost acceptance is provisional until the session that follows reports how the
caller hears this station (ADR-0021). A reading under the control threshold of the family the
acceptance went in, plus `WEAK_MARGIN_DB` (3 dB), takes the raise back: the gap is put back to
what it was, and the log says *answer gap for KG9NI now 1925 ms: raise taken back: it hears this
station at -21 dB, so its acceptance was lost to the path, not to a gap*. A reading at or over it
keeps the raise. So does a session that ends with no report, as before: nothing tells the two
apart then, and the VOX caller that never hears an acceptance is the case the raise is for.

* `LearnedGaps::aired(Answer, at_s, threshold_db)`: the threshold of the family the answer went in
  (`answer_in` says whether it went on the floor). `heard_there(callsign, heard_db)` judges the
  provisional raise once; `session_ended` lets it stand.
* The station passes the other station's report each pass while the session is up, and its
  disconnect's report at the session's end (`gap_heard_there`, `finish_session`).
* A raise at the ceiling says nothing: the log had said "now 2000 ms" again at each lost
  acceptance.
* Probes are unchanged: no session follows a probe, and none reports.
* Tests: `a_raise_is_taken_back_when_the_caller_hears_this_station_under_the_floor`,
  `a_raise_stands_when_the_path_carried_the_acceptance_or_nothing_says` and
  `an_ordinary_acceptance_is_judged_against_its_own_threshold` (`gaps.rs`).

What it costs: a VOX caller that also hears this station under the threshold plus 3 dB learns no
gap. Its acceptances are lost to the path as much as to its hold, and a longer gap would not bring
it through. A gap already raised on a weak path is not taken back by this change; clean sessions
ease it 25 ms each. No wire change, no configuration
key.

## 7. Amendment (2026-12-31): a gap with no loss on record comes down a step a session

KK4ODA-1 still kept 1950 ms for KG9NI on 2026-12-30. The gap was learned on 2026-12-10 from
acceptances lost on a -18 dB path, before §6 could take such a raise back, and clean sessions
eased it 25 ms each. KG9NI declares a 700 ms turnaround and keys in 0 ms, so the gap cost about
2 s in every exchange with it, and it needed 48 more clean sessions to stop. W9SSJ (2000 ms,
2026-12-26), KV5R and IZ5FSA hold gaps of the same kind. K4NWX's radio does need about 1 s: its
acceptance was lost at 750 ms and heard at 1000 ms on 2026-12-15.

Now each station's gap remembers the largest gap its acceptance was lost at (`lost`, raised by
every raise, taken back with a raise §6 takes back). A clean session eases the gap by a whole step
(`FAST_EASE_S`, 250 ms) down to one step above that mark, and by 25 ms below it, as before. With
no loss on record the gap comes down 250 ms a session to nothing: 1950 ms is under 750 ms, where
a station declaring 700 ms is asked no wait at all, after five clean sessions. K4NWX's 1000 ms
over a loss at 750 ms eases 25 ms a session, as before.

* `LearnedGaps.lost`, `lost_s`; `Learned.lost_s`; `remember(callsign, gap_s, lost_s)`.
* The stations-heard list keeps the mark as `answer_gap_lost_ms` beside `answer_gap_ms`; an older
  build reads the file and ignores it. A gap remembered from before this change has no mark, so it
  comes down fast. If the station still needs it, its next lost acceptance raises it a step and
  records the mark.
* Tests in `gaps.rs`: `a_gap_with_no_loss_on_record_comes_down_a_step_a_clean_session`,
  `a_gap_a_step_above_its_loss_eases_slowly`, `a_lost_answer_marks_the_gap_it_was_lost_at`.
* The harness writes a remembered gap into a station's stations-heard list
  (`remembered_gaps`, `session_matrix.py`). Scenarios `40m-unneeded-learned-gap-2300` (1950 ms
  kept for a caller that needs none) and `80m-vox-caller-old-gap-500` (1000 ms kept, no mark, for a
  caller whose VOX holds 900 ms).

What it costs: a gap remembered without a mark for a station that needs it comes down fast once,
and may lose an acceptance on the way; the caller's next try is answered, and the mark then holds
the gap. No wire change, no configuration key.

### Measured

The pass lines were agreed with the author before any run. Harness, today's build (beta.40)
against this one, paired by draw:

* 1950 ms kept for a caller that needs none (`40m-unneeded-learned-gap-2300`, 12 draws): the gap
  came down 1950, 1700, 1450 ms and on to nothing by the eighth session in every draw. The called
  station's wait before its answers fell from 2.37 to 0.37 s, its waits over ten sessions from a
  median 80 to 36 s, and the run's air from 491 to 442 s. The median session time of sessions 6
  to 10 fell from 20.1 to 17.8 s, past the line's 1.5 s. A first pass of 4 draws had missed it:
  the data's fading moves one session by 5 to 15 s.
* The VOX caller of §3 (`80m-vox-caller-learned-gap-500`, two passes of 4 draws): 20 acceptances
  lost against 18, which misses the line "no more lost". The new rule did not act in any run:
  every decrease was 25 ms or a take-back, as before. Today's build lost 3, then 1, on the same
  draw in the two passes.
* 1000 ms kept with no mark for a caller whose VOX holds 900 ms (`80m-vox-caller-old-gap-500`):
  at 4 dB the path lost acceptances in both builds alike (21 and 20 raises); at 12 dB both builds
  lost the first acceptance of every session and climbed alike, 1250 to 2000 ms. A strong call is
  answered at a fixed time, which the learned gap does not move, so neither case judges the rule;
  its line, at most one acceptance lost after the first session, missed in both builds.
* Every run passed the harness: 32 runs a build.

A first build logged "now 2000 ms" again when only the loss mark moved at the ceiling; such a
change is now kept and not said (`Learned.why` empty).
