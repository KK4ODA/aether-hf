# ADR-0147: A station advises 500 Hz when interference covers part of the wide channel

**Status:** accepted for building, 2026-12-07 (the author: "yes"). Step 1 is built: the station
works the advice out, logs it and records it, and shows nothing more. On its criteria (§7) C1
passed, C2 passed on three recordings of four, C3 missed (with the field's pauses, 2 draws of 3
advised and 1 inside its 120 s) and C4 passed. Steps 2 and 3 wait for its evidence. No wire change, no configuration key, no schema bump.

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

