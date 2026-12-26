# ADR-0168: Is someone else on the channel: one activity reading in place of the busy floor

**Status:** proposed 2026-12-26. The gate in `docs/research/channel-access/00-brief.md` is
being counted; this ADR is accepted only when every line passes, and the real build replaces
the old detector only then.

## 1. Context

On the harness 0.3.0-beta.26 called over another station's exchange in 9 of 9 draws
(`bench/arsfi/gateway/`, g1, g1b, g1s). beta.26 is the build in the ARSFI package, which lists
this as a known limitation; it stays as tested.

The busy detector (`core/aetherd/src/busy.rs`, 3 578 lines with its tests, 27 constants) had
been patched about nine times. By the author's rule of 2026-10-22 the next fault meant a full
review, not a patch. The brief states the job, the pass lines (agreed by the author on
2026-12-25 before any candidate ran) and the gates; `01-trace.md` is Gate 0.

## 2. The job

Before the station starts something of its own on the air (a call try, a probe, a beacon, a
tuner tone, a drive check), it decides whether someone else is using the frequency, including
the quiet moments inside that someone's exchange, and waits until they have finished. Nothing
inside the station's own session is gated by it: granted slots decide that (ADR-0069).

## 3. What was wrong

Gate 0 traced both of the brief's faults to one cause. The floor learned from any block that was
quiet for a moment and within 6 dB of it. A station whose level dips gave such blocks, so ten
seconds of a long or fading signal became the noise, and the channel read clear under it
(g1b's floor rose 4.9 dB; g1s read clear after about 5 s). And the hold after a signal, 0.75 s,
was shorter than another mode's turnaround, whose far end is often heard weakly or not at all.

## 4. Decision

`activity.rs` answers the question with one reading, one floor and one memory.

* **The reading** is the median power of the last half second of 25 ms blocks, and a second
  median over two seconds for a signal too weak for the first. A static crash is a block or two
  and does not move a median.
* **The floor** aims at the median of the long reading over the last quiet stretch (up to
  20 s of readings, taken while nothing is on). It falls toward that aim at 0.3 dB/s and
  rises at 0.05 dB/s, and never rises while an activity is on. A station whose level dips
  cannot become the noise.
* **An activity** starts when the short reading clears the floor by 2 dB, or the long one by a
  margin a little over its keep-on margin. It lasts while either reading clears its keep-on
  margin, and for 8 s after. The keep-on margins come from the noise itself: four spreads of
  the short reading on quiet (0.5 dB at least, plus the amount by which the short median
  sits over the long one on noise) and half that for the long reading (0.25 dB at least).
  Once both readings have sat under their margins for 3 s, only a clear return (the start
  rule again) keeps the activity on: the noise's brief crossings after a signal has gone do
  not. The time a reading cleared its margin is dated to the middle of its window, where the
  signal was. An activity over six minutes is taken for the new noise.
* **An onset** (the median of the last six blocks over the floor by 2.3 noise spreads, 1.5 dB
  at least) holds the channel 0.6 s, so a burst that has just begun stops a call within
  0.15 s, before the half-second reading confirms it. It starts no activity: a crash costs a
  call 0.6 s.
* **The radio's gain** is read from the noise outside the channel (`OutsideGain`): the lower
  quartile of the outside bins' change against their level on quiet. An AGC that turns the
  receiver down for a strong signal moves the floor with it. Blocks are left out while the
  gain moves or ramps (2 dB or more in 0.3 s), and the readings start over after them: what
  they held from before is another moment. When the gain is back 2.1 s, an activity that
  began with the cut (the noise coming back) ends and the floor is taken again from the long
  reading; one on from before is a signal still there, and its floor stands.

The 8 s hold is the brief's length of a pause no listener can tell from an exchange that has
ended, and the same 8 s the author chose as the line between a pause and a free channel. The
first candidate grew the hold to 1.5 times the longest gap an activity had shown, up to 12 s;
on the seen draws that never changed a result, and it is gone. The author decided on 2026-12-26 that a channel quiet 8 s is free: a call into a
longer pause of the other exchange is listed apart in the results and not counted as an
intrusion (brief, §3).

## 5. What it removes

To be filled in by the real build: the old floor's paths in `busy.rs` (evidence blocks, the
gain reference of ADR-0078, the confirmation rule of ADR-0088, the shape path, the spur gate)
and the constants that go with them, with the line counts before and after.

## 6. Results

The verdict count runs on draws not seen while tuning (seeds +50 500), on the candidate at
commit `4992e913`, every draw counted. A try that began after the other signal had been off
8 s or more is shown apart.

| Line | Draws | Counted intrusions | Into a channel quiet 8 s+ | Pass line | Verdict |
|------|------:|------:|------:|------|------|
| I1 VARA-class 2300 Hz | 20 | 0 | 2 | 0 | passes |
| I1 VARA-class 500 Hz | 20 | 0 | 1 | 0 | passes |
| I1 PACTOR | 20 | 0 | 3 | 0 | passes |
| I2 far end unheard | 30 | 0 | 5 | 0 | passes |
| I3 weak exchange, −3 dB | 30 | 0 (28 clean) | 2 | ≥ 27 clean | passes |

The other lines (I4, I5, I6, F1 to F4, N1 to N3) are being counted.

## 7. Consequences

To be completed with the results.

## 8. FM: an exchange of one's own waits for 8 s of quiet

FM keeps its squelch, not the HF detector. After a decoded packet frame the squelch releases
0.1 s after the signal ends, so that an answer goes in an AX.25 station's turnaround (Aether FM
packet ports, P2). A call, probe or beacon used the same release. On the fresh I6 draws the call
was keyed into the packet exchange in 18 of 19: the caller's try started 0.5 to 0.6 s after a
packet frame ended, as the next frame started. An AX.25 station answers 0.2 to 2 s after a frame
and repeats an unanswered one after its FRACK, 4 to 6 s; in that run the gaps between keyings had
a median of 0.66 s and a largest of 8.58 s.

So the squelch keeps when it last heard a signal (`FmSquelch::heard_until`), and a station's own
start (`own_start`: a call, a probe, a beacon) waits until that is 8 s past
(`ChannelSense::quiet_for_start`, `START_QUIET_S`). 8 s is the author's line for a free channel
(F1). Answers, datagrams and packet frames keep the 0.1 s release. HF's detector answers `true`:
its hold already covers the case.
