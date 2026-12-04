# The rate controller's fourth review: the start of a weak 2300 Hz session

*Started 2026-12-04 at the author's decision, after KG9NI's two sessions with KK4ODA-1 that
morning. The earlier reviews are `docs/research/rate-control/`, `rate-control-2/` and
`rate-control-3/` (ADR-0094, ADR-0099, ADR-0111), and the first-burst study of 2026-11-16
(`docs/research/first-burst/`, ADR-0128). Their method stands: evidence first, criteria fixed
before any run, prototypes beside the shipping code, and what a change removes said with what it
adds. On 2026-11-17 the author ruled that the controller waits for the air: no review until the
same common-case loss shows in several on-air sessions. Four sessions now show one.*

**Closed the same day, with no change (ADR-0145).** Gate 0's echo verdict fell to KK4ODA-1's
audio of KG9NI's frames (`01-evidence.md` §7), no harness path reproduces his, and no candidate was
registered. The review reopens on two-sided recordings with audio of a weak 2300 Hz path.

## 1. The loss, four times on the air

Each session is a RadioPost caller at 2300 Hz on a weak path. Its opening message is cut into
150-byte blocks at rung 5 (tone100-153, 228 bit/s, 5.36 s a frame), and the blocks fail for
minutes.

| session | path | reading the start used | what happened |
|---|---|---|---|
| 2026-11-12 00:51Z, KK4ODA to KK4ODA-1 | 40 m | frames at about −9 dB | rung 5 failed four rounds, then rung-2 pieces; the 338-byte opening crossed in 300 s (ADR-0107) |
| 2026-11-18, WD5EMA to KK4ODA (report 19 §4) | 40 m, partial-band QRM | −2 dB (the acceptance) | 12 copies of rung 5: 3 never detected, 8 failed, 1 decoded alone; the 336-byte opening crossed in 110 s, by combining |
| 2026-12-04 05:12Z, KG9NI to KK4ODA-1 | 80 m, night | −9.6 dB | block 0 decoded; blocks 1 and 2 failed three copies each at −7 to −11.5 dB; KG9NI's end closed the session at 96 s |
| 2026-12-04 05:15Z, KG9NI to KK4ODA-1 | 80 m, night | −8.8 dB | no block decoded in five copies over 196 s; then pieces at rungs 1 and 0, 7 of 16 decoded, no block whole; KG9NI's end closed it at 373 s |

KK4ODA-1's side of the KG9NI sessions is in the debug uploads of 2026-12-04 05:15Z and 05:22Z.
KG9NI's own side was not uploaded. His headers reported hearing KK4ODA-1 at −10 to −19 dB, so
the reverse path was weaker still. In the second session KK4ODA-1 answered only 6 times in 6
minutes: a slave keys only in a slot granted by a frame it decoded.

Rung 5 at 2300 Hz needs −11.2 dB on AWGN, but −3.2, −4.3 and −4.1 dB on ITU Good, Moderate and
Poor (`tools/ladder_table.py --bandwidth 2300`). At −9 dB on a fading path the rungs that carry
are 0 to 2 (tone-24, tone-36, tone50-51: Moderate −13.2, −10.3, −11.2 dB).

## 2. What decides the start today

* **The first rung** is `RateController.first_mode` on the acceptance's reading: the best rung by
  the optimistic prior, the AWGN curve `WIDE_PRIOR_MARGIN_DB` (1 dB) under the reading on the 2300 Hz
  air (ADR-0111). At −9.6 dB that is rung 5.
* **A block keeps the rung it was cut at.** The opening is queued at once, so all its blocks are cut
  at the first rung. C1 can choose a lower rung for new data after a silent slot, but a stuck block
  moves only by `_reencode_target` (whole, at a lower rung of the choice's family that it fits) or
  by `_split_rung` (in pieces). A 150-byte rung-5 block fits no slower tone rung whole (rung 4 holds
  102 bytes), so it moves only in pieces.
* **A split comes after `max_combines` (4) copies,** or after `reencode_early_after` (2) when the
  frame is judged hopeless. `_hopeless` compares the other station's report with the rung's AWGN
  threshold less 6 dB (four copies) and `reencode_hopeless_db` (1 dB): −18.2 dB for rung 5. On AWGN thresholds a fading path at −9 dB is never
  hopeless for rung 5, so the split waits the full four copies. Each copy is an exchange of 20–40 s
  at these levels.

## 3. What was tried before

* **October's cautious start** (`rate-control/04-results.md` §3.6): rejected; it cost the paths where
  the climb is the job.
* **ADR-0128, the first burst starts safe and tries the bold rung with one frame** (2026-11-16): it
  halved the first burst's resends (486 s to 219 s of air over all runs) and made whole sessions 8 %
  longer, six scenarios 19–40 %, failing F2–F4. Its variant J failed them by less. Both sit behind
  `GrantConfig.first_burst_try`, off, awaiting the author. The lesson: starting low is cheap, and
  climbing back is not.

That study judged every harness scenario alike, hostile ones included. This review has two tiers
(§5), as the author's rule of 2026-11-17 asks.

## 4. Scope and the author's decisions (2026-12-04)

* **In scope:** the first rung of a session on the 2300 Hz air, and how soon a block stuck on a rung
  is moved or split. Everything else in the controller stays as it is.
* **2300 Hz only.** The 500 Hz air guesses 3 dB under the reading and has shown no such loss. It is
  checked only to see that nothing gets worse there.
* **A link protocol bump is acceptable** if it gives the better design. Candidates that need one
  (the acceptance carrying a measure of how the call faded, for example) are in.
* **Field builds hold still** for rate changes until the decision ADR. Fixes outside the controller
  still ship.
* **The pass bar:** weak fading 2300 Hz paths, the opening crosses at least 25 % sooner; strong
  2300 Hz paths, whole sessions at most 5 % longer; any hostile scenario, at most 25 % longer.

## 5. Criteria (fixed before any run)

All are paired by draw against the build this review starts from, ten draws a scenario unless a
rerun says the statistic moves more than the bar.

* **K1, the weak tier.** Scenarios at 2300 Hz, −12 to −6 dB, on ITU Moderate, Poor and the 80 m NVIS
  profile, each a RadioPost-shaped exchange (an opening of about 450 bytes, a reply of about 2 kB).
  The median paired ratio of the time until the opening has crossed is 0.75 or less.
* **K2, the strong tier.** The 2300 Hz scenarios from 0 dB up, steady and fading. The median paired
  ratio of whole-session air is 1.05 or less, pooled, and no scenario's over 1.10 on a rerun.
* **K3, survival.** Every other scenario of the nightly set: completes as often, no radiated overlap,
  and no scenario's median paired ratio of air over 1.25 on a rerun (the author's bound, 2026-12-04).
* **K4, 500 Hz.** No change in what a 500 Hz station sends, unless one rule applies to both airs; then
  K2's bound holds there too.
* **K5, the field.** On each of the four sessions of §1, the candidate's first rung at the reading the
  session's start used is one the session's frames show decoding.

A narrow miss goes to the author with its trace, case by case. It does not pass by rule.

## 6. Gates

0. **Instruments and scenarios.** The K1 scenarios, one of them KG9NI's path (80 m at night,
   −9 dB one way and −15 the other); a measure of when the opening has crossed in
   `session_matrix.py`; the start of each field session read with `c1_replay.py`.
1. **Candidates**, registered in `01-candidates.md` before any run. Among those to weigh: a fading
   prior for the first rung below the OFDM edge only, where the climb costs least; the opening cut
   to fit a slower rung, so a step down needs no split; a split or move after fewer copies when a
   block's frames are detected and fail; and, with a protocol bump, the acceptance stating how the
   call faded.
2. **Runs**, results in `02-results.md`.
3. **The decision ADR.** It closes ADR-0128 either way and deletes what loses, switches included.
