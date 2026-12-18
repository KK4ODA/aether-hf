# ADR-0147: A station advises 500 Hz when interference covers part of the wide channel

**Status:** accepted for building, 2026-12-07 (the author: "yes"). Step 1 is built: the station
works the advice out, logs it and records it, and shows nothing more. On its criteria (§7) C1
passed, C2 passed on three recordings of four, C3 missed (with the field's pauses, 2 draws of 3
advised and 1 inside its 120 s) and C4 passed. Step 1b (§8) also reads the noise under the other
station's fast tone frames: C6, C8 and C9 passed, C5 and C7 missed (the frames read the signal 3
to 6 dB under what the gaps read). Step 1c (§9) gives the frames their own threshold, 3 dB: C10
to C13 passed on draws, seeds and paths not run before. Steps 2 and 3 wait for its evidence. No
wire change, no configuration key, no schema bump.

## 1. Context

KG9NI's three RadioPost sessions with `KK4ODA-1` on 14.107 MHz at 2300 Hz, 2026-12-07, failed at
the fast tone rungs both ways (`docs/research/rate-control-4/01-evidence.md` §8). Another station's
signal sat at 700–1300 Hz audio, heard at both stations in bursts. It covered 6 of the 16 data
tones of rungs 4 and 5. It stayed below the sync blocks at 1300–1700 Hz, where the SNR is read, so
the reading overstated what the fast data met by about 5 dB. KG9NI's rung-4 frames decoded 0 of 10
at `KK4ODA-1`; `KK4ODA-1`'s rungs 4 and 5 decoded 0 of 15 at KG9NI. Report 19's session 4 lost
its opening the same way on 40 m.

The author's practice on such a path is a 500 Hz session. On the ladders
(`tools/ladder_table.py`):

| Path | 2300 Hz air | 500 Hz air |
|---|---|---|
| −3 dB, ITU Moderate, clean | rung 5 (tone100-153), 224 data bit/s | rung 3 (tone4x100-75), 107 data bit/s |
| −3 dB, today's signal | rung 2 (tone50-51), 72 data bit/s: rungs 4 and 5 lose 6 of 16 tones, rung 3 is beaten on fading paths | rung 3 or 4, 107 to 134 data bit/s, at 1300–1700 Hz above the signal |

So the narrow air is better only when something covers part of the wide channel. A weak reading
alone is no reason: clean, the wide air carries about twice as much at −3 dB.

Two facts limit what Aether can do about it now. A session keeps the bandwidth it was called in:
the station moves between airs only while idle (ADR-0026). And a RadioPost gateway call goes at
the bandwidth listed for the channel (RadioPost's D50), with `keep_bandwidth`, which a program's
`BW` also sets (ADR-0102): the choice is the operator's or the program's, never Aether's alone.

## 2. Decision

A station advises a 500 Hz session when the evidence of its own reception says one would carry
the path better. The operator decides; Aether never moves on the advice by itself.

### 2.1 The evidence

Advice needs all of this over the last two minutes of a 2300 Hz session (`WINDOW_S`, 120 s), from
the station's own reception:

1. **The cause: part of the wide channel is noisier than the 500 Hz channel.** The station reads
   the radio's audio in the gaps of the session: not transmitting, not deaf after its own
   release, and at least 0.2 s clear of every frame it reported (`GUARD_S`). A stretch of audio is
   judged once no frame can still be reported over it (`SETTLE_S`, 8 s). Each 2048-sample piece
   (42.7 ms at 48 kHz, Hann window) goes into 100 Hz bands from 500 to 2500 Hz. The reference is
   the 500 Hz channel's own band, 1300–1700 Hz. The cause is a run of at least two bands (200 Hz)
   outside it whose noise stands 6 dB or more over the reference (`INTERFERENCE_DB`). It needs 3 s
   of gaps in the window (`MIN_QUIET_S`). In KG9NI's sessions a station had 32 to 39 s of gaps in
   about 320 s.
2. **The symptom: the other station's data delivers little.** The data frames of the other
   station the engine filed in the window, at least 4 (`MIN_DATA_FRAMES`), measurement frames
   left out. The rate is the bytes of those that decoded, alone or by combining, at their rung's
   capacity, per second of their air. A frame never detected adds no air, which errs toward no
   advice.
3. **The prediction: a 500 Hz session would carry at least 1.3 times as much** (`BETTER`). The
   reading is the median SNR of the other station's frames in the window that decoded or that the
   receiver trusts, at least 3 of them. On the tone rungs it is read on the sync blocks at
   1300–1700 Hz, the 500 Hz channel's band, so it predicts the narrow air honestly. A rate
   controller of the 500 Hz air takes the window's echo readings (ADR-0087) and picks its rung as
   the master sizes a slave's first room (`safe_first_mode`, the four channels' mean prior,
   ADR-0144). The prediction is that rung's capacity per second of air times the prior's chance a
   frame decodes. No advice when that rung is 0 or 1: the floor's frames are the same on both
   airs.

Each part alone has innocent causes. The symptom alone fits a fading path, a 7 ms echo or flutter,
where the 500 Hz air's 10 ms tone symbols suffer as much; the echo readings already lower the
prediction for an echo. The cause alone fits a path the wide air still carries well. Hum or a
filter's skirt outside 500–2500 Hz is never read.

### 2.2 Whose reception

Each station judges only its own reception, from what it hears. With both sides recorded, that
covers both directions. Whether a caller should also advise on the other station's evidence (its
own data failing there, the cause unseen from here) is decided from step 1's recordings; it would
need the other station to say it, and so a protocol bump.

### 2.3 How often

Once a contact, when the evidence first holds. Not on a 500 Hz session, nor outside a session.

### 2.4 Step 1: measured and recorded

* A log line, `advice`, at the info level, once a contact: *interference detected at 700–1300 Hz
  while receiving KG9NI; at 500 Hz this path should carry about 103 bit/s, against 0 now*.
* The recording's `advice` event with the same words, and an `advice_reading` event every 30 s of
  a 2300 Hz session with the numbers behind it: the bands' excess over the reference, the gaps'
  seconds, the data frames, the reading, the 500 Hz rung, the rates.
* The control API's `advice` event once a contact: `remote`, `dial_hz`, `band_hz` (the run's
  edges), `excess_db`, `rung` (the 500 Hz rung), `predicted_bps`, `now_bps`, `reading_db`.
* `aetherd --advice-trace WAV --expect SIDECAR` runs a recording through the same measure, fed as
  the live station feeds it: the gaps from the sidecar's keying and frames, the data frames and
  readings from its frames. It prints a line every 30 s and the advice where it would be given.

### 2.5 Step 2: the advice on screen

After step 1's evidence, the panel shows it as the other banners are shown, on every tab, in the
author's words:

> Interference detected at 700–1300 Hz. Reconnect at 500 Hz now, or place the next call at
> 500 Hz?  **Reconnect at 500 Hz**  **Next call at 500 Hz**  ×

The tooltip has the numbers: what 500 Hz should carry, what the session carries, the tones the
signal covers. The waterfall marks the band while the advice stands.

* The panel's own session: **Reconnect at 500 Hz** ends the session cleanly and calls again at
  500 Hz at once. **Next call at 500 Hz** keeps the choice for that station on that band for two
  hours; the next call to it goes at 500 Hz through ADR-0035's move, and the call row says
  *500 Hz (advised)*.
* A RadioPost session: RadioPost chooses the bandwidth (its D50), so its window offers the same two
  choices from the `advice` event, and resumes the mail on the new call. That is RadioPost's work
  (RP-4 gains the event).
* A VARA-port program (Winlink Express, VarAC): it chooses the bandwidth (ADR-0102), and Aether
  cannot call again for it. The banner says *Interference detected at 700–1300 Hz. Choose 500 Hz in
  the program for the next call.*
* An unattended station shows nothing and acts on nothing; it logs and records.

### 2.6 Step 3: a move within the session

Only if step 2's sessions show that calling again costs too much. The floor's control frames are
the same signal on both airs, so the two stations keep reading each other's headers and
acknowledgements while they change: the operator's click asks, the other station agrees, and both
move at a slot both stated. A program's data never stops. It needs a protocol bump.

## 3. Criteria for step 1

Set before any recording was run through the measure or any harness run was made.

* **C1.** It advises on `KK4ODA-1`'s recording of the 14:46Z session (KG9NI's rung 4 0 of 10, the
  signal 9 to 10 dB over the rest in its gaps) and on KG9NI's of the 15:03Z session (`KK4ODA-1`'s
  rungs 4 and 5 0 of 15, the signal 6 to 16 dB over).
* **C2.** It stays silent on `KK4ODA-1`'s recordings of the 14:38Z session (KG9NI's rung 4 decoded
  2 of 2) and of the 15:03Z session (the signal 2 to 3 dB over in its gaps), and on its two of
  KG9NI's 80 m sessions of 2026-12-04 (flat gaps). KG9NI's recordings of 14:38Z and 14:46Z are
  recorded with no verdict set.
* **C3.** On the harness, `20m-partial-band-qrm-2300` (§4) gives advice at a station in each of 3
  draws, within 120 s of the session's first data frame; the same scenario with the signal taken
  out (`20m-partial-band-clean-2300`) gives none in 3 draws.
* **C4.** No advice in any scenario of the nightly set at 2300 Hz without interference (no `qrm`),
  one draw each; on those with interference, every advice names a band where the scenario puts a
  signal.

A miss is reported with its trace; the measure is not tuned on these recordings to pass.

## 4. The harness's path

`bench/scenarios/advice/20m-partial-band-qrm-2300.toml`, outside the nightly's set: ITU Moderate, KG9NI's readings (the caller heard at −3 dB, the called
station at −8 dB), a 1 kB message each way. A signal of the VARA HF class, 12 carriers 50 Hz apart
(600 Hz wide), at 1000 Hz audio, heard at both stations, its bursts at +6 dB over the caller's
signal: about 10 dB over the noise in its 600 Hz. The channel server's `ofdm-arq` kind takes
`carriers` and `spacing_hz` for it.

The script gives the path the field's pauses, added after C3's first run (§7). Programs reply
0.17 to 0.32 s after a delivery (Winlink Express on 2026-11-24, RadioPost Gateway on 2026-11-21),
so the field's quiet came from elsewhere: stretches of 4.6 to 26 s where neither station had
anything to send (an idle master grants every 10 s) or where an exchange was lost and both waited
on timers. The six recordings of 2026-12-07 (three sessions, both stations) have 12 to 19 s of
gaps in every two minutes. The script has the first kind, `wait 10` after the call and between the message and the
reply; its sessions then have 6 to 36 s of gaps in two minutes, where most draws had under 2. The
clean path has the same script.

## 5. What it removes

Nothing yet. It adds a module (`core/aetherd/src/advice.rs`, sans-IO, which the station and the
trace both feed), a trace tool (`advice_trace.rs`), two recording events, a control API event and
two harness scenarios. The rate controller and the engine are
unchanged; `aether_link` gains `rate_controller_for` (the controller an air's table gives, which
the engine already built privately) and `RateController::path_prior` (the four channels' mean
chance, which `safe_first_mode` already used).

## 6. Consequences

* A field build sends what it sent. Its log gains one line a contact at most.
* Step 1's recordings say how often the advice would come and whether it was right. Steps 2 and 3
  are decided on them.
* The measure leaves out what it cannot read yet: interference at the other station only, and a
  signal that sits inside 1300–1700 Hz (where a 500 Hz session would not escape it, so no advice
  is right).

## 7. Step 1's results

**C1 passed.** `KK4ODA-1`'s recording of 14:46Z gave the advice 53 s into the session: 700–1300 Hz
standing 11.6 dB over the 500 Hz channel's band in 12.2 s of gaps, KG9NI's 4 data frames
delivering 8 bit/s, a 500 Hz session expected to carry 80 at rung 3 from a −6.1 dB reading.
KG9NI's recording of 15:03Z gave it 84 s in: 800–1300 Hz at +8.8 dB in 3.3 s of gaps, 0 bit/s
against 36 at rung 2 from −11.6 dB.

**C2 passed on three recordings of four.** Silent on `KK4ODA-1`'s 14:38Z (1.8 s of gaps, too few)
and on both 80 m recordings (the gaps too few in the first, flat within 2 dB in the second). Not silent on `KK4ODA-1`'s 15:03Z: it gave the advice 67 s into the
session, 700–1200 Hz at +9.2 dB, KG9NI's frames delivering 67 bit/s against 107 at rung 3. The
criterion was set from that session's gaps as a whole, 2 to 3 dB over; over its first two
minutes the signal stood 8 to 10 dB over, and by 240 s into the session the gaps were flat. The advice read
what was there; the criterion's premise was wrong. KG9NI's 14:46Z, with no verdict set, gave it 257 s
into the session (700–1200 Hz, 27 bit/s against 78).

**C3 missed on the first run.** `20m-partial-band-qrm-2300` gave the advice in 1 draw of 3 (seed 3207, at both
stations); the clean path gave none in 3 draws. Two causes, from each draw's `advice_reading`
events and the trace, which repeats them:

* The harness's sessions leave 0.3 to 2.3 s of gaps in two minutes, under the 3 s the cause needs;
  the field's left 3.3 to 25.9 s. Between transmissions a harness station keys its answer a
  turnaround after the other's frames end, and is deaf 0.75 s after its own; the field's pauses
  were stretches with nothing to send and exchanges lost (§4). The draw that advised had a missed
  acceptance, whose wait gave the called station its gaps.
* At the station hearing the caller at −3 dB the harness's signal did not stop the fast data as
  the air's did: it delivered 96 to 224 bit/s in the first draw, and 100 to 160 after the first
  minute of the second, against the 82 to 106 a 500 Hz session was expected to carry. At the other station, reading −9 to −11 dB, the 500 Hz air's rung 2 is the
  wide air's rung 2, and silence is right.

**C3 missed again with the field's pauses, as written: 2 draws of 3 advised, 1 inside the 120 s.**
The measure read the signal in every draw at both stations, 700–1300 Hz at +7 to +9 dB over the
500 Hz channel's band. The clean path read no band 6 dB over in any draw, with 10 to 78 s of gaps
to judge from: its silence now tests something. Draw 2207 advised at both stations, the called
station 100 s after the session's first data frame (97 bit/s expected at 500 Hz against 72
delivered) and the caller 25 s after the first data frame it heard. Draw 3207 advised at both,
the called station 131 s after the first data frame, 11 s past the criterion, and the caller 22 s
after its first. Draw 1207 gave none: the wide data delivered 84 to 168 bit/s at the called
station against 82 to 86 expected at 500 Hz, and 85 to 152 at the caller against 61 to 70, and the
measure kept silent as its rule says. The harness's signal still spares the fast data in some
draws where the air's stopped it.

**C4 passed.** One draw of each of the nightly's 42 scenarios at 2300 Hz, on step 1's build. In
the 35 without interference no station advised and none read a band 6 dB over the 500 Hz
channel's; the measure had the gaps and the frames to judge at 8 of their 75 stations. In the 7
with interference it advised once: `40m-rtty-contest-2300`'s called station, 500–900 Hz, where the
scenario puts an RTTY signal at 700 Hz audio 3 dB over the session's, with 344 bit/s expected at
500 Hz against 255 delivered. The nightly's scripts keep the channel full, so the measure could
judge at 13 stations of 90: C4 says little about false advice in a quiet session. C3's clean path,
judged in every draw with no band read, says more.

The live station and `--advice-trace` agree on a harness recording to a few tenths of a second of
gaps and to the frame.


## 8. Step 1b: the noise under the other station's fast tone frames

The author, after step 1's results: a station often hears another signal on top of its
counterpart's while the counterpart transmits; that is the common case on 40 m. Step 1 read the
cause only in the session's gaps, so a session with few gaps (most of the harness's, and any busy
exchange) went unjudged. The gaps were the measure's limit, not the station's.

A fast tone frame (rungs 2 to 5 of the 2300 Hz air) sends one of 16 data tones at a time, 50 or
100 Hz apart, over 1125–1875 or 750–2250 Hz. In each data symbol the strongest tone is taken for
the signal and the other 15 hold noise. Each tone's median over the symbols it held noise in is
its noise (ADR-0104's `tone_noise`, with no tone known, read twice and shaped toward one level
where the tones differ by no more than their medians scatter). The receiver decodes the data
against one level, as before; the frame now also reports each data tone's noise
(`ToneFrame.data_noise`, model and port, held by the PHY vectors), and the station hands the
advice each tone's audio frequency as it arrived (the dial's centre, the receive mixer's offset,
the frame's carrier offset and the tone's own) with its noise. A frame's reading is each 100 Hz
band's mean tone noise over the mean of the tones in 1300–1700 Hz; the window's is each band's
mean over the frames that read it, at least 3 frames (`MIN_TONE_FRAMES`). The cause is then a run
of 2 bands or more 6 dB over, in the gaps or under the frames; the symptom and the prediction are
unchanged. A frame that did not decode reads as well as one that did. The recording's frames keep
the tones (`data_noise`, hertz and dB), `advice_reading` adds `tones`, `under` and `under_run`, and
the control API's `advice` event says `read_in`, `gaps` or `frames`. `--advice-trace` reads the
tones from the sidecar, or for a recording made before them through the replay's receiver.

A clean fading path does not read as interference. On the model (`docs/research/rate-control-4/
scratch/inside.py`), AWGN reads the tones flat; ITU Moderate and Poor at +20 dB read a dome, the
edges 2 to 4 dB under the middle, because a tone's neighbours leak into it and the edge tones have
one neighbour; NVIS at −3 dB reads within 1 dB. The middle, the reference, reads highest. A tone
carrying signal that is not the strongest adds that symbol's signal to its noise, about 1 symbol in
16: a few tenths of a decibel. OFDM frames (rungs 6 and up) are not read yet: their pilots'
noise (ADR-0104) is the way, if the tone frames show the reading earns it.

### 8.1 Criteria for step 1b

Set before any recording was run through the new measure or any harness run was made.

* **C5.** The noise under the other station's fast tone frames shows a run inside 600–1400 Hz at
  6 dB or more on `KK4ODA-1`'s recording of the 14:46Z session (KG9NI's rung-4 frames) and on
  KG9NI's of the 15:03Z session (`KK4ODA-1`'s rungs 4 and 5), and both still give the advice.
* **C6.** No advice on the two 80 m recordings of 2026-12-04 and on `KK4ODA-1`'s of 14:38Z, and
  under their tone frames no run 6 dB over.
* **C7.** C3 again, on the scenarios as they stand: `20m-partial-band-qrm-2300` gives the advice
  at a station in each of 3 draws within 120 s of the session's first data frame, and every
  station that heard 3 fast tone frames reads a run under them inside 600–1400 Hz; the clean path
  gives none and reads no run under its frames, in 3 draws.
* **C8.** C4 again: in the nightly's 35 scenarios at 2300 Hz without interference, one draw each,
  no advice and no run under any station's tone frames; in the 7 with interference, every advice
  names a band where the scenario puts a signal. Reported with how many stations each reading
  could judge.
* **C9.** On the model, with no interference: ITU Good, Moderate, Poor, NVIS and flutter at −6, 0,
  +10 and +20 dB, each of the four fast kinds, 12 frames each: no mean over 3 frames in a row
  reads a run of 2 bands 6 dB over, and the highest band outside 1300–1700 Hz is reported.

A miss is reported with its trace; the measure is not tuned on these to pass.

Added after C5 to C7 and C9 were judged, before C8 was run: C8 also reports the highest band
outside the 500 Hz channel's that any station read under its tone frames in a window of 3 or
more, to say what a threshold of the frames' own would do on sessions not yet looked at.

### 8.2 Step 1b's results

**C5 missed on one recording of two.** KG9NI's recording of 15:03Z read 700–1200 Hz at +6.7 dB
under `KK4ODA-1`'s frames once 3 of them had come, and gave the advice there, 70 s into the
session, where the gaps alone gave it at 84 s. On `KK4ODA-1`'s recording of 14:46Z the frames read
700–1300 Hz at +3 to +6 dB, never a run of 6, and the advice still came from the gaps at 53 s.
Three of KG9NI's rung-4 frames, read symbol by symbol: the signal was on through every tenth of
each frame, its power 9 to 13 dB over the middle tones' median, but its energy in a 10 ms symbol
is far from noise's, and each tone's median read it 4 to 8 dB over. The median is the right
reading of noise and reads a structured signal under its power. Read as power instead (each
tone's mean over the symbols it was not the strongest), after the fact and not adopted, the eight
recordings gain 1 to 2 dB under the frames, one run (`KK4ODA-1`'s 14:46Z, 800–1200 Hz at
+6.5 dB) and no false run; the gaps still read 4 to 6 dB more. Part of the rest is the reference:
the tone at 1328 Hz, inside the channel's band, has a 100 Hz bin that takes in the signal's skirt
above 1300 Hz.

**C6 passed.** No advice on the two 80 m recordings and on `KK4ODA-1`'s 14:38Z. Under the 80 m
frames every band read within 1 dB of the channel's; 14:38Z had 2 fast tone frames, under the 3
needed. The recordings with no verdict set: KG9NI's 14:38Z and 14:46Z read 1100–1200 Hz at
+3 dB under 3 and 4 frames, no run, and the gaps gave 14:46Z's advice at 257 s as before;
`KK4ODA-1`'s 15:03Z read 700–1300 Hz at +2 to +4 dB under 4 frames, and the gaps gave its advice
at 67 s as before.

**C7 missed.** The sessions repeated step 1's to the tenth of a second (the advice changes nothing
on the air), and so did the verdicts: draws 2207 and 3207 advised at both stations and 1207 gave
none, all from the gaps. On the clean path the frames read every band within 0.5 dB of the
channel's at all six stations. On the QRM path every station that heard 3 fast tone frames read
the signal at 700–1300 Hz, at +4 to +6 dB where its gaps read +7 to +9, and only two reached a
run: draw 2207's caller, 1100–1300 Hz at +6.4 dB on tone50 frames (which reach down to 1125 Hz),
and draw 3207's caller, 700–900 Hz at +7.0 dB, 510 s in.

**C8 passed.** One draw of each of the 42 scenarios: no advice at any of the 126 stations, and no
run under any station's frames. The nightly's paths are strong enough that the data goes at OFDM
rungs: 4 stations heard 3 fast tone frames, and the highest band outside the channel's that any
of them read under them was +0 dB. `40m-rtty-contest-2300`, which advised in C4, took another
course this time: its wide data delivered 534 to 730 bit/s against 129 to 255, and the advice
kept silent as its rule says.

**C9 passed.** 80 cases (five paths, four SNRs, four kinds), 960 frames, every one detected. No
mean over 3 frames in a row read a run; the highest band outside the channel's read +0.2 dB. At
+10 and +20 dB on Poor, NVIS and flutter the 50 Hz kinds read their edges 0.5 to 1.2 dB under the
middle: the dome §8 expects.

The frames' reading is built and on. On clean paths it reads within 0.5 dB of flat (960 model
frames, 10 harness stations), it gave one advice 14 s sooner, and it gave none falsely. Against
the 6 dB the gaps need it mostly decides nothing: it reads the field's and the harness's signals at
+3 to +6 dB. A threshold of the frames' own, 3 dB for example, would sit between the two. That is
a rule set from these results, so it would be judged on sessions not yet looked at.

## 9. Step 1c: the frames' own threshold

The author, after step 1b's results: give the frames their own 3 dB threshold
(`UNDER_FRAMES_DB`). A run under the other station's fast tone frames then counts at 3 dB over
the 500 Hz channel's band; a run in the gaps still needs 6 dB (`INTERFERENCE_DB`), since a power
mean over the gaps reads a signal at its power where the tones' medians read it 4 to 8 dB under.
Everything else is step 1b's. The threshold was chosen from step 1b's results (clean paths within
0.5 dB of flat, the field's and the harness's signals at +3 to +6 dB), so it is judged only on
draws, seeds and paths not run before.

### 9.1 Criteria for step 1c

Set before the threshold was built or any draw below was run. No upload newer than the
2026-12-07 sessions exists, so no field recording decides.

* **C10.** `20m-partial-band-qrm-2300` at variants 3, 4 and 5 (seeds 4207, 5207 and 6207): the
  advice at a station in each draw within 120 s of the session's first data frame, and every
  station that heard 3 fast tone frames reads a run under them, 3 dB over, inside 600–1400 Hz.
* **C11.** `20m-partial-band-clean-2300` at the same three variants: no advice, and no run under
  any station's frames.
* **C12.** The nightly's 42 scenarios at 2300 Hz at variant 1, one draw each: in the 35 without
  interference, no advice and no run under any station's frames; in the 7 with interference,
  every advice and every run under the frames names a band where the scenario puts a signal.
  Reported with how many stations heard 3 fast tone frames, and the highest band outside the
  500 Hz channel's that any of them read.
* **C13.** On the model, with no interference and seeds C9 did not use: ITU Good, Moderate,
  Poor, NVIS and flutter at −9, −3, +5 and +15 dB, each of the four fast kinds, 12 frames each:
  no mean over 3 frames in a row reads a run of 2 bands 3 dB over. The highest band outside
  1300–1700 Hz is reported.

Reported, with no verdict:

* A receive filter whose slope falls near the 500 Hz channel's band reads as a run on the
  channel's other side, at either threshold: on the model, `tools/bench_cut.py`'s 2300 Hz cuts
  (10 and 20 dB down at either edge, and Saturday's low-pass at 1600 Hz) at +10 dB on AWGN and
  ITU Moderate, the highest run under the frames. Whether advice there would be wrong depends on
  what a 500 Hz session carries on the slope, which this does not measure.
* The eight recordings of 2026-12-04 and 2026-12-07 at 3 dB: already looked at, so they show what
  the threshold does and decide nothing.

A miss is reported with its trace; the threshold is not tuned on these to pass.

### 9.2 Step 1c's results

**C10 passed.** Each draw advised at both stations, all from the readings every 30 s. Each called
station advised from the gaps, 49 to 70 s after its first data frame. Each caller advised from the
frames, where the gaps fall under 3 s once its session runs: draw 4207's on a run of +6.5 dB,
24 s after its first data frame; 5207's on +5.2 dB, 25 s after; 6207's on about +4 dB, 125 s after.
At 6 dB the last two would have waited about 420 and 150 s more, for the first reading of 6 dB.
All six stations heard 3 fast tone frames or more and read a run under them inside 700–1300 Hz,
at +3.3 to +6.9 dB.
Draw 6207's caller read its first 6 frames flat: the signal was not on under them.

**C11 passed.** The six clean stations heard 5 to 13 fast tone frames each and read every band
under them within 0.5 dB of the channel's. No run and no advice.

**C12 passed.** 42 of 42 scenarios passed, 126 stations. The six stations that heard 3 fast tone
frames are all on paths without interference, and every band they read was within 0.5 dB of the
channel's: no run. The one advice, at `40m-rtty-contest-2300`'s called station, named 1800–2000 Hz,
where the scenario puts an RTTY signal at 1900 Hz, and came from the gaps (its 500 Hz prediction
474 bit/s against 0 delivered). The nightly's paths still send their data at OFDM rungs, so the
frames' threshold decided nothing there.

**C13 passed.** 80 cases, 959 of 960 frames detected. No mean over 3 frames in a row read a run
at 3 dB; the highest band outside the channel's read +0.3 dB (ITU Good, +15 dB, rung 5). At +5 and
+15 dB on Poor, NVIS and flutter the 50 Hz kinds read their edges 0.2 to 1.1 dB under the middle.

The receive filters: no run at 3 or at 6 dB through any of `bench_cut.py`'s six 2300 Hz cuts, on
AWGN and Moderate at +10 dB, for any fast kind. The 10 and 20 dB cuts sit at the signal's edges
(360 and 2640 Hz), outside the tones, and read the outer bands 0 to 6 dB down. Saturday's 1600 Hz
low-pass reads the bands below the channel's at most +1 dB and those above it 5 to 9 dB down: its
slope takes about 1 dB from the reference. The reading reads a filter as the middle standing
highest, never as a run beside the channel.

The eight recordings at 3 dB: no advice and no run on the two 80 m recordings and on both of
14:38Z. Runs under the frames on three of the four from 14:46Z and 15:03Z: `KK4ODA-1`'s 14:46Z at
+4.4 to +5.2 dB, `KK4ODA-1`'s 15:03Z at 800–1300 Hz +3.8 dB, KG9NI's 15:03Z at +4.0 to +6.4 dB.
KG9NI's 14:46Z read one band, 1100–1200 Hz at +3 dB, and no run. `KK4ODA-1`'s 15:03Z advised from
the frames 45 s into the session, where the gaps had given it at 67 s; the other three advised when
they did before (53, 257 and 70 s).

The frames' threshold is 3 dB. On data not run before, clean paths read within 0.5 dB of flat
under the frames (6 clean harness stations, 6 nightly stations, 959 model frames, six receive
filters), and every station under the harness's signal read a run at +3.3 to +6.9 dB. It gave the
callers their advice, which the gaps could not, 24 to 125 s after their first data frame.

## 10. Added: advice that the path is too weak for the data (2026-12-11)

KG9NI called KK4ODA-1 on 80 m at 05:03Z on 2026-12-11 and heard it at -16 to -21 dB. RadioPost
Gateway's 52-byte reply went at rung 0 every 21 s, KG9NI decoded one data frame in thirteen, and
the reply was acknowledged 6 min 12 s after it was handed over. KG9NI's operator disconnected 11 s
later. Nothing on either screen had said the path was the trouble.

Now, once a session at either bandwidth, when the station's data has waited `weak_path::AFTER_S`
(60 s, three exchanges at rung 0) with nothing of it acknowledged and the other station's last
report says it hears this one under the floor's control threshold plus `weak_path::MARGIN_DB`
(3 dB), the station logs an **advice** line (*KG9NI hears this station at -21 dB, under the
-19.5 dB the slowest rung needs: 52 bytes have waited 60 s with nothing acknowledged, and may take
minutes more or not cross*) and publishes the `advice` event with `kind` `weak_path`
(`remote`, `dial_hz`, `heard_there_db`, `needs_db`, `waiting_s`, `bytes`). Nothing changes by
itself: that reply crossed in the end, and ending the session would have lost it. A program
decides what to show. `station/weak_path.rs`, tested by its own two tests.

### Amendment (2026-12-18)

`needs_db` and the sentence name the level the watch judges by, the floor's control threshold
plus `MARGIN_DB` (-16.5 dB), not the bare threshold: KG9NI at -18 dB had been told he was under
-19.5 dB (2026-12-17 20:50Z). The sentence says the level is what the slowest rung *needs to carry
data*.
