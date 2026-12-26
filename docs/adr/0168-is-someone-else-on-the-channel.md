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
* **The floor** follows the long reading down slowly (0.3 dB/s) and up more slowly
  (0.05 dB/s), and never up while an activity is on. A station whose level dips cannot become
  the noise.
* **An activity** starts when the short reading clears the floor by 2 dB, or the long one by a
  margin set by the noise's own spread. It lasts while either reading clears the floor, and
  for a hold after: 1.5 times the longest gap the activity itself has shown, between 8 and
  12 s. An activity over six minutes is taken for the new noise.
* **An onset** (the median of the last six blocks over the floor by 2.3 noise spreads, 1.5 dB
  at least) holds the channel 0.6 s, so a burst that has just begun stops a call within
  0.15 s, before the half-second reading confirms it. It starts no activity: a crash costs a
  call 0.6 s.
* **The radio's gain** is read from the noise outside the channel (`OutsideGain`): the lower
  quartile of the outside bins' change against their level on quiet. An AGC that turns the
  receiver down for a strong signal moves the floor with it.

The 8 s least hold is the brief's length of a pause no listener can tell from an exchange that
has ended. The author decided on 2026-12-26 that a channel quiet 8 s is free: a call into a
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
