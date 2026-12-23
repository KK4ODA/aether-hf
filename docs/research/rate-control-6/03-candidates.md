# Rate review 6: the candidates, fixed before their screen

Written 2026-12-23, before any candidate ran. The method is `00-method.md` (approved 15:34Z); the
diagnosis is `01-diagnosis.md`; the split of the runs is `02-run-plan.md`. This file names each
candidate exactly, says what it changes in C1 and what it leaves alone, and fixes the screen's
pass line and stop rule. Nothing here is shipped: each candidate is a bench-only switch, off by
default, and the default controller stays byte for byte (the granted and link vectors say so).

## 1. The rule the diagnosis found

C1 at the sender (ADR-0099) tries the rung above by putting one new block of a transmission at
it. The try is decided (`_try_over`, `try_over`) once three frames have gone at the tried rung
(`prior_frames` + 1), or after six transmissions. Those frames are first copies. On MPP at A2's
0 dB the best rungs deliver by combining: held at rung 10, 9 % of first copies decode and a block
takes 2.57 sends; held at rung 11, 1 % and 3.36. So the try's account holds three failed first
copies when it is judged, its estimate sits under the current rung's, the try is lost, and the
wait for the next one doubles (`_judge_try`). In the six free MPP sessions 61 of 80 tries were
lost. The copies of the try's blocks then deliver at the tried rung, but the verdict is in.

The accounting itself is right: a rung's account credits a block's bytes once, when an
acknowledgement says the latest copy delivered it, and charges every copy's air. What is wrong is
when the try is read (candidate A) and what the guess for a rung not yet measured assumes, one
copy per block (candidate B).

Both candidates are general. Neither names a rung, an air or a channel.

## 2. Candidate A: a try is read after its blocks have combined

C1 changes in three places; everything else stays.

1. **The try sends as today.** While trying, one new block of each transmission goes at the tried
   rung, until three have gone (`prior_frames` + 1), or six transmissions have passed.
2. **Then it waits for those blocks.** No new block goes at the tried rung (`probing()` is
   `None`), and the try is not judged yet. It counts the try's blocks still open: the frames sent
   at the tried rung during the try, less the frames there an acknowledgement credited. The
   copies of those blocks go at the tried rung, as they do today, and every acknowledgement adds
   their air and any delivered bytes to the tried rung's account, as today.
3. **The try is judged when its blocks are done**: none open, or four sends a block have gone at
   the tried rung (`harq_copies` × blocks), or eight transmissions have passed since the waiting
   began (a block re-encoded at another rung never closes at this one). The verdict is today's
   `_judge_try` on the account then: the tried rung's estimate against the current rung's, per
   second of a whole exchange, the loss doubling the wait as today.

While a try waits, frames at its rung do not trigger today's immediate judgement of a rung above
("sent for another reason"); that rule is unchanged for every other rung. If the choice moves so
that the tried rung is no longer the one above it, the try ends unjudged, as today.

What A leaves alone: the prior, the per-rung and family offsets, the accounts and their ageing,
the wait and its doubling, the clean climb, `decide`, the start (`first_mode`), the stuck-frame
targets, the splits.

Cost: a try's verdict comes two or three transmissions later than today. Where first copies
decode (strong paths), the blocks close at their first ack and the verdict comes at the same
transmission as today.

## 3. Candidate B: the guess for an unmeasured rung counts copies

C1's prior is the chance one copy decodes at the reading, `p(s)` (`_prior_p`, the AWGN curve
`prior_margin_db` under the reading, less the rung's offset), and a rung's prior delivery per
second of frame air is `capacity × p(s) / frame_s`. Under B it is what a block delivers with up
to `harq_copies` copies combining, each copy adding its energy (3 dB a doubling, the rule the
engine's `_hopeless` test already uses):

    q_k = p(s + 10·log10 k)            chance the block is through by copy k
    sends = Σ_{k=1..K} (1 − q_{k−1})   expected copies, q_0 = 0
    prior per second = capacity × q_K / (frame_s × sends)

with K = `harq_copies` = `max_combines` = 4. At K = 1 this is today's prior exactly. Where one
copy decodes (`q_1` near 1) it is today's prior to within the rounding of `q_1`. The prior keeps
its weight (`prior_frames`, two frames) everywhere it is used: the estimate, `decide`, a try's
verdict, and the start (`first_mode`, `safe_first_mode`).

What B leaves alone: the offsets keep moving by the single-copy `p(s)` against each copy's
outcome, as today; the accounts, the try's timing, the wait, `decide`'s rule that a rung above
needs its own frames, the stuck-frame targets.

Cost: B rates rungs above the single-copy edge higher everywhere, the start included, so it can
send a strong path's first blocks one or two rungs higher. That is what R2 and R3 are for.

## 4. Candidate C: A and B together

Both switches on. A changes when a try is read, B what the guess assumes; neither changes the
other's code path.

## 5. The switch

Bench only, never a setting: `GrantConfig.rate_review` in the port (0 = today; bit 0 = A, bit 1 =
B; so 1, 2, 3 are A, B, C), set by the daemon from the environment variable `AETHER_RR6`
(`a`, `b`, `ab`) and by nothing else. The harness runs a candidate through a two-line wrapper
script as its `--daemon`. In the model the same fields go through `GrantConfig.rate`
(`try_resolve`, `harq_copies`). The candidates' code and the switch are deleted at the review's
end, whatever the verdict; a candidate that is adopted is rewritten as the controller's own rule
under an ADR.

## 6. The screen: R1 only, and its stop rule

Each candidate on ARSFI's weak point as `00-method.md` §2 defines it (link_weak, `--reference ofdm
--back ofdm`, A2's calibration, aggregate goodput from the call), 10 paired draws a channel, seeds
s + 1000k for k = 0..9, beta.25 on the same seeds (its six step-2 draws a channel and four more).

* **Pass (R1, as written in `00-method.md` §4):** MPP aggregate goodput at least 10 % above
  beta.25's on the same ten seeds; MPG aggregate not lower than beta.25's on its ten (ratio at
  least 1.00); every one of the 20 trials delivered; no invariant broken and no radiated overlap.
* **A narrow miss** (MPP between +7 % and +10 %, or MPG between 0.97 and 1.00, everything else
  passing) goes to the author with its per-draw trace. It does not pass by rule.
* **Stop:** a candidate that misses otherwise is dropped and not run further. If no candidate
  passes or misses narrowly, the review reports that and stops before R2–R4.
* **Valid trials:** as `00-method.md` §2. A draw ended by a bench fault (a daemon that did not
  start, a port collision) is rerun on its seed; it is never counted as zero.

The survivors go on to R2–R4 only after the author's OK.
