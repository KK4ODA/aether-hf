# Rate review 6: candidate round run plan

Nothing here changes 00-method.md: same point (A2, link_weak --reference ofdm --back ofdm),
same metric (aggregate goodput timed from the call, failure = 0 bytes and 40 min), same pass
lines R1-R4 and same stop rule. The split only decides which machine runs which draw.

## Measured cost
Step 2 ran 36 MPP draws (6 cells x 6) in 2 h 24 min, and all 60 draws in about 4 h 15 min, on one 4-core cloud container at
--jobs 2: about 4 min of wall time a draw. A draw keeps ~15-20 MB of recordings.

## Order and stop rule (fixed before any run)
1. Screen: each candidate on R1 only (MPP and MPG at 0 dB, 10 paired draws, seeds s+1000k,
   k = 0..9), with beta.25 on the same 10 seeds (6 exist; 4 more a channel).
   A candidate that misses R1 is dropped here and gets no R2/R3 runs.
2. Full: each candidate that passes R1 runs R2 (9 typical scenarios x 10 draws) and R3
   (7 survival scenarios x 3 draws), beta.25 on the same draws. Then R4 (c1_replay on the
   recorded on-air sessions; minutes, one machine).

Counts, for up to 3 candidates:
- Screen: 3 x 20 + 8 baseline = 68 draws, about 4.5 h on one container.
- Full, per surviving candidate: 90 + 21 = 111 draws, plus the same 111 for beta.25 once.

## Shards
A shard is a list of (build, scenario, seed) triples, about equal in summed expected air time,
interleaving builds so a slow container slows every arm alike. Each shard writes its draw
folders (result.json, sidecars, channel.json) and one results.csv; the merge is a concatenation
keyed by (build, scenario, seed). A draw is never split; a draw that a bench fault ended is
rerun on the same shard, never counted as zero.

Screen in 4 shards (~17 draws, ~1 h 10 min each). Full round for one candidate in 6 shards
(~37 draws, ~2.5 h each).

## What makes shards give the same answer
- One commit for all shards (tree SHA named in the shard file).
- One daemon binary per build, built once and copied to every shard through project files;
  each shard checks its SHA-256 before the first draw (beta.25: 12a13d60b358efbf...).
- The seeds named in the shard file; --jobs 2 on every machine (the harness takes steps on the
  wall clock, so load matters; same jobs keeps it alike).
- Calibration: A2 is per scenario (--reference ofdm --back ofdm), computed by the harness from
  the scenario file, not per machine.
- Equivalence check, run before trusting a machine: MPP free, the 6 step-2 seeds, on that
  machine; pass if every draw delivers and the aggregate is within the step-2 spread
  (1,590-1,947 per draw; aggregate within 5 % of 1,706; the paired s.e. of step 2 was 2-6 %). The harness is not bit-repeatable
  between runs (wall-clock steps), so the check compares distributions, not bytes.

## AriFacuPC
Runs Linux under WSL2 (Ubuntu 24.04): the harness, channel server and daemon are Linux builds.
Needs: git checkout of the commit, uv (it installs Python 3.12 and the locked packages, scipy
included), the Linux daemon binary copied in (no Rust toolchain needed), ~10 GB free disk,
the PC awake and the Claude app open for the session that drives it. With N cores it runs
--jobs N/2 only if the equivalence check passes at that --jobs; otherwise --jobs 2 per
instance, several instances on separate seed lists.
