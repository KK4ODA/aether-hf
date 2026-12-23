# Rate review 6, round 2: candidates and pass line

Written on 2026-12-23 after round 1 (`04-screen.md`) and before any round-2 run. The author chose a
second round (card, 22:29Z). Nothing here is shipped; each candidate runs behind the bench switch.

## 1. What the trace shows

A bench-only trace (`AETHER_RR6=t`, `at`) logged every move, try and verdict of today's controller
and of candidate A on MPP draws 2 and 6. With the trace on, the four sessions repeat their screen
times to within 1 B/min (1,802 and 1,899 against 1,803 and 1,898; A 1,565 and 1,431 against 1,565
and 1,432), so the log changes nothing measured.

* Today's controller moved rung 44 and 31 times in sessions of 17–19 minutes, 19 and 12 of them
  down. Candidate A moved 49 and 37 times, 23 and 17 down.
* A rung's measured value swings two to five times within minutes. On draw 2, rung 10 read 61, 23,
  77, 29 and 57 B/s at successive moves; rung 9 read 56 and then 13.
* Each rung's account forgets with a half-life of 12 of its frames, about three transmissions. On
  MPP a block at rungs 9–11 takes 3.4 copies on average to deliver (step 2). A copy is counted as
  failed when its transmission is answered, and its block's bytes are counted only when a later
  copy delivers. So at any moment the account holds air for blocks still on their way, and its
  value falls each time the delivering copies drop out of the short window first. The controller
  then moves down, though the rung it leaves is delivering.

Round 1's candidates changed how a try is judged or guessed. The swings are in the account of the
rung already in use, which neither touched. That is why A sat lower.

## 2. Candidates

All three are general: no rung is named, and each applies on every path and both airs.

* **D, a block counts when it resolves.** At the sender, a copy that has not delivered is held
  out of its rung's account until its block resolves: when a later copy delivers, every copy of
  the block enters the account together (their air, and the block's bytes once); when the block
  stops being sent at that rung (re-encoded, split, or the session ends), its copies enter as
  failures. A block's copies are counted at the rung each was sent at. The frames the account
  holds then always mean whole blocks, so a rung whose blocks deliver on the third copy reads
  what it delivers per second of air.
* **E, a longer memory.** The account's half-life goes from 12 frames to 48, so it holds about
  four blocks' worth of copies at MPP's 3.4 a block. One constant, nothing else.
* **F, both.**

The try rules, the prior and the wait are today's in all three.

## 3. The switch

`GrantConfig.rate_review` bits 3 (D) and 4 (E), from `AETHER_RR6` = `d`, `e` or `de`, model and
port. Off by default; the link and granted vectors must regenerate byte for byte. Deleted when the
review ends.

## 4. The screen: R1, with twenty draws

As round 1 (`03-candidates.md` §6), with one change set now, before any run: **20 paired draws a
channel**, k = 0..19, beta.25 on the same seeds (its ten from round 1 and ten more). Round 1's
per-draw ratios had a standard deviation of 0.17, so ten draws gave about ±11 % at 95 % on the
mean; twenty give about ±8 %.

* **Pass:** MPP aggregate at least 10 % above beta.25's on the same twenty seeds; MPG ratio at
  least 1.00; all 40 delivered; no invariant broken; no radiated overlap.
* **Narrow miss** (MPP +7 to +10 %, or MPG 0.97 to 1.00, all else passing): to the author with
  its trace, never a pass by rule.
* **Stop:** anything else is dropped. If none passes or misses narrowly, the review stops.
* **Valid trials, equivalence:** as round 1. Each machine first reruns beta.25 on MPP draws 0–5
  and must match step 2 seed by seed.

Cost: 3 candidates × 2 channels × 20 draws plus 20 more beta.25 draws, 140 runs, about two and a
half hours on four 4-core containers. Survivors go to R2–R4 only after the author's OK.
