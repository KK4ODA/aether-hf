# Shorter calls and endings: the plan

Written 2026-12-28, before any run, under the author's rule of 2026-12-23: the goal, the metric
and the pass lines are settled first, and a verdict changes only when a measurement changes.
Anything changed after a run goes in an amendment at the end, with its date and its reason.

This is a study. It changes no released build and no air protocol. It ends with ranked options,
each with its measured or modelled saving and its risk, and the author decides what is built.
Options that need no change on the air are marked, since they could ship sooner.

## 1. The question

How much time can a short everyday session save in calling, ending and identification, and what
does each saving risk?

What is known (thread "Measure session setup cost on HF", 2026-12-16): 13 field sessions of
100 B to 1.1 kB, 1,074 s in all, from 2026-12-11 to 12-16. Calling took 22 % of the air time,
ending and identifiers 20 %, gaps 20 %, control frames 16 %, new data 18 %, resends 5.5 %. The
median session was 57 s, of which 11 s was the call and 14 s the ending. Those builds were
beta.199 to 0.3.0-beta.1; the sample is small. Section 3.3 checks it on newer sessions.

## 2. The goal and what may not be lost

**Goal.** A shorter time from the moment the program asks for the call to the moment the channel
is free again, on the short sessions operators run every day: mail checks, one message each way,
P2P text.

**May not be lost:**

1. **Reach.** No fewer calls answered on weak paths.
2. **The channel.** No added collisions with other stations or between Aether stations. No saving
   comes from listening less: the busy detector, the wait for a clear channel and the scanning
   dwell are not touched (the channel-access review stopped on 2026-12-26 by the author's word).
3. **Identification.** Every rule of §97.119 still met, as the rules files hold it. The text, read
   2026-12-28 from the eCFR: "(a) … must transmit its assigned call sign on its transmitting
   channel at the end of each communication, and at least every 10 minutes during a
   communication … (b)(1) By a CW emission. When keyed by an automatic device used only for
   identification, the speed must not exceed 20 words per minute; … (b)(3) By a RTTY emission
   using a specified digital code when all or part of the communications are transmitted by a
   RTTY or data emission". An option that rests on a new reading of that text is the licensee's
   decision and is marked so. The UK file (`uk-ofcom-ofw611.json`) is checked the same way for
   any option that touches it.
4. **Everything else.** The weak-signal method's §4 bounds (strong, typical, short, survival; see
   `docs/research/weak-signal/00-method.md` on branch `claude/project-thread-96pnk7`).

Out of scope: the rate controller, replies during a transfer (the sibling study "Add a faster
weak-signal reply" owns them; its middle-robustness frame may be borrowed here for calls and
endings), and the busy detector.

## 3. What is measured

### 3.1 The baseline

`v0.3.0-beta.32`, the weak-signal studies' baseline, built from that tag here. The daemon's
SHA-256 is recorded with every run.

### 3.2 The metrics

For each session, from the channel server's account of every transmission
(`channel.json` `transmissions`: cause, role, state, frames, start and end) and the runner's
`transfers`:

* **T_release (decides).** From the caller's call request to the end of the last transmission of
  either station for that session, closing identifiers included: when the channel is free.
* **T_deliver.** From the call request to the delivery of the session's last message.
* **The account.** T_release split into: *call* (request to both stations in the session, the
  details exchange included), *data*, *control* (headers and answers carrying no new data),
  *gaps* (no one keyed), *ending* (the DISC, the DISC_ACK, the waits and the identifiers). Each in
  seconds and as a share.
* **Calls answered.** Calls that connect, of calls made, per scenario.
* **Radiated overlaps** from the channel server (`rf_overlaps`), and the identifier invariants
  (`identifier_faults`) on every run.

A model, where the harness cannot be used (reach at the edge of the floor), is
`tools/bench_calls.py`, ADR-0126's bench: calls connected of 30 per cell, AWGN, Good, Moderate
and Poor, both airs, −20 to +8 dB.

### 3.3 Checking the 12-16 shares on newer sessions

Before designing anything, the same account on the newest field sessions with both sides
uploaded (0.3.0-beta.19 and later). If calling plus ending is under 30 % of their air time, the
study says so and asks the author whether to go on. The uploads are archived on AriFacuPC, which
is paused; this step waits for the author's word on where to read them (§7).

### 3.4 The sessions judged

Short sessions on the harness, 10 paired draws each (seeds s, s+1000, …, s+9000), both arms on
the same seeds:

| scenario | why |
|---|---|
| `40m-winlink-exchange-2300` | mail both ways through a gateway, 2300 Hz |
| `80m-winlink-exchange-500` | the same at 500 Hz |
| `40m-wle-p2p-500` | Winlink Express P2P, the field session of 2026-11-24 |
| `80m-varac-chat-and-ping-500` | chat lines and a ping |
| `40m-gateway-three-clients-2300` | three clients calling one gateway in turn |
| `40m-trimode-gateway-2300` | a scanning gateway's program |
| `30m-weak-qsb-reply-2300` | a weak short reply (rate review 5's field-matched path) |
| `40m-closing-identifiers-2300` | two US callsigns, five endings |
| `40m-closing-identifiers-ve3-2300` | one non-US callsign, identifier off |

Reach and contention, 10 paired draws each: `docs/research/calling/40m-gateway-hidden-callers-2300`
(and its four `after-N` variants), `40m-nobody-answers-2300`, `80m-nobody-answers-500`,
`80m-vox-caller-learned-gap-500`, `80m-caller-stops-during-acceptance-2300`, the ten
`bench/scenarios/start/weak-*` paths, and `80m-band-closes-2300`.

The harness has no RadioPost. RadioPost's own turns (HELLO, WELCOME, DONE) are judged from the
field account (§3.3) and from RadioPost's session engines, not on the harness.

## 4. Pass lines (fixed before any run)

For each option, on its own, against beta.32 on the same draws:

* **Saving (S1).** The pooled median T_release over the §3.4 short sessions at most **0.95** of
  the baseline's (5 % shorter), or a saving of at least **3 s** a session at the median. An option
  that meets one of the two is reported as a gain. Under both, it is reported as "no gain".
* **Reach (R1).** On the harness: in every reach scenario, calls answered at least the baseline's
  less one of ten. On the model bench, in every cell from −14 dB up, connected at least the
  baseline's less two of 30 (ADR-0126's R2 line).
* **Channel (C1).** No radiated overlap in any run where the baseline had none; in the hidden-callers
  scenarios, overlaps no more than the baseline's; a call nobody answers holds the channel no
  longer than the baseline's (ADR-0126's span, 39.5 s with two tries).
* **Identification (I1).** No identifier fault on any run; every session that ended with an
  identifier on the baseline ends with one; no identifier faster than 20 wpm in Morse.
* **No loss (L1).** The weak-signal method's §4 bounds, run once for the options the author picks
  to build, not for every option.

**Amendment 1 (2026-12-28, before any run; the coordinator's changes, so that the lines see
savings that touch only some sessions).**

* **S1, paired mean as well.** For each option, per draw d and scenario k, the difference
  D = T_release(option) − T_release(baseline) on the same seed. S1 is also met when the mean of D
  over all short-session pairs (9 × 10 = 90) is at most −5 % of the baseline's mean T_release or
  −3 s. Its uncertainty is a 95 % interval from a paired bootstrap over the 90 pairs (10 000
  resamples, seed 1, percentile interval), stated beside the mean. An option passes S1 on the mean
  only when the whole interval lies below zero.
* **Retries apart.** Sessions whose call needed more than one try on the baseline or the option
  are reported as their own group (count, mean D, interval), as are the rest.
* **The bundle.** An option that saves at least 1 s on the paired mean (interval below zero), costs
  nothing on R1, C1 and I1, and needs no change on the air is kept even under S1. All such options
  are then run together as one bundle and judged by the same S1, R1, C1 and I1 lines.
* **Option 6** (one identifier for back-to-back sessions) rests on a reading of §97.119(a). It is
  measured and brought to the author as a question, and counted in no total and in no bundle.

A narrow miss (S1 within 1 point of its line, or one scenario of R1 or C1 short by one draw after
a rerun on 10 fresh draws, seeds s+20000 on) goes to the author with its traces. It does not pass
by rule.

## 5. Options to measure

Gathered from the 12-16 account and the code; each is measured, ranked and marked "local" (no
change on the air: one station's own timing or setting, which an older station hears as before)
or "air" (needs the other station to understand it, so a protocol change).

1. **The call's pause** (local). With two tries the second starts about 32 s after the first: a
   15 s silent pause plus up to 6.4 s at random (ADR-0126 §7, §9). A shorter pause, or three
   tries with a shorter pause. Risk: two tries in one slow fade (what the pause is for).
2. **The first try's kind** (local). Who is heard strong gets quick OFDM tries; who is not heard
   gets both-ways tries. Using the heard list more (a station heard within an hour, a gateway's
   published listing) moves more calls to quick tries. Risk: a stale reading.
3. **The identifier in the data signal** (local setting; licensee's reading already made in
   ADR-0127). Morse takes 3.3 to 4.7 s at 20 wpm; a data identifier takes 0.43 s in OFDM or
   3.2 s on the floor. Today the default is Morse. Risk: listeners without Aether cannot read
   it by ear; the reading of §97.119(b)(3) stands as ADR-0127 records it.
4. **The declared identifier length** (local). A data identifier declares the floor's 3.5 s even
   when it will go in OFDM; the master then waits that long after the slave's DISC_ACK. A master
   that decoded the DISC_ACK in OFDM could wait the OFDM length. Risk: overlap if the slave's
   identifier goes on the floor after an OFDM DISC_ACK.
5. **The ending's family** (local or air). The DISC and DISC_ACK follow the control family rule;
   the 12-16 account saw endings on the floor on strong paths. Find why first.
6. **One identifier for a chain of sessions** (local; a reading of "end of each communication",
   so the licensee's). A program that opens a second session to the same station within a minute
   (K2MO's pairs 30 s apart) could identify once. Risk: the rule's reading; the channel held
   unidentified between the two.
7. **The details exchange** (air). The caller's callsigns cross as the first 19 bytes of its
   stream (ADR-0126 §2.4), costing the first exchange before anything else moves.
8. **The learned answer gap** (local). KK4ODA-1 used 1.975 s for KG9NI; the gap rises 250 ms a
   step and eases 25 ms a clean session (ADR-0054). Every exchange pays it.
9. **RadioPost's turns** (RadioPost, not the modem). Each application turn costs an exchange
   (10 to 13 s weak, 3 to 4 s strong).

The list may grow from the measurements; a new option is added here, dated, before it is run.

## 6. Order of work

1. Build beta.32. Run the account on the §3.4 short sessions (descriptive: no option is judged).
2. The field check (§3.3), when the uploads can be read (the Dropbox archive, once Facundo
   connects Dropbox; AriFacuPC and HAM-MiniPC are not used). No candidate is designed or built
   before it.
3. Arithmetic from the engine's timing for each option's ceiling. Options whose ceiling is under
   S1 stop there and are reported.
4. The remaining options on the harness behind bench-only switches whose default leaves the
   daemon as it is, one at a time, judged by §4. Harness runs of a candidate start only with the
   author's OK on this plan.
5. The ranked list, with savings, risks and the local/air mark.

## 7. Open for the author

* Agreement with §2 to §4 as written.
* Where to read the newer field sessions: the Dropbox archive on AriFacuPC (paused), or KK4ODA-1's
  own recordings on HAM-MiniPC (read only, the gateway side of every session).

## Amendment 2 (2026-12-28, before the build's checks)

Facundo chose to build option 3 with the two hold fixes (02-data-identifier.md). The coordinator
asked for two checks before a beta, written here before either runs. Both run on the build itself
(no switches), with `--identify-by data` for its stations, against v0.3.0-beta.33.

* **M1, an older peer.** The nine scenarios of §3.4, three draws each (seeds s, s+1000, s+2000),
  in both directions: the new build as caller with beta.33 called, and beta.33 as caller with the
  new build called. The beta.33 station identifies in Morse, its default. Pass: every run passes;
  0 radiated overlaps; 0 collisions; no invariant broken; and per direction, the paired mean of D
  per run against the baseline's same draws is no more than +5 %.
* **T1, a third station.** `40m-gateway-three-clients-2300` and
  `40m-gateway-busy-when-called-2300`, ten draws each, the new build on every station, against
  beta.32 on the same draws. Pass: every run passes; 0 radiated overlaps; collisions no more than
  the baseline's in total; no invariant broken.

If either fails, the beta is held and the result goes to Facundo with its trace.
