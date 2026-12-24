# Winlink Express on Appendix A's speed screen, 2026-12-22

0.3.0-beta.24 with Winlink Express 1.8.5.0 as the client passes A3's speed screen on all three
channels, five trials a point: each qualifies at two of its three points. WGN qualifies at +25
and +30 dB, MPG and MPP at +20 and +25 dB. All 45 trials delivered. The same morning
0.3.0-beta.22 had reached 27,650 B/min on WGN at +30 dB, where beta.24 reached 50,600.

## 0.3.0-beta.24, five trials a point

The trials ran unattended (*Running the trials unattended*, below) from 22:27Z on 2026-12-22 to
02:10Z, on the daemon built from `3885e263` (SHA-256 `4DA01098...7BEB53B32`, frozen in
`C:\Dev\AetherBench\arsfi-wle\auto\aetherd-beta24`). Each trial sent 120,000 B from KK4ODA
to WD5EMA within 600 s. Goodput is Section 3's: the cell's verified bytes over the sum of its
five times. A point qualifies when all five deliver and the goodput reaches the target.

| Channel | S:N | Target, B/min | Delivered | Goodput, B/min | Median | Range | Verdict |
|---|---|---|---|---|---|---|---|
| WGN | +20 | 44,000 | 5 of 5 | 38,560 | 38,764 | 38,055 to 38,811 | misses, -12 % |
| WGN | +25 | 44,000 | 5 of 5 | 47,312 | 47,702 | 45,853 to 48,091 | qualifies, +8 % |
| WGN | +30 | 44,000 | 5 of 5 | 49,100 | 50,559 | 44,992 to 50,615 | qualifies, +12 % |
| MPG | +20 | 23,650 | 5 of 5 | 26,860 | 27,171 | 25,283 to 28,556 | qualifies, +14 % |
| MPG | +25 | 31,350 | 5 of 5 | 34,907 | 34,774 | 32,753 to 37,894 | qualifies, +11 % |
| MPG | +30 | 41,250 | 5 of 5 | 39,956 | 40,593 | 38,133 to 41,190 | misses, -3 % |
| MPP | +20 | 24,200 | 5 of 5 | 24,568 | 25,536 | 20,541 to 27,457 | qualifies, +2 % |
| MPP | +25 | 26,400 | 5 of 5 | 31,707 | 31,380 | 30,900 to 33,105 | qualifies, +20 % |
| MPP | +30 | 37,400 | 5 of 5 | 36,859 | 37,643 | 34,462 to 38,316 | misses, -1 % |

- Every attachment arrived whole, its SHA-256 the payload's. No trial was retried: there were no
  automation faults.
- No trial clipped at either station, overlapped on the air or collided.
- MPP +20 qualifies by 368 B/min; its slowest trial (350.5 s, 20,541 B/min) costs it most of
  the margin. MPP +30 misses by 541 B/min though three of its five trials beat the target alone.
- WGN +20 misses in every trial, by 12 to 14 %.
- Four trials ran more than A2's 1 dB above the set point in the data's direction, because one
  realisation of MPG differs from the long-run mean: MPG +20 trials 1 and 2 (21.50 and 21.22 dB) and
  MPG +25 trials 2 and 5 (26.55 and 26.28 dB). Without them the other three trials of each point
  give 26,188 and 34,059 B/min, still over their targets.

`wle/path-a-24/results.csv` has every trial: seed, times, S:N both ways, clipping, overlap and
the attachment's SHA-256. Each trial's scenario and channel report are in
`wle/path-a-24/<point>-<trial>-<attempt>`; the logs and recordings stay on HAM-MiniPC in
`bench\arsfi\runs\wle-auto\path-a`.

## 0.3.0-beta.24, one trial a point by hand

120,000 B from KK4ODA to WD5EMA. Time runs from Winlink Express's `CONNECT` to the message in the
receiver's folder. The set-up is the one under *Set-up*, below, with the daemons built from
`3885e263` and the noise set for each point (`wle/drive.py NAME MODE SNR`).

| Channel | S:N | Target, B/min | Time | B/min | Against the target |
|---|---|---|---|---|---|
| WGN | +20 | 44,000 | 185.4 s | 38,830 | misses, -12 % |
| WGN | +25 | 44,000 | 157.0 s | 45,870 | meets, +4 % |
| WGN | +30 | 44,000 | 142.4 s | 50,600 | meets, +15 % |
| MPG | +20 | 23,650 | 266.5 s | 27,015 | meets, +14 % |
| MPG | +25 | 31,350 | 205.2 s | 35,080 | meets, +12 % |
| MPG | +30 | 41,250 | 186.3 s | 38,650 | misses, -6 % |
| MPP | +20 | 24,200 | 256.4 s | 28,080 | meets, +16 % |
| MPP | +25 | 26,400 | 232.4 s | 30,980 | meets, +17 % |
| MPP | +30 | 37,400 | 197.1 s | 36,530 | misses, -2 % |

What the channel and the link did:

| Point | S:N measured, data's way | The other way | Data rungs | Blocks | Sent again |
|---|---|---|---|---|---|
| WGN +20 | 20.32 dB | 19.77 dB | 21 to 23 | 131 | 4 |
| WGN +25 | 25.39 dB | 24.76 dB | 20 to 25 | 110 | 1 |
| WGN +30 | 30.41 dB | 29.75 dB | 23 to 25 | 101 | 0 |
| MPG +20 | 20.41 dB | 19.73 dB | 20 to 21 | 162 | 37 |
| MPG +25 | 25.88 dB | 23.92 dB | 21 to 22 | 147 | 2 |
| MPG +30 | 29.88 dB | 28.95 dB | 22 to 23 | 123 | 10 |
| MPP +20 | 20.29 dB | 20.53 dB | 20 to 21 | 165 | 23 |
| MPP +25 | 25.38 dB | 24.94 dB | 20 to 23 | 137 | 33 |
| MPP +30 | 30.22 dB | 29.58 dB | 21 to 23 | 133 | 8 |

The rungs are the bulk of each session's; most opened with one to three frames lower down.

- Every attachment arrived whole, its SHA-256 the file's.
- No trial clipped at either station, overlapped on the air, or lost captured audio.
- The acceptance came 8.2 s after `CONNECT` in every trial, and Winlink Express wrote its message
  17 to 21 s after `CONNECT`. The sender's program sent `DISCONNECT` 6.6 to 6.9 s after delivery,
  and both stations' Morse identifiers went last.
- The median point ran 5 % under the scenario harness's for the same build
  (`link_speed.py`; +7 % to -10 % a point). MPG +30 and MPP +30 passed there by 4 % and 1 %, and
  miss here.
- The S:N sits within 1 dB of the set point in the data's direction. The return direction of MPG
  +25 and MPG +30 is 1.08 and 1.05 dB under it: it is measured over a few seconds of short answers,
  so one fade moves it.

Departures from Appendix A: one trial a point and not five, one direction only, and a call placed by
hand. A tenth call (`mpp30-24-1`) went out with an empty outbox, closed after 14 s with nothing
to send, and is not counted; `mpp30-24-2` is that point.

Each trial's scenario, channel report, ports and arrival record are in `wle/<point>-24-<n>`;
`wle/figures.py` reads the figures out of a whole run folder, logs and recordings included. Those
folders are on HAM-MiniPC in `C:\Dev\AetherBench\arsfi-wle\runs24\wle`.

## Running the trials unattended

`wle/batch.py` runs the trials with nobody at the PC. It drives the two scratch copies of Winlink
Express through window messages and Windows' accessibility interface, not the mouse, so no window
has to be in front. It starts the daemons and the channel through `wle/drive.py` as before.

The full screen, in Windows PowerShell:

```powershell
Start-Process -WindowStyle Minimized -WorkingDirectory C:\Dev\aether-hf python -ArgumentList '-m','uv','run','python','bench/arsfi/wle/batch.py','run','A','--batch','path-a'
```

```powershell
Start-Process -WindowStyle Minimized -WorkingDirectory C:\Dev\aether-hf python -ArgumentList '-m','uv','run','python','bench/arsfi/wle/batch.py','run','B','--batch','path-b'
```

`Start-Process` gives the batch a window of its own, so closing the terminal does not stop it. Run
one batch at a time: both use the same two copies and the same ports.

- **Path A**: WGN, MPG and MPP at +20, +25 and +30 dB, 120,000 B, five trials a point, 600 s a
  trial. 45 trials.
- **Path B**: MPG and MPP at 0 dB, 32,000 B, twenty trials each, 2,400 s a trial. 40 trials.
- `run WGN+30,MPG+20 --trials 3` runs chosen points.

A trial takes its transfer plus about 90 s: in the two WGN +30 trials below, 227 and 238 s from
start to row for transfers of 142 s. Most of the rest is starting the two copies (each waits 20 s
for an update prompt) and the closing identifiers. Path A should take about 3.7 hours at the
transfer times of the beta.24 table. Path B's length depends on the 0 dB transfers; at the
target's 1,500 B/min it is about 17 hours.

Tested on HAM-MiniPC on 2026-12-22 with the live gateway stopped: two WGN +30 trials in a row,
unattended, delivered in 142.3 and 142.4 s (50,585 and 50,566 B/min), SHA-256 matching, S:N
30.42 and 30.41 dB the data's way, no clipping, overlap or collision. The hand run gave 142.4 s.
A trial whose sender's outbox was empty stopped before any program started, twice (the retry),
and was recorded `automation`. Not tested: Path B at 0 dB, a whole batch, a batch resumed after
an interruption on real trials, and the screen locked.

### What a trial does

1. Checks that no scratch copy is running that the batch did not start, and that the live
   gateway (Aether HF, RadioPost Gateway) is not running. Either stops the batch.
2. Puts both copies back from their templates with `robocopy /MIR`, logs left in place. Checks
   that the sender's outbox holds exactly one message with an attachment of the point's size and
   that the receiver's is empty. An empty outbox stops the trial here, before any call.
3. Writes a fresh attachment, drawn from the trial's seed, into the outbox message, keeping the
   file's size and every other byte.
4. Starts `drive.py` with the trial's seed and waits for `ports.json`.
5. Starts both copies, answers an update prompt with **Remind Me Later**, checks the window says
   1.8.5.0, opens each **Vara HF P2P** session and waits for **Start** to be available and for the
   copy's VARA log to show its `MYCALL` and `LISTEN ON`.
6. Sets the sender's remote callsign and bandwidth, presses **Start**, and waits for
   `CONNECT KK4ODA WD5EMA` in its VARA log.
7. Watches the receiver's `Messages` folder until the point's limit after the `CONNECT`, and
   checks the attachment's SHA-256 against the one written.
8. Waits for both daemons' `identified:` lines, checks both copies still show 1.8.5.0 and made no
   update, closes them as a person would, and stops the daemons.

Every wait has a limit.

### Outcomes

| Outcome | Meaning | Counted | Run again |
|---|---|---|---|
| `delivered` | the whole attachment within the limit | yes | no |
| `late` | the whole attachment, after the limit | yes, as a failure | no |
| `corrupt` | a message arrived with another SHA-256 | yes, as a failure | no |
| `failed` | the call went out and no message came in time | yes, as a failure | no |
| `automation` | the script or a program did not do its part | no | once |

Anything that breaks before the `CONNECT` is the automation's: no window, a dialog the script did
not expect, a wrong version, an empty outbox, daemons that did not start. After the `CONNECT`, a
missing message is the modem's. A fault after delivery does not undo it.

### Files

Under `bench/arsfi/runs/wle-auto/<batch>/` (git-ignored):

- `results.csv`: one row a trial and attempt. The point, trial, attempt and seed; the sender
  (A3 alternates it: KK4ODA on odd trials, WD5EMA on even ones; batches before 2026-12-24 always
  sent from KK4ODA); the `CONNECT`
  and arrival times; seconds; B/min; the SHA-256 and its verdict; the S:N each way; the
  acquisition time (`CONNECT` to the session up at the caller); each station's disconnect
  reason in the daemon's words; the teardown (`clean` when both sessions ended by a disconnect,
  both closing identifiers went out and both stations were idle, otherwise what was missing);
  clipping, buffer underruns (`starved_*`, samples the sound side played as silence) and capture
  lost (`capture_lost_ms_*`) at each station; radiated overlap; collisions; the outcome and
  reason; the run folder. Section 3 asks for acquisition, disconnect reason and teardown to be
  recorded apart from delivery, and A2 for clipping and underruns to be checked.
- `progress.txt`: one line, rewritten before each trial.
- `batch.log`: every step with its time.
- One folder a trial (`WGN+30-1-1`) with the daemons' logs and recordings, the channel report,
  `drive.out` and the copies' VARA logs.

A batch started again with the same `--batch` skips finished trials and continues. A stop file
(`--stop-file PATH`) ends a batch after the trial during which it appears.

### The copies and their templates

The templates are in `C:\Dev\AetherBench\arsfi-wle\auto\templates`: `a-120000` and `a-32000`
(KK4ODA, one Peer-to-Peer message to WD5EMA with a random `.dat` attachment), `a-base` (KK4ODA,
empty outbox) and `b` (WD5EMA), and for the trials WD5EMA sends, `b-120000` and `b-32000`
(`batch.py compose SIZE --sender b`, one message to KK4ODA). `batch.py compose SIZE` makes `a-SIZE` again from `a-base`
through the program's own message form. `batch.py check-ui` starts both copies against a
stand-in host port (`wle/standin.py`, no daemon, no audio) and places a call, to check the window
side alone. `--copy-a`, `--copy-b`, `--templates`, `--ports` and `--calls` let a second pair run
beside the first, on other ports set in that pair's ini files.

Each copy's `RMS Express.ini` holds `Enable Autoupdate=False` under `[Main]`. Without it, on
2026-12-22 both copies updated themselves to 1.8.6.0 at a start, with no prompt, after answering
**Remind Me Later** once. The batch refuses a copy whose ini lacks the key, and restores the
program files from the template before every trial.

`wle/ui.ps1` and `wle/ui.py` are the window side, `wle/wle.py` drives one copy, `wle/wlbox.py`
reads and sets the mailbox files, and `wle/trials.py` holds the points, outcomes, CSV and resume.
None of them print a header, an ini section or a mailbox's text.

## 0.3.0-beta.22, WGN at +30 dB

0.3.0-beta.22 with Winlink Express 1.8.5.0 as the client delivered 120,000 B within 10 minutes
in both directions on WGN at +30 dB, at 27,650 and 27,120 B/min. That is 63 % of A3's WGN target
of 44,000 B/min, so the point does not qualify. Every data frame went at rung 19 (QAM64 5/6) and
decoded at its first copy: the link ran at its top rate all session and lost nothing. What
stands between this and the target is the waveform's top rate, as the gap analysis found.

These were two trials, not the screen's five a point. They check one thing BASELINE.md could not:
whether ARSFI's named client paces itself on `BUFFER` the way Pat does. It does not.

### Set-up

- Two scratch copies of Winlink Express 1.8.5.0 (`C:\Dev\AetherBench\arsfi-wle\rmsx-a` as KK4ODA,
  `rmsx-b` as WD5EMA, copied from the 2026-10-07 P2P bench), each on its daemon's VARA HF host port
  in Vara HF P2P, bandwidth 2300, the VARA program a no-op stub with auto-launch off. Driven by hand.
- Two `aetherd` from `ab65b60` (0.3.0-beta.22), started by `wle/drive.py` through the scenario
  harness: the `ionos` path each way at WGN, the noise set for +30 dB against the OFDM frames from
  `calibration.json`, `realtime = true` (Winlink Express's timers are wall-clock), compression off,
  the host trace on.
- One message per trial, Send as *Peer-to-Peer Message*, with one 120,000-byte random attachment
  (`.dat`: Winlink refuses `.bin`). `wle/watch.py` watched the receiver's `Messages` folder and
  checked the attachment's SHA-256 against the file sent.
- Time runs from Winlink Express's `CONNECT` in the caller's host trace to the message file in the
  receiver's folder.

The runs' scenario, channel report, ports and arrival record are in `wle/a_to_b` and `wle/b_to_a`.
They were taken with an earlier `drive.py` that wrote to `C:\Dev\AetherBench\arsfi-wle` and chose
its ports at random; the copy here writes under `runs/wle` and pins the ports.

### Results

| | a to b | b to a |
|---|---|---|
| `CONNECT` | 15:10:00.3Z | 15:21:01.9Z |
| Message in the receiver's folder | 15:14:20.8Z | 15:25:27.4Z |
| Elapsed | 260.4 s | 265.5 s |
| Attachment | 120,000 B, SHA-256 matches | 120,000 B, SHA-256 matches |
| Rate | 27,650 B/min | 27,120 B/min |
| S:N measured, the data's direction | 30.23 dB over 200.9 s of signal | 29.95 dB over 195.8 s |
| S:N measured, the other way | 29.83 dB over 19.0 s | 31.68 dB over 26.5 s |
| Receiving modem's reading (`SN`) | median 27 dB (16 to 29) | median 27 dB (20 to 29) |
| Data frames sent, at rung 19 | 167 of 169, all first copies | 163 of 170, all first copies |
| How it ended | KK4ODA's program sent `DISCONNECT` 7 s after delivery | WD5EMA's program sent `DISCONNECT` 6 s after delivery |

No clipping and no overlap on the air in either trial. In the second trial KK4ODA placed the call
again (its session window still held WD5EMA), so WD5EMA's message crossed as the called station's
outbox, 19.4 s after the call. Timed from WD5EMA's write of it (15:21:21.3Z) it took 246.1 s.

### Winlink Express and `BUFFER`

Winlink Express does not pace itself on `BUFFER`, calling or called. Each sender wrote its whole
B2F block in one go (`BUFFER 121419`, `BUFFER 121424`) and then only read the count fall, about
4,374 B a step, to 0. It wrote nothing more until `FQ`. So the interface fault BASELINE.md found
with Pat does not touch ARSFI's own client, and the link carried 4.8 times Pat's 5,701 B/min on the
same path.

### What it leaves

At rung 19 the link carried 3,690 bit/s of attachment on a path that lost no frame. A3's WGN
target is 5,867 bit/s. The top rung's own rate is under that before any turnaround or header, so
no change to the link's timing passes this point. The speed screen needed a faster top of the
2300 Hz ladder, which ADR-0164 and ADR-0165 are.
