# Study 1: data spread over a transmission

Status: screened 2026-12-28, verdict "no" (§5). Candidates were registered before any screen run; amended the same day, before
any counted run, to the baseline's twelve frames a transmission and a block interleaver. Method:
[00-method.md](00-method.md). Nothing here changes the released modem or the air protocol.

## 1. Question

A weak OFDM transmission is several data frames of about a second each, each frame its own LDPC
codeword. On MPG (0.1 Hz Doppler) a fade lasts several seconds, so a frame lies inside one fade
and its codeword sees one channel state. If each codeword's symbols were dealt out over the whole
transmission, every codeword would see several channel states (time diversity). A longer codeword
(one LDPC block over the whole transmission) gives the same diversity and a stronger code. The
question is how much steady delivery either gains at ARSFI's 0 dB point on MPG and MPP, net of
what it costs: a spread or long group is resent whole when any part fails, where today only the
failed frames go again.

## 2. Arms

All arms send the same payload bytes in the same frames, at the same rung, power and RV sequence
(0, 0, 2, 3). Tool: [scratch/spread_frames.py](scratch/spread_frames.py), on the shared IONOS frame
tool's channel and noise.

* **plain**: today's frames. A frame's codeword is resent alone until it decodes.
* **spread (S)**: the N codewords of a transmission keep today's length; their symbols, as one
  stream, go into the N frames through a block interleaver (rows of N, read by column), so each
  codeword is spread evenly over all N frames. A group is resent whole while any of its
  codewords fails.
* **long (L)**: codewords m frames long at the rung's rate, m the largest divisor of N whose
  payloads fit one NR LDPC block (8,448 information bits), N/m of them interleaved over the N
  frames the same way. Resent whole until every codeword decodes.

Registered second, on 2026-12-28 after the first rungs of the screen showed the whole-group
resend costing more than spreading gained, and before any run of them:

* **spread_r** and **long_r**: as spread and long, but a retransmission carries only the
  codewords still undecoded, interleaved over as many frames as they fill. The link already
  resends block by block, so this costs no new acknowledgement.

A missed frame (not detected) is an erasure: zero information on its symbols. The frame's mode
and RV are taken as sent; the tool counts how often the chips named them right.

## 3. Points and draws

* Rungs 9, 10 and 11 (QPSK 1/3, 1/2 and 2/3), where the baseline sends 77 % of its MPG data
  frames (first three trials), then 7, 8 and 12.
* N = 12 frames a transmission (the baseline's median), then N = 4. The gap between
  transmissions is 2.7 s (the baseline's exchange, 15.3 s, less twelve frames).
* MPG and MPP at 0 dB, A2 reference; then -1.5 and +1.5 dB for the arms that pass.
* About 400 frames of payload a point and arm, in five seeds of 84 frames; up to 6 copies.
* Tone rung 5 at the equal-peak point follows, with the tone codec, once the OFDM screen is read.

## 4. Measure and decision

The measure is payload bytes delivered per frame of air sent, over all copies (`decoded[-1] /
frames_sent`). It converts to B/min with the baseline's share of an exchange per data frame
(§3.5 of the method: the model must first predict the baseline's steady rate within 15 %). The
best rung of each arm is compared with plain's best rung, since the rate controller chooses.

Pass lines are the method's §5: at least +10 % on both MPG and MPP at the A2 point, and not lower
at the equal-peak point; +5 to +10 % goes to the author with its curves; under +5 % on both
channels for both arms, the study stops and reports "no".

Costs weighed with the result, whatever it is: latency (a long or spread group delivers nothing
until the whole transmission is read), short messages (a message shorter than N frames gains
nothing), and what the protocol would need (a group acknowledgement, the count of frames fixed
before the first is sent).

## 5. Results (2026-12-28)

The screen ran as registered: 600 runs, five arms, rungs 7 to 12, N = 12 and N = 4, MPG and MPP
at 0 dB on the A2 reference, five seeds a point. The JSON lines are in
`/mnt/project-files/weak-signal/spreading-screen.jsonl`; the table is
[scratch/screen_table.py](scratch/screen_table.py)'s output.

**Verdict: no.** At each arm's best rung no candidate reaches the method's +5 % stop line on
either channel; the study stops (method §5).

Each arm at its own best rung, payload bytes delivered per frame sent, against plain's best:

| N | Channel | plain | spread | spread_r | long | long_r |
|---:|---|---:|---:|---:|---:|---:|
| 12 | MPG | 71.5 (rung 11) | 0.915 | 0.973 | 0.965 | 0.980 |
| 12 | MPP | 63.1 (rung 11) | 0.939 | 1.008 | 1.001 | 1.017 |
| 4 | MPG | 71.2 (rung 11) | 0.949 | 0.999 | 0.956 | 0.956 |
| 4 | MPP | 63.5 (rung 11) | 0.936 | 1.009 | 1.013 | 1.013 |

With five seeds of about 84 frames a point, differences of 2 % are inside the draw's spread.

Rung by rung (N = 12, ratio to plain at the same rung):

| Rung | MPG spread_r | MPG long_r | MPP spread_r | MPP long_r |
|---:|---:|---:|---:|---:|
| 7 | 1.096 | 1.110 | 1.160 | 1.207 |
| 8 | 1.019 | 1.096 | 0.939 | 0.968 |
| 9 | 1.006 | 1.036 | 0.976 | 0.961 |
| 10 | 1.034 | 1.043 | 0.972 | 0.971 |
| 11 | 0.973 | 0.980 | 1.008 | 1.017 |

What the numbers say:

* **The gain lives where the link does not go.** Spreading and long words raise first copies
  where a frame alone is close to decoding (rung 7, where plain decodes 84 % of first copies on MPG and 81 % on MPP; long words 94 and 100 %).
  There they deliver 10 to 21 % more a frame (rung 8 on MPG too, 10 %). But rung 7 carries 39 to 46 B a frame against
  rung 11's 63 to 72, so it is never the best rung at this point.
* **At the rungs the link uses, HARQ already takes the time diversity.** At rungs 10 and 11 a
  first copy seldom decodes in any arm (0 to 20 %). Each block then decodes by combining copies
  sent seconds apart, which see different fades: the diversity spreading would add is already
  there. On MPP, where a fade is shorter than a frame, spreading averages a channel already
  below threshold, and the second copy decodes less often (rung 11: 1 % against 18 %).
* **Whole-group resends cost 5 to 9 %.** The first pair (spread, long) resent a group while any
  codeword failed; resending only failed codewords (spread_r, long_r) recovers that and no more.

Not run, by the stop rule: the -1.5 and +1.5 dB points, the equal-peak point, and tone rung 5.
The earlier model of four codewords spread over four tone100-153 frames (bench/arsfi/weak, on
branch claude/project-thread-4tt10v) raised first copies by about 10 points at the bench's
-5.5 dB and lowered them below -6.5 dB; rung 5 carries 1 to 2 % of the baseline's data frames at
this point. One lead is left open: at the equal-peak point the link sits about 5.5 dB lower,
where rungs 7 and 8 and the tone floor carry the data, and that is where this screen saw a gain.
It would need its own screen and the author's decision.

Costs, for the record, had a candidate passed: a long or spread group delivers nothing until the
whole transmission is read (up to 12 s of latency a block); a message shorter than N frames
gains nothing; and the protocol would need the count of frames fixed before the first is sent.

## 6. Added point at the per-point reference (registered 2026-12-28 20:55Z, before its run)

The second baseline (baseline-beta32.md) moves the link down: at the per-point reference rungs 7
and 8 carry 30 to 33 % of data frames (A2: about 20 %) and tone rung 5 6 to 17 %. Those are the
rungs where this screen saw a gain, so the A2 verdict may not hold there. One more screen point,
registered before it runs:

* Arms plain, spread_r, long_r (the whole-group arms lost at every rung and are left out); N = 12;
  rungs 7, 8, 9, 10, 11; five seeds a point; everything else as §3.
* Noise: the per-point offsets of the second baseline, MPG at -1.18 dB and MPP at -0.99 dB on
  the OFDM reference.
* Verdict as §4: each arm at its best rung against plain's best rung, bytes delivered per frame
  sent. +5 % on either channel reopens the study (the method's §5 line); under it the "no"
  stands at both references. The equal-peak point and tone rung 5 stay out of this screen.

### Results of the added point (2026-12-28)

150 runs, as registered. JSON lines: `/mnt/project-files/weak-signal/spreading-screen-pp.jsonl`.

| Rung | MPG spread_r | MPG long_r | MPP spread_r | MPP long_r |
|---:|---:|---:|---:|---:|
| 7 | 1.073 | 1.104 | 1.158 | 1.272 |
| 8 | 1.023 | 1.051 | 0.974 | 0.958 |
| 9 | 1.046 | 1.024 | 1.028 | 0.986 |
| 10 | 1.012 | 1.000 | 0.981 | 0.960 |
| 11 | 1.021 | 1.020 | 1.046 | 1.058 |

Plain's best rung is 11 on both channels (58.8 B a frame on MPG, 53.2 on MPP), and so is every
arm's. Against it: MPG spread_r 1.021, long_r 1.020; MPP spread_r 1.046, **long_r 1.058**.

**long_r on MPP crosses the +5 % line by 0.8 points at this reference, so by §6 the study
reopens there. No arm reaches the method's pass line (+10 % on both channels) at either
reference.** Paired seed by seed, long_r beats plain on all five (1.03 to 1.09). Part of the margin is the
screen's cap of six copies: plain lost a block or two in four of five seeds (98.8 % of its
bytes), which a real link would send again. Counted in frames sent alone, long_r sent 1,440
frames to plain's 1,506 for the same bytes: 4.6 % fewer, under the line. At the A2 reference
the same arm reads 1.017. What follows depends on the author's choice of reference.
