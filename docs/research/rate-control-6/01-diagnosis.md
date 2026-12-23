# Rate review 6, step 2: diagnosis at ARSFI's weak point

The rate controller leaves 18-21 % of goodput unused on both of ARSFI's weak channels at 0 dB.
The cause is how the controller judges a faster rung. It decides a try of the rung above on
whether that rung's first copies decode alone. On these channels the best rung's first copies
almost never decode alone, but soft-combined copies deliver more data per second of air than a
slower rung does. This crosses 00-method.md's 10 % line, so step 3 (candidates) may start, with
Facundo's OK.

## Runs

Every run used beta.25's daemon (master `0906775`, SHA-256 `12a13d60b358efbf…`) on
`bench/arsfi/link_weak.py --reference ofdm --back ofdm`, ARSFI's A2 calibration, as 00-method.md
§2 sets out. Each cell had 6 draws (the scenario's seed plus 1000k, k = 0..5), with the harness's
`--pin N` holding a rung. Every one of the 60 draws delivered 32,000 bytes, with no broken
invariant and no radiated overlap. The driver is `runs/run.sh` and the per-draw results are in
`runs/*.csv`.

Aggregate goodput is ARSFI §3's: delivered bytes over elapsed minutes from the call. The paired
mean compares each draw with the free draw on the same seed. The standard error is that of the
six paired ratios.

| Channel | Rung | B/min | Paired vs. free | s.e. | Range of ratios |
|---|---|---|---|---|---|
| MPP | free | 1,706 | | | |
| MPP | 7 | 1,268 | −25.6 % | 2.2 % | 0.65-0.80 |
| MPP | 8 | 1,525 | −10.4 % | 3.4 % | 0.76-0.99 |
| MPP | 9 | 1,923 | +13.0 % | 4.4 % | 1.01-1.29 |
| MPP | 10 | 2,007 | +17.9 % | 4.0 % | 1.04-1.29 |
| MPP | 11 | 2,028 | +19.8 % | 6.3 % | 0.98-1.37 |
| MPG | free | 1,980 | | | |
| MPG | 8 | 1,692 | −13.7 % | 4.7 % | 0.74-1.03 |
| MPG | 9 | 2,055 | +4.5 % | 4.8 % | 0.90-1.19 |
| MPG | 10 | 2,372 | +20.6 % | 5.7 % | 1.01-1.36 |

The decision rule in 00-method.md §3 compares the best pinned rung with free on MPP, paired by
draw. Rung 11 is +19.8 % and rung 10 +17.9 %, both above the 10 % line, so the rule says go on.

## Where the free controller's air goes

Per-rung accounts come from `tools/rung_reading.py`, over the six free draws of each channel.
They count the station that sent the 32 kB.

| MPP free, rung | 7 | 8 | 9 | 10 | 11 | 12 |
|---|---|---|---|---|---|---|
| Share of exchange air | 5 % | 14 % | 16 % | 41 % | 14 % | 5 % |
| First copies decoded alone | 78 % | 48 % | 38 % | 9 % | 0 % | 0 % |

| MPG free, rung | 7 | 8 | 9 | 10 | 11 | 12 |
|---|---|---|---|---|---|---|
| Share of exchange air | 8 % | 12 % | 20 % | 33 % | 18 % | 3 % |
| First copies decoded alone | 81 % | 61 % | 49 % | 21 % | 8 % | 0 % |

Holding a rung shows what each rung does once its blocks have their copies:

| Held | First copies decoded alone | Sends per delivered block |
|---|---|---|
| MPP rung 9 | 38 % | 1.79 |
| MPP rung 10 | 9 % | 2.57 |
| MPP rung 11 | 1 % | 3.36 |
| MPG rung 10 | 22 % | 2.24 |

On MPP, rung 11 needs 3.36 transmissions per block and still carries the most. Each OFDM data
frame is 1.054 s at any rung, and rung 11's frames carry enough more than rung 10's to pay for
the extra copies. Rung 10 decodes its first copy 9 % of the time whether it is held or chosen
freely, so the rung itself behaves the same either way. The free controller loses goodput through
the share of air it spends elsewhere: 19 % at rungs 7 and 8 on MPP (20 % on MPG), where it carries
less than at 9-11.

## The rule that loses it

`tools/c1_replay.py` replays C1 (the sender's controller, `aether_model/link/rate.py`) on each
session's frames. In every one of the 12 free draws it reproduces the session's choice for 37-53
of 48-57 new-block transmissions.

- **Tries of the rung above are called lost on first copies.** A try ends once its frames
  outnumber the prior's weight (`_try_over`: `prior_frames` + 1 frames, or twice as many
  transmissions). Those frames are first copies. `_judge_try` then compares the rung's account
  with the current rung's. On MPP the replay counts 19 tries taken and 61 lost over six sessions
  (about 10 of 13 a session lost). On MPG it counts 20 taken and 66 lost. A typical line reads:
  *try of rung 11 at 122 s: 0 of 2 frames decoded, lost, −99.8 %.* Each lost try doubles the
  wait before the next (`_probe_wait`).
- **Combined decodes do not move the rung offsets.** `observe_frames` moves the family and rung
  offsets only from frames not combined (`if f.combined … continue`). The rung's own account does
  credit a combined decode, but only later, at the block's later copies, after the try's verdict
  and the doubled wait.
- **The replay's own summary agrees.** C1 rated the rung above better yet held off it for 7-23 %
  of the exchange air in each MPP session. The best measured neighbour was 13-47 % better,
  air-weighted, on the rungs used.

The method left three hypotheses from the Winlink Express screens (00-method.md §3, read at the
harsher calibration). At A2 they read as follows:

- **Rung 7 is the worst rung.** It holds on MPP. Held, rung 7 carries 1,268 B/min, the lowest of
  the five held rungs.
- **The controller parks at rung 5 after dips.** It does not hold at A2. Rungs 3-5 take 5 % of
  MPP's air and 7 % of MPG's.
- **Upward tries are costly.** It holds, in the form above: the tries themselves are short, but
  their verdict comes from first copies alone, which costs the climb.

## What is not settled here

- **Generalisation.** Six draws per cell on two channels at one SNR do not show how a different
  judgement would behave on everyday paths. 00-method.md §4's R2-R4 are for that.
- **Rung 11 on MPP.** Its spread (0.98-1.37) is the widest; rung 10 is the steadier gain.
- **Whether the 18-21 % can be had.** A controller that must find the rung pays for the search,
  so it will not reach a held rung's figure. The candidates' R1 line (MPP +10 %) allows for that.

## Verdict

At ARSFI 0 dB on MPP and MPG, the rate controller loses about a fifth of the goodput a held rung
gets. The loss comes from judging a faster rung by first copies decoded alone, which ignores
what HARQ combining delivers. Step 3 may write candidates for that rule, with Facundo's OK.
