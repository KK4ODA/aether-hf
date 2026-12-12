# Aether FM: the channel model against the radios (Gate 2)

| | |
|---|---|
| Status | Gate 2 accepted with limits (the author's choice, 2026-12-12; ADR-0115 §3, *Gate 2's result*). Judged twice: the second judging still missed narrowly on the FTM-6000 and TM-D710, and by 4.3 dB on the IC-9700's receive response |
| Date | 2026-12-12 |
| Model | `model/aether_model/fm/` at `c575251` for the first judging; filter orders and a receive tone stage added for the second |
| Recordings | the three Phase A sessions of `02-recording-plan.md` (2026-12-10/11, 2026-12-11, 2026-12-12) |
| Scripts | `scratch/gate2/` (the fits, `judge.py` and `judge2.py`, the runs' analyses) |

## The second judging

Gate 2 still does not pass, but every remaining miss on the FTM-6000 and the TM-D710 is within
0.9 dB of the tolerance and inside what the recordings themselves fail to repeat. One miss is a
missing stage: the IC-9700's receive response, 4.3 dB off.

The model gained the two stages the first judging named: an order for each of its four filters
(`highpass_order`, `splatter_order` on the transmitter, `highpass_order`, `lowpass_order` on the
receiver) and a first-order low-pass on the receiver's audio (`tone_hz`), all defaults unchanged.
The criteria are ADR-0115 §3's amendment of 2026-12-12: spoiled steps left out, the drive judged
at the curve's 1 dB-down edges, the response normalised over 700–1300 Hz and compared on the bins
the recordings repeat, the sender's card noise set once a session.

### The numbers fitted

The filters were fitted first on the four directions' responses together, each radio's filters
shared between the directions it takes part in, then each direction's levels and noise with the
filters held. The FTM-6000 and the TM-D710 came first; the IC-9700 was fitted with the FTM-6000's
side held.

| Radio | Transmit high-pass | Transmit top edge | Receive high-pass | Receive low-pass | Other |
|---|---|---|---|---|---|
| FTM-6000 | 448 Hz, 2nd order | none in the band | 340 Hz, 4th order | 2841 Hz, 5th order | |
| TM-D710 | 270 Hz, 2nd order | 3600 Hz, 4th order | 332 Hz, 4th order | 2539 Hz, 2nd order | |
| IC-9700 | 250 Hz, 3rd order | 3130 Hz, 24th order | 323 Hz, 3rd order | 2644 Hz, 5th order | receive tone stage at 1245 Hz; compressor at −5.7 dB, ratio 10 |

The FTM-6000's and TM-D710's levels and noise moved by under 1.3 dB from the first fit. The
mountain station's transmitted card noise, now set once a session, is −29.2 dBFS in session 1 and
−33.0 dBFS in the IC-9700's session, where its card also drove the FTM-6000 1.9 dB softer. The
IC-9700's receiving card noise rose 4.9 dB and its gain 3 dB as the tone stage took part of the
band. Its compressor's ratio went from 4 to 10, which holds its heard level flat at −27.1 dBFS
as the radio does. The numbers are `scratch/gate2/fit-A7.json` to
`fit-D7.json`; `judge2.py` judges every run and writes `judged2.json`.

### Each run

SNDR counts the judged steps within 2 dB, after the spoiled ones are left out. The drive edges are
the curve's 1 dB-down points, recording / model; "end" is past the sequence's end.

| Run | Setting | SNDR steps | Drive edges, dBFS | Floor, dB | Response |
|---|---|---|---|---|---|
| **Mountain to home** | | | | | |
| 01:59:54Z (fitted) | 0 dB | 13 of 13 (−19.5 left) | −23.0, −14.4 / −21.5, −13.6 | −14.4 / −13.9 | 2.1 dB at 900 Hz |
| 00:17:02Z | 0 dB, FM Bench 0.2.0 | 14 of 14 (−36 left) | **−18.0**, −14.3 / −21.5, −13.6 | −15.2 / −13.9 | 2.1 dB at 400 Hz |
| 00:19:51Z | 0 dB, FM Bench 0.2.0 | 14 of 14 | −21.8, −13.3 / −21.5, −13.6 | **−27.1** / −13.9 | 1.2 dB |
| 02:07:47Z | 30 dB | 14 of 14 | −20.9, −13.5 / −21.4, −13.4 | −12.8 / −13.8 | 1.8 dB |
| 01:45:52Z | 40 dB | 10 of 13 | −22.8, **−19.0** / −20.7, end | −12.3 / −11.7 | 2.3 dB at 3350 Hz |
| 20:40:01Z, session 2 | 40 dB | 13 of 14 | −20.6, **−13.8** / −20.7, end | −12.9 / −11.7 | 2.5 dB at 400 Hz |
| 23:46:13Z, session 2 | 40 dB | 14 of 14 | −21.0, **−12.5** / −20.7, end | −12.5 / −11.7 | 2.9 dB at 450 Hz |
| 01:54:39Z | 50 dB | not heard / not heard | | | |
| **Home to mountain** | | | | | |
| 01:28:00Z (fitted) | 0 dB | 12 of 14 | −33.7, **−29.0** / −34.6, −26.7 | −8.6 / −8.1 | 2.0 dB at 250 Hz |
| 00:14:23Z | 0 dB, FM Bench 0.2.0 | 8 of 10 (8 left) | −33.6, −28.2 / −34.6, −26.7 | −8.3 / −8.1 | 2.3 dB at 3500 Hz |
| 23:18:25Z, session 2 | 0 dB | 12 of 12 (2 left) | −35.0, −25.7 / −34.6, −26.7 | **+12.0** / −8.1 | 1.9 dB |
| **Mountain to IC-9700** | | | | | |
| 23:59:09Z (fitted) | 0 dB | 13 of 13 (−24 left) | **−21.1**, −15.5 / −23.2, −15.1 | −7.0 / −7.4 | **4.3 dB at 250 Hz** |
| **IC-9700 to mountain** | | | | | |
| 00:03:50Z (fitted) | 0 dB | 12 of 12 | −37.7, end / −36.9, end | −7.7 / −7.1 | 2.9 dB at 3250 Hz |

On the four fitted runs: SNDR passes three, the drive two, the floor four, the response one
(the first judging, on the old rules: SNDR one, the drive two, the floor three, the response one,
with misses of 2.8 to 6 dB). The 30 dB run passes all four criteria.

### What is left

**Inside the recordings' own scatter.** Three runs of each direction on one day do not repeat
the drive criterion within 2 dB: the mountain-to-home lower edge reads −23.0, −18.0 and −21.8 dBFS
at 0 dB, the home-to-mountain upper edge −29.0, −28.2 and −25.7. The model sits within 2 dB of two
runs of three in both. The misses of 2.1 to 2.9 dB on the fitted runs (the response at 900 Hz by
0.1, two home-to-mountain steps by 0.5 and 0.9, the upper edge by 0.3, the IC-9700 run's lower
edge by 0.1) are of that size.

**The IC-9700's receiver is a shelf, not a pole.** Against the FTM-6000's own transmitter as the
TM-D710 hears it, the IC-9700 receives 3.3, 4.8, 5.1 and 6.5 dB lower at 1.5, 2, 2.5 and 3 kHz: a
step of about 5 dB that flattens above 2 kHz. A first-order low-pass keeps falling (at 1.1 kHz,
4.3, 6.0, 7.9 and 9.3 dB), so the fit splits the difference and misses by 2.3 to 2.7 dB in
1.5–2 kHz and 4.3 dB at 250 Hz, where it moved the high-pass to make up. The stage is a shelf
(a pole and a zero). It is not a setting: the author ran the IC-9700 in FM-D with FIL1, USB
audio, and no receive HPF or LPF, so the shelf is the radio's own FM-D USB audio path.

**The IC-9700's transmit top edge is steeper than a Butterworth's.** −5.3 dB at 3.0 kHz and
−28.8 dB at 3.3 kHz; a 24th-order filter at 3130 Hz leaves 2.9 dB at 3250 Hz, one bin. A DSP
filter (elliptic or FIR) would make it; no waveform decision rests on the band above 3.2 kHz.

**The 40 dB runs roll off at the top; the model at CNR 6 does not.** Their upper edges read
−19.0, −13.8 and −12.5 dBFS; the model's curve stays within 1 dB of its top to the end of the
sequence at −10.5 dBFS. Their SNDR steps miss by 2.2 to 2.9 dB in four places of 41. Near the FM
threshold, clicks come and go, and the curve's scatter is 2 to 3 dB.

**The floors that miss are station effects**, as in the first judging: the mountain PC's 14 dB
lower transmit noise on 00:19:51Z, and a dropout in session 2's floor segment.

### The decision for the author (the author chose the first way)

1. **Accept Gate 2 with these limits written down** (recommended). The FTM-6000 and TM-D710
   profiles are kept as fitted, the IC-9700's with its receive response marked 4.3 dB off below
   2 kHz. SNDR against drive, the criterion the waveform is sized on, holds on every run but the
   near-threshold ones. ADR-0115 is then accepted and Phase C starts on these profiles.
2. **Add a shelf stage and a sharper transmit filter for the IC-9700** and judge again. No radio
   session; the FTM-6000 and TM-D710 do not change. The shelf is the radio's own (FM-D, FIL1, USB
   audio, no receive HPF or LPF), so a stage is the only way to fit it.
3. **Widen the drive tolerance to the recordings' repeat scatter** (about 5 dB) by a further
   amendment, and judge again. The response and SNDR misses stay.

## The first judging

### The verdict

Gate 2 does not pass as ADR-0115 §3 writes it. The model reproduces SNDR against drive, the
criterion that sizes a waveform, within 2 dB on every step of every run that reached the far
station whole, in all four directions, with one set of numbers per direction. One CNR offset
explains the mountain-to-home runs at 0, 30, 40 and 50 dB of attenuation. Three criteria miss:

- **Band response** misses at the band edges in three of the four directions (2.8 to 6 dB, all
  under 450 Hz or over 2.6 kHz) and through the middle on the IC-9700's receiver (4.4 dB at
  1.9 kHz). The model's filters have fixed orders, and two radios need a stage it lacks.
- **The audio floor** misses on the IC-9700's receiver (3.6 dB) and on one mountain-to-home run
  whose floor sat 14 dB lower than the others, with the same radios and settings.
- **Drive at the peak** misses where the curve has no peak: the IC-9700's transmitter holds SNDR
  within 1.2 dB from −36 to −10.5 dBFS, and the 40 dB runs are flat within the step scatter, so
  the recording's best step is wherever the scatter puts it.

None of these is a parameter forced to fit. Each names a stage, a station effect or a rule, below.

### What was fitted

Each direction is one `FmLinkConfig`: the sender's sound card (its noise), the transmitter (the
gain that places full scale against the limiter, the limiter's Rapp knee, a compressor where the
radio has one, its high-pass and splatter filter), the path's CNR, the receiver (its high-pass,
low-pass and output gain, the squelch on or off), and the receiving sound card (its noise). The
emphasis stays the standard 750 µs at both ends. A fit runs the 117 s sequence through the model
(`tools/fm_bench.py`'s `run_model`, seed 1) and measures it with the same `analyse` as the
recording, then moves the numbers by Nelder-Mead: SNDR on the judged steps, the heard level on
every step, the floor, and the response.

The order keeps each radio's numbers fixed once found, as §3 asks. The FTM-6000 and the TM-D710
were fitted first, each direction on its 0 dB run of session 1. The IC-9700's two directions were
then fitted with the FTM-6000's transmitter or receiver held as found, so the IC-9700 alone
moved.

| | Mountain to home | Home to mountain | Mountain to IC-9700 | IC-9700 to mountain |
|---|---|---|---|---|
| Fitted on | 01:59:54Z, 0 dB | 01:28:00Z, 0 dB | 23:59:09Z, 0 dB | 00:03:50Z, 0 dB |
| Transmitter gain | 14.7 dB | 24.0 dB | (FTM-6000's) | 27.1 dB |
| Limiter knee (Rapp p) | 1.9 | 1.9 | (FTM-6000's) | 2.0, with a compressor at −6 dB |
| Transmit high-pass, splatter | 424 Hz, 2925 Hz | 401 Hz, 2944 Hz | (FTM-6000's) | 338 Hz, 2488 Hz |
| Sender's card noise | −29.2 dBFS | none | (mountain card's) | none |
| Receive high-pass, low-pass | 290 Hz, 3956 Hz | 149 Hz, 3169 Hz | 265 Hz, 2336 Hz | (FTM-6000's) |
| Receiving card noise | −44.8 dBFS | −31.9 dBFS | −43.3 dBFS | (mountain card's) |
| Receiver gain | −11.5 dB | −18.3 dB | −19.6 dB | (FTM-6000's) |
| Squelch | open | closes | open | closes |

Card noise is white over the 24 kHz band: −29.2 dBFS is about −39 dBFS in 450–2850 Hz.

The fitted numbers say where the 12 dB ceiling comes from. **Mountain to home**, the mountain
station's own transmit audio carries noise at about −39 dBFS in the data band, before the radio:
a floor the FTM-6000 sends to air along with the signal. **Home to mountain**, the mountain's
receiving sound card adds about −42 dBFS in the band whether or not a carrier is up. Both are the
mountain station's audio path (its PC and Digirig), not the radios and not the path. The IC-9700's
receive side adds −43 dBFS, which is why its runs reach 13.7 dB.

The mountain-to-home CNR is 46 dB less the attenuation: 46 dB at 0 dB, 16 at 30, 6 at 40, and
−4 at 50, where the model hears nothing, as the radio heard nothing. An offset of 44 to 47 keeps
50 dB unheard; 46 fits the 40 dB curve best. Home to mountain has no offset: the FTM-6000's
squelch shut at 10 dB, so the threshold the runs bracket is its squelch setting, which nobody can
read in the locked room, not the path.

### Each run against the model

SNDR counts the judged steps (15 dB under the recording's peak drive to 6 dB over) within 2 dB.
Drive at the peak, floor and response are recording against model; the response is the largest
difference wherever the recording is within 20 dB of its own peak.

| Run | Setting | SNDR steps | Drive at peak, dBFS | Floor, dB | Response |
|---|---|---|---|---|---|
| **Mountain to home** | | | | | |
| 01:59:54Z (fitted) | 0 dB | 12 of 14 | −17.5 / −17.5 | −14.4 / −13.4 | 2.0 dB at 450 Hz |
| 00:17:02Z | 0 dB, FM Bench 0.2.0 | 14 of 14 | −15.8 / −17.5 | −15.2 / −13.4 | 3.7 dB at 300 Hz |
| 00:19:51Z | 0 dB, FM Bench 0.2.0 | 14 of 14 | −15.3 / −17.5 | −27.1 / −13.4 | 2.0 dB at 350 Hz |
| 02:07:47Z | 30 dB | 14 of 14 | −19.0 / −17.3 | −12.8 / −13.2 | 2.5 dB at 2050 Hz |
| 01:45:52Z | 40 dB | 11 of 13 | −13.5 / −18.3 | −12.3 / −11.1 | 3.3 dB at 2750 Hz |
| 20:40:01Z, session 2 | 40 dB, afternoon | 12 of 14 | −16.6 / −18.3 | −12.9 / −11.1 | 6.4 dB at 350 Hz |
| 23:46:13Z, session 2 | 40 dB, evening | 14 of 14 | −16.9 / −18.3 | −12.5 / −11.1 | 4.7 dB at 2650 Hz |
| 01:54:39Z | 50 dB | not heard / not heard | | | |
| **Home to mountain** | | | | | |
| 01:28:00Z (fitted) | 0 dB | 13 of 14 | −31.0 / −31.7 | −8.6 / −6.9 | 2.8 dB at 400 Hz |
| 00:14:23Z | 0 dB, FM Bench 0.2.0 | 9 of 13 | −31.5 / −31.7 | −8.3 / −6.9 | 2.4 dB at 400 Hz |
| 23:18:25Z, session 2 | 0 dB | 12 of 13 | −32.2 / −31.7 | +12.0 / −6.9 | 2.1 dB at 400 Hz |
| **Mountain to IC-9700** | | | | | |
| 23:59:09Z (fitted) | 0 dB | 13 of 14 | −23.8 / −17.3 | −7.0 / −10.6 | 4.4 dB at 1900 Hz |
| **IC-9700 to mountain** | | | | | |
| 00:03:50Z (fitted) | 0 dB | 12 of 12 | −33.1 / −22.4 | −7.7 / −8.0 | 6.0 dB at 3000 Hz |

Every SNDR miss is a step the recording lost or spoiled, not a curve the model draws wrong:

- 01:59:54Z: the −19.5 dBFS step, which `analyse` reports as lost (8.4 dB between 12.1 and 12.3);
  and −15 dBFS by 2.0 dB.
- 01:45:52Z: −18 and −16.5 dBFS, 5.7 and 6.3 dB among neighbours of 9.1 and 7.4, at CNR 6 where
  clicks come and go.
- 20:40:01Z: −30 and −16.5 dBFS, 2.1 and 2.5 dB off.
- 01:28:00Z: −40.5 dBFS, 3.2 dB between 3.7 and 8.2.
- 00:14:23Z: four steps of a run FM Bench 0.2.0 recorded with timing jumps (heard 13 dB louder
  than its neighbours, SNDR near 0).
- 23:18:25Z: the −30 dBFS step, a dropout.
- 23:59:09Z: the −24 dBFS step reads 15.1 dB between 8.7 and 11.6, the bump the session's
  write-up took for hum dropping away.

The recordings' own step-to-step scatter is 1 to 2 dB on the flat part of a curve, the size of
the criterion.

### The misses

**The response's edges are filter orders.** The model's receive high-pass is a sixth-order
Butterworth, its receive low-pass and the transmit splatter filter fourth order, the transmit
high-pass third. The radios' edges are gentler at the bottom (home to mountain: −16, −8 and −1 dB
at 200, 300 and 400 Hz, a second-order shape) and, on the IC-9700's transmitter, far steeper at
the top: −5.3 dB at 3.0 kHz and −28.8 dB at 3.3 kHz, 24 dB in 300 Hz, which no fourth-order
filter makes. Moving the corner trades one edge's error for the other's (`fit-D.json` with the
splatter filter at 3.1 kHz: 0.1 dB at 3 kHz, 11.7 dB at 3.25 kHz). The missing stage is a filter
order per radio, for each of the four filters.

**The IC-9700's receiver falls from 1 kHz.** Its response is −3.9, −6.1, −8.5 and −11.3 dB at
1.5, 2, 2.5 and 3 kHz against the FTM-6000's own transmitter, which the TM-D710 receives flat to
2 kHz. That is about 6 dB an octave on top of the de-emphasis: a second de-emphasis or a tone
stage in the radio. The model's receiver has one de-emphasis and a low-pass, and neither moves
1.5–2.5 kHz without moving 3 kHz too. The missing stage is a first-order low-pass in the receiver.
Its menu setting is worth reading on the radio (whether its USB audio de-emphasises, or a treble
setting), since a setting would be cheaper than a stage.

**The floor follows the mountain PC.** The mountain's transmitted noise was −39 dBFS in the data
band on every mountain-to-home run but 00:19:51Z, where it was 14 dB lower, with the same radios
and levels two minutes after 00:17:02Z. It is the station's sound path, not the FTM-6000, so it
belongs in the station's sound card, set per session, not in the radio's profile. The IC-9700's
3.6 dB is its floor measured against a heard level the model puts 1.5 to 2.4 dB low above
−21 dBFS: the same fit cannot raise the floor without lowering SNDR at the top, so this one is a
real miss, small, and tied to the receive response above. Session 2's home-to-mountain floor of
+12 dB is a dropout inside the recording's floor segment.

**Drive at the peak needs a peak.** `analyse` takes the best step and a parabola through its
neighbours. On a curve flat within the scatter, the best step is a draw. The IC-9700's transmitter
is a compressor (its heard level stays at −27 dBFS from −36 to −10.5 dBFS while SNDR stays near
11.6 dB), and the model with a compressor draws the same flat line within 1.6 dB. The criterion
judges a clipping limiter's curve well and a compressor's not at all.

**Session 2 does not count by its own rule.** Its 40 dB reference read 11.6 dB in the afternoon
and 9.7 dB in the evening, so it fails §3's 1 dB repeat. The model at the session 1 offset
matches the evening run on every step and the afternoon run on 12 of 14: the path was about 2 dB
better that afternoon. One offset per direction holds within a session, not across days.

### What this means for the work

SNDR against drive is the model's job in Phases C and D: the waveform's drive, the limiter's
knee and the rate where the floor stops it. That part matches every radio and both directions,
through the threshold at 40 dB and to silence at 50 dB. The response matters for the equaliser
and for the waveform's band; the misses sit where the response is 5 to 30 dB down already, except
the IC-9700's receiver.

The ceiling near 12 dB is the mountain station's audio, measured here twice. Any FM figure from
these recordings is a figure for that station's audio path, not for FM.

### The decision then (the author chose the first way)

Three ways on:

1. **Add the missing stages and re-judge** (recommended). A filter order per filter and a
   first-order receive low-pass in `channel.py`; the sender's card noise set per session; drive
   at the peak judged on the curve's 1 dB-down edges, so a flat curve passes when the model is
   flat too; lost steps (`analyse` already flags them) left out. The SNDR fit does not move. No
   radio session is needed. Each change to the criteria is the author's, as an amendment to
   ADR-0115 §3.
2. **Accept the fit as it stands** and carry the misses into Phase C as known limits.
3. **Record again** with the mountain station's audio cleaned up first. It would raise the
   ceiling, which no change to the model can, but it does not fix the misses above.
