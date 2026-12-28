# Option 3: the data identifier, and the holds it exposes

Status: study result, 2026-12-28. Nothing here is built into a release. Baseline v0.3.0-beta.32.

## Verdict

The data identifier alone misses S1 by the interval rule of amendment 1. With two holds after a
session's end shortened on a decoded identifier, it passes every line: per run, the mean saving is
15.7 s (9.2 % of release time), 95 % interval [-20.7, -11.6] s, the pooled median release time
falls from 43.6 s to 35.9 s (0.823 of the baseline), and 90 of 90 runs pass with no radiated
overlap, no collision and no invariant broken. None of the three changes alters the air protocol.

## Arms and draws

Every arm ran the plan's nine scenarios with ten draws each (90 runs, 200 sessions), paired by run
name with the baseline. Times are T_release, from the call request to the last release of the
session, summed over a run's sessions.

| Arm | What changes | Runs passed |
|---|---|---|
| base | beta.32 as released (Morse identifier) | 90/90 |
| o3 | `--identify-by data` | 90/90 |
| o3f | o3, and a decoded identification frame holds nothing in the station's reservation | 89/90 |
| o3h | o3f, and a slave's closing hold ends at its master's decoded identifier | 90/90 |

o3f and o3h use bench-only switches (`AETHER_SO_IDENT_FREE`, `AETHER_SO_HOLD_ENDS`) in a scratch
tree; the patch is `scratch/bench-switches.patch`. The engine change was made in the port only, not
the model, and is not fit to ship as written.

## Results against S1

| Arm | Median T_release (s) | Mean D per run (s) | 95 % interval | Share |
|---|---|---|---|---|
| o3 | 38.0 | -5.5 | [-12.5, +2.1] | -3.2 % |
| o3f | 48.9 | +7.9 | [-4.1, +22.8] | +4.6 % |
| o3h | 35.9 | -15.7 | [-20.7, -11.6] | -9.2 % |

Baseline median: 43.6 s. The interval is a paired percentile bootstrap, 10,000 resamples, seed 1.

o3h split as amendment 1 asks: the 69 runs with no retry session save 10.75 s [-14.05, -7.66];
the 21 runs with one save 32.0 s [-49.1, -18.9]. One-try sessions save 6.17 s each
[-7.85, -4.53]. Every scenario's mean is a saving, from 3.9 s (`40m-closing-identifiers-ve3-2300`)
to 9.6 s (`40m-closing-identifiers-2300`). The ending's median falls from 10.56 s to 3.66 s; the
call's median is unchanged at 8.0 s.

## Why the data identifier alone fell short

Two holds after a session's end were sized for the Morse ending, and the data ending exposed them.

1. **The caller's own reservation.** `Station::other_session` reads an identification frame (a DISC
   with session field 0, ADR-0127) as a DISC of another session, so a station that decodes its own
   peer's identifier holds its own calls 7.5 s (`RESERVE_DISC_S`). In o3 the next call of a chained
   session waited 6.3 s for it. Under Morse the ending was longer than the hold and hid it.
2. **The called station's closing hold.** A slave that sent its DISC_ACK and identifier refuses calls
   until `closing_hold` runs out: the worst case of the master's slot, the wait at the top gap level
   and the master's declared identifier, about 10 s after its DISC_ACK. It ignores the master's
   decoded identifier. The first try of every chained session fell inside it, in all three arms, so
   each such call took two tries.

Removing only the first hold (o3f) made the caller try sooner, into the second hold: chained calls
went from 2 tries and 5.95 s to 4 tries and 43 s. Ending both on a decoded identifier (o3h) makes
the first try connect: chained calls take 1 try and 2.7 to 3.5 s.

The dead-path session of `40m-closing-identifiers` (an outage of 240 s) ends in one of two ways in
every arm: the slave's link timeout fires about 178 s or about 322 s after its last answer. The long
way came 1 time in 10 in the baseline, 4 in o3 and 0 in o3h. It follows the data rung the master
used when the outage began (rung 16 gave the long timeout in each case seen), which the draw sets,
since a change that moves when sessions start puts them on another stretch of the channel's fading.
It is the slave's floor link timeout of ADR-0093 §3, owed to the rate controller's review, and no
part of this option. Left out of every arm (a post hoc cut, shown only to bound it), o3h saves
12.3 s [-15.1, -9.6] per run.

## Other lines

- **R1, reach.** No call try changes. On the harness every session connected; one-try calls are
  unchanged.
- **C1, overlaps.** 0 radiated overlaps and 0 collisions in all 90 runs of o3h. The harness has no
  third station in these scenarios, so a third station's hold after another session's data
  identifier was not tested. With the first switch it treats that frame as it treats Morse (it
  decodes neither) and keeps the DISC_ACK's hold until the channel is quiet 4 s.
- **I1, identification.** No identifier invariant broken. The data identifier is identification
  under §97.119(b)(3) (ADR-0123, confirmed by the author); each station still identifies once, at
  the end.
- **Air change.** None. Identification frames exist since ADR-0127; both holds are each station's
  own. A station on an older build, or one set to Morse, ends as before.

## What a build would take

1. The default of `[radio] identify_by` becomes `data`: a settings change, the manual and Setup step
   4's words, a schema step if existing stations are to move.
2. An identification frame holds nothing in `reserve.rs`.
3. In the engine, model first: a slave's closing hold ends at its master's decoded closing
   identifier. Vectors and a test for a lost identifier (the hold then runs its full length).

Not checked: real radios, a third station on the channel, an older peer, and the 500 Hz floor
family's ident frame (3.2 s) on weak paths, where the master may not decode the slave's frame.

## The build and amendment 2's checks (2026-12-28)

Facundo chose to build the bundle. The build has no switches: the three changes above, and a
fourth found by M1's first run. A new station that called back beta.33 right after a data ending
put its first try inside beta.33's whole closing hold (about 10 s, which beta.33 does not end on a
decoded identifier). The try was refused, the next came 30 s later, and in one draw of 27 its
acceptance was lost and a VarAC chat never connected. Under Morse the caller's own longer
identifier had covered that hold. Now a master that did not decode its slave's identifier in the
data signal calls it back only once the slave's hold can be over, reckoned as the slave reckons
it. A second run found VarAC pinging `<call>-T` and then calling `<call>`, so the wait matches by
base callsign.

On the final build (pass lines in 00-plan.md, amendment 2):

| Check | Runs passed | Radiated overlaps | Collisions | Paired mean D |
|---|---|---|---|---|
| M1, new caller, beta.33 called | 27/27 | 0 | 0 | +3.3 % (line: +5 %) |
| M1, beta.33 caller, new called | 27/27 | 0 | 0 | -1.3 % |
| T1, third station, new build | 20/20 | 0 | 0 (baseline 0) | |
| Nine scenarios × ten draws against beta.32 | 90/90 | 0 | 0 | -14.1 s a run [-19.6, -9.3], -8.3 % |

The median session falls from 43.6 s to 35.9 s. Against beta.33 the saving is near zero, as it
should be: the older station ends and holds as before. M1's +3.3 % comes from
`40m-closing-identifiers-2300`'s dead-path draw (the slave's long link-timeout mode, §"Why the data
identifier alone fell short") and two `40m-wle-p2p-500` draws on another course.
