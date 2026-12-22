# The rate controller's fifth review: the guess for a rung not yet tried, at 2300 Hz

*Started 2026-12-22 at the author's decision, after the daily session reviews of 2026-12-19 to
12-21 met the rule of 2026-11-17 for two losses (`/mnt/project-files/session-reviews/rate-evidence.md`,
candidates (b) and (c)). The earlier reviews are `rate-control/` to `rate-control-4/`. Their
method stands: evidence first, criteria fixed before any run, and what a change removes said
with what it adds. The criteria in §5 were written before the first harness run of §4.*

## 1. The two losses on the air

Every session below ran at 2300 Hz with both sides uploaded, audio included.

| session | sender, path | what the sender's rate controller did | cost |
|---|---|---|---|
| 2026-12-20 22:05Z | KG9NI-2 to K2MO, 30 m, read at −7.4 dB median, frames −5.6 to −16 dB | opened its 300-byte reply at rung 5 (tone100-153); 9 sends, 2 never detected, 5 failed, 2 decoded alone | the session ended at 98 s with 3 blocks undelivered |
| 2026-12-19 14:14Z | W8BOC to KK4ODA-1, 40 m, read at −3.3 dB | opened at rung 5; the blocks kept rung 5 for four rounds after the choice fell to 4, 2 and 0 | 0 of 224 bytes in 220 s (rung 0 itself decoded 3 of 8: a path that carried almost nothing) |
| 2026-12-19 23:57Z | KK4ODA-1 to K2MO, 80 m, +8 to +11 dB | opened at rung 16, fell to 14, then 11, climbed back to 14 twice | air-weighted regret against the best measured neighbour +22 % |
| 2026-12-20 22:52Z | KK4ODA-1 to K2MO, 40 m, +8 to +12 dB | 14, 12, back to 14 one transmission later, 14 failing 13 of 24, then 11 | +25 % (rung 12 measured +47 % over the rung 14 stretch) |
| 2026-12-21 00:31Z | KK4ODA-1 to K2MO, 80 m, +6 to +12 dB | swung 9 to 14 and back four times in 8 minutes | +43 % |

`tools/c1_replay.py` repeats the session's own choices in 42 of 48, 23 of 25 and 8 of 10 new-block
transmissions of the three strong sessions: the controller did what its rules say.

## 2. The cause: the guess assumes a quiet path

C1 ranks each rung by data delivered per second of air: what its own frames delivered, plus a
guess worth two frames (the prior). On the 2300 Hz air the guess is the AWGN curve read 1 dB
under the reading (`WIDE_PRIOR_MARGIN_DB`, ADR-0111). A family offset learns how far the path
falls short, one number for all OFDM rungs and one for the tone rungs.

The 366 first copies the five sessions sent were scored against the guesses at the reading C1
held when it sent them (log loss, lower is better; mean predicted against observed decoding):

| guess | log loss | mean predicted | observed |
|---|---|---|---|
| AWGN curve 1 dB under (today) | 1.554 | 1.00 | 0.75 |
| AWGN curve 3 dB under (the 500 Hz air's) | 1.135 | 0.95 | 0.75 |
| AWGN curve 5 dB under (the best single margin) | 0.872 | 0.75 | 0.75 |
| ITU-R F.1487's four channels' mean (the fading tables) | 0.652 | 0.59 | 0.75 |
| the four channels' mean, 1 dB over the reading | **0.634** | 0.72 | 0.75 |

By rung at the readings C1 held: rung 12 decoded 78 of 99 (today's guess 1.00, the fading
tables +1 dB 0.77), rung 14 32 of 57 (0.98 against 0.39), rung 11 83 of 108 (1.00 against
0.65). The field's frames decode as ITU's fading tables say, about a decibel better. No AWGN
margin fits them, because the fading tables put rung 14 further from rung 12 than the AWGN
curves do; the one family offset cannot learn that either.

On a strong path the wrong shape makes the controller swing. Three or four failed frames at
rung 14 raise the OFDM offset by about 3 dB, which marks rung 12 and 11 down with it; rung 12's
successes then pull it back; rung 14's own frames age out in two or three transmissions, the
guess (p 0.99) outweighs what is left of them, and `_decide` or `_clean_climb` takes rung 14
again. On a weak path the guess puts rung 5 at p 1.00 at −7.4 dB where the fading tables say
0.30, and a short session has too few transmissions for the offset to learn.

## 3. The candidate

**F: on the 2300 Hz air the guess is the four channels' mean read 1 dB over the reading**, and
the family offset may fall to −8 dB (−5 today) so that a quiet path's frames move the guess back
to the AWGN curve within a transmission. It removes `WIDE_PRIOR_MARGIN_DB` and the AWGN guess
from the 2300 Hz air. The 500 Hz air is unchanged (no field evidence in this review). Its first
rung at −7.4 dB becomes 4 (tone100-105) instead of 5; at +11 dB, 12 instead of 16.

Left for later, if F does not close it: the stuck-block rule judges "hopeless" on the AWGN
threshold, so a block cut at rung 5 keeps its rung four copies after the choice has fallen.

## 4. The test

The harness (`tools/session_matrix.py`) on beta.22's daemon (`eccaaac`) and the same tree with F,
ten paired draws (seeds s, s+1000, …) of each typical scenario and three of each survival one.
Three typical scenarios are new and copy the field paths (`bench/scenarios/rate5/`):
`40m-strong-moderate-mail-2300` and `40m-strong-good-mail-2300` (a 21 kB reply at +11 dB on ITU
Moderate and Good) and `30m-weak-qsb-reply-2300` (a 300-byte reply at −6 dB on ITU Good with
slow fades of −6 to +3 dB). The others: `80m-weak-wide-test-2300`, `20m-dx-moderate-2300`,
`40m-winlink-exchange-2300` and `80m-steady-mail-2300` (a quiet path, AWGN). Survival:
`quick-awgn-2300`, `40m-good-throughput-2300`, `15m-equatorial-flutter-2300`,
`40m-rtty-contest-2300`, `40m-moderate-2300-vara-qrm`, `20m-long-path-echo-2300`,
`80m-band-closes-2300`.

## 5. Criteria, fixed before the runs

* **K1, strong fading paths.** The 21 kB reply's median time over ten paired draws is at least
  10 % shorter on one of the two strong mail scenarios and not longer on the other.
* **K2, weak path.** On `30m-weak-qsb-reply-2300` the reply is delivered in at least as many
  draws, and its median time is not longer.
* **K3, no typical path worse.** No typical scenario's median time (its largest transfer, or the
  Test's file rate) is more than 5 % worse, the quiet AWGN path included.
* **K4, survival.** Every survival scenario passes in as many draws as on beta.22 or one fewer, no
  radiated overlap anywhere, and no median air time more than 25 % longer.

A narrow miss goes to the author with its trace. F passes only if K1 to K4 hold.
