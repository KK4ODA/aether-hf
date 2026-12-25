# Aether HF 0.3.0-beta.26: the screening record for ARSFI

Aether HF 0.3.0-beta.26 passes Appendix A's speed screen on WGN, MPG and MPP, passes its weak
screen on MPG and MPP, and completes Section 4's interruption sessions with no message lost,
doubled or cut short. Every trial below ran on one frozen build, with Winlink Express as the client
at both ends and the IONOS firmware as the channel. This page is the draft of the record; the
files behind every number are in [`record-beta26/`](record-beta26/).

## The build

- Aether HF 0.3.0-beta.26, the published Windows daemon
  (`aetherd-0.3.0-beta.26-x86_64-pc-windows-msvc.zip` from the release page). `aetherd.exe`
  SHA-256 `70dc396724d08ce352e2b89d9638590556b949816f061063dd559ddec0f847f8`. The run script
  (`wle/submission.ps1`) refused to start on any other file.
- No change to the build, its settings or the method was made inside the record. The order and
  the rules were fixed on 2026-12-24 before the first trial.

## The bench

- **Clients.** Two scratch copies of Winlink Express 1.8.5.0, KK4ODA and WD5EMA, each on its own
  daemon's VARA HF host port, session type *Vara HF Winlink* (P2P for Appendix A, through the
  gateway for Section 4), 2300 Hz. Each copy is put back from a template before every trial.
  `wle/batch.py` drives them through window messages and Windows' accessibility interface; nobody
  touched them during the record.
- **Gateway (Section 4).** A scratch RMS Relay 3.3.5.0 in radio-only mode and a scratch RMS
  Trimode 1.4.4.0 as KK4ODA-10, each blocked from the Internet by a Windows firewall rule, with
  Trimode's radio set to none and no PTT. The live gateway was stopped for every run.
- **Modem.** Two `aetherd` daemons, one a station, started fresh for every trial.
- **Channel.** The IONOS firmware's own code (Ion HF's port, `ion_dsp::ionos`, Apache-2.0, at
  commit `f063c1b`), run in software by `ionos-stream` at its 44.1 kHz with its 3 kHz setting,
  each direction apart, with a fresh seed each way per trial. The audio is resampled to and from
  the daemons' 48 kHz. Profiles WGN, MPG (two paths 0.5 ms apart, 0.1 Hz) and MPP (2 ms, 1 Hz) as
  the firmware defines them. The firmware's own tests passed (`ionos-selfcheck.log`, 7 of 7).
- **S:N.** Mean-square signal over mean-square noise in 300 to 3300 Hz (an eighth-order
  Butterworth band-pass), each direction measured apart, as A2 asks. The noise is calibrated as
  A2 says: the signal's mean square measured at each receive input with the noise off, over active
  transmit audio and the fading's mean power (`calibration.json`; `weak/RESULTS.md`, *The noise
  set as A2 calibrates it*), then held fixed for the trial. Each trial also records the S:N its
  own audio gave under that fixed noise.
- **Timing.** A trial's time runs from Winlink Express's `CONNECT` to the message whole in the
  receiver's folder, in seconds of the channel's air. Goodput is Section 3's: a cell's verified
  attachment bytes over the sum of its trials' minutes, a failed trial counting no bytes and its
  whole deadline. Each attachment's SHA-256 is checked against the file it was sent from.
- **Sender.** Appendix A3 asks for the sender to alternate; trials alternate KK4ODA and WD5EMA.

## Appendix A: the speed screen

120,000 B within 600 s, five trials a point, 2026-12-24 04:06Z to 07:57Z. A point qualifies when
all five deliver and the goodput reaches A3's target; a channel passes at two of its three points.

| Channel | S:N | Target, B/min | Delivered | Goodput, B/min | Median | Range | Point |
|---|---|---|---|---|---|---|---|
| WGN | +20 | 44,000 | 5 of 5 | 38,631 | 38,761 | 38,069 to 38,893 | misses |
| WGN | +25 | 44,000 | 5 of 5 | 46,231 | 46,616 | 43,941 to 47,546 | qualifies |
| WGN | +30 | 44,000 | 5 of 5 | 49,532 | 49,262 | 48,089 to 50,601 | qualifies |
| MPG | +20 | 23,650 | 5 of 5 | 26,134 | 27,280 | 23,363 to 29,025 | qualifies |
| MPG | +25 | 31,350 | 5 of 5 | 34,519 | 34,768 | 31,359 to 37,655 | qualifies |
| MPG | +30 | 41,250 | 5 of 5 | 40,018 | 39,218 | 38,888 to 42,446 | misses |
| MPP | +20 | 24,200 | 5 of 5 | 26,125 | 26,282 | 25,635 to 26,497 | qualifies |
| MPP | +25 | 26,400 | 5 of 5 | 31,430 | 31,520 | 30,424 to 32,804 | qualifies |
| MPP | +30 | 37,400 | 5 of 5 | 35,173 | 34,539 | 33,887 to 38,510 | misses |

**WGN, MPG and MPP each pass at two of three points.** All 45 trials delivered at the first
attempt, every attachment matching its SHA-256. No trial clipped at either station, overlapped on
the air, collided or lost captured audio. The acceptance came 8.2 to 8.7 s after `CONNECT`.

## Appendix A: the weak screen

32,000 B within 2,400 s at 0 dB, 2026-12-24 07:57Z to 22:22Z. The standard asks for five trials a
channel and at least four delivered with 1,500 B/min; the record ran twenty. On the first five,
the screen itself, MPG delivered 5 of 5 at 1,621 B/min and MPP 5 of 5 at 1,753 B/min: both pass.
All twenty:

| Channel | Delivered | Goodput, B/min | Median | Range | Verdict |
|---|---|---|---|---|---|
| MPG | 20 of 20 | 1,689 | 1,784 | 1,229 to 2,360 | passes |
| MPP | 20 of 20 | 1,582 | 1,562 | 1,280 to 1,923 | passes |
| WGN (recorded, not scored) | 5 of 5 | 4,068 | 4,067 | 4,042 to 4,098 | |

Every attachment matched its SHA-256, at the first attempt; no clipping, overlap or collision.
The acceptance took 8.2 to 44.6 s.

## Section 4: interruptions

Winlink Express sends and collects mail through the scratch Trimode gateway on MPG at +20 dB, one
message of 50,000 B a direction, from 2026-12-25 01:52Z to 18:51Z. Five counted sessions a kind.
The interruption falls at T5 = 51.6 s after the call while sending and T6 = 94.4 s while receiving
(0.40 of the median call-to-FQ time of kinds 1 and 2, 129 and 236 s). A cut silences the channel both
ways for 120 s; a kill ends the program by its process. After either, the client calls again for up
to 20 minutes. A session fails only if a message is partial, doubled, or marked sent and not held;
a message still waiting whole is "not delivered, no loss". Only a bench fault before the call makes
a session invalid, and an invalid session was run again under a new name.

| Kind | What happens | Delivered | Call to FQ, s |
|---|---|---|---|
| 1 | Send, WD5EMA to KK4ODA | 5 of 5 | 128, 169, 139, 125, 129 |
| 2 | Receive, KK4ODA collects two | 5 of 5 | 244, 232, 244, 226, 236 |
| 3 | Both ways | 5 of 5 | 245, 278, 228, 274, 228 |
| 5 | Channel cut while sending | 5 of 5 | 321, 397, 340, 335, 343 |
| 6 | Channel cut while receiving | 5 of 5 | 368, 288, 402, 396, 375 |
| 7 | Winlink Express killed while sending | 3 of 5 | 173, not delivered, 181, 176, not delivered |
| 8 | Trimode killed while receiving | 5 of 5 | 493, 521, 497, 422, 503 |
| 4 | Graceful end, judged on every session | 36 of 36 | |

**No session failed.** 33 of the 35 counted sessions delivered. In the two that did not, k7-2 and
k7-5, each message stayed whole in WD5EMA's Outbox, held 0 times at the gateway and not marked
sent. Every delivered message is held exactly once, its attachment's SHA-256 matching the file it
was sent from (38 copies checked, none differs). Both stations' closing identifiers went out and
both ends closed cleanly in all 36 valid sessions.

The count is taken from the files, not from a ledger (`wle/section4_recount.py`, output in
`record-beta26/section4-recount.txt`): each sent message's id counted in the Relay store and its
attachment hashed, each collected message's id counted in the Inbox when the session was judged.

### k7-2 and k7-5

In both sessions the modem did what the standard asks: nothing was lost, doubled or marked sent,
and the message waited whole in the Outbox for the next call. What stopped the mail was the test
driver. After the kill, the client's daemon closed the open session as a Disconnect does, sending
what it could for 60 s; it ended 69 s (k7-2) and 73 s (k7-5) after the kill, by the client's own
disconnect, not a link timeout. The restarted Winlink Express attached meanwhile and, seeing the
channel busy with that closing, let its own Busy Channel dialog cancel the call. The driver then
waited for a disconnect that a cancelled call never brings, and did not call again, as an operator
would have, until the 20-minute limit. The driver was fixed after kind 7 (a recall that has not
connected within 120 s calls again, commit `a0df1ea5`). Both rows stay in the count as recorded.
One added kill-client session run after the fix, k7-x1, delivered in 194 s, as k7-1, k7-3 and k7-4
did on their second call. It is an addition, not a substitute.

## Where this record differs from ARSFI's own run

These are differences in the bench, not in the modem, stated so that ARSFI's own run can be
compared item by item. The first two are settled by ARSFI: its own test on its hardware IONOS SIM,
and an agreed S:N calibration at 0 dB. The others are bench steps that cannot move a figure.

- **The channel runs in software**, through two resamplers (48 to 44.1 kHz and back), not in an
  IONOS SIM box between two sound cards. The firmware's code is the same. ARSFI's own test on its
  hardware IONOS SIM settles this difference.
- **The weak screen's trial S:N reads above 0 dB in the data's direction** (MPG 0.52 to 4.42 dB,
  MPP 0.54 to 3.85 dB), because at 0 dB the link falls back to its tone frames, which carry 5.5 dB
  more than its OFDM frames under the same fixed noise. The noise itself was set as A2 calibrates
  it, against the measured mean square of the modem's transmit audio with the noise off (within
  0.5 dB of the OFDM frames' level on both channels and both directions). The calibration is
  stated in full so that it can be agreed with ARSFI.
- **Twenty weak trials a channel**, not five. All twenty delivered on both channels.
- **Bench steps during Section 4** (each in `record-beta26/section4-notes.md`, with its time):
  - Winlink Express's registration reminder opened at k2-4 before the call. Its three tries are
    invalid. The copies' check dates were then copied into the templates, as before the speed and
    weak screens (`record-beta26/template-note-sub26c.txt`).
  - From 13:57Z the scratch Trimode refused WD5EMA over its daily connect-time limit (120 minutes)
    before any message moved. Three uncounted seed sends were refused, their messages whole in
    the Outbox, and k6-3's three tries had nothing to receive and are invalid. The limit was raised
    to 1,440 minutes at 14:31Z and restored after the run.
  - One automation fault before the call (an empty session window) made k3-1-a1 invalid.
  - The recall fix above, after kind 7.
- **Two earlier attempts at the record** (sub26 and sub26b, 2026-12-24) stopped at the registration
  reminder before their first scored trial and score nothing.

## Files

| File | What it holds |
|---|---|
| `record-beta26/check.csv` | The two unscored check trials before the record |
| `record-beta26/speed.csv` | The 45 speed trials: seed, times, S:N both ways, SHA-256, teardown |
| `record-beta26/weak.csv` | The 40 weak trials |
| `record-beta26/wgn0.csv` | The five WGN trials at 0 dB |
| `record-beta26/section4.csv` | Every Section 4 session, counted, seed and invalid |
| `record-beta26/section4-recount.txt` | The recount from the files |
| `record-beta26/section4-notes.md` | Section 4's bench steps and findings, with times |
| `wle/verdict.py`, `wle/section4_recount.py` | The scoring |

The trials' logs, recordings and channel reports stay on HAM-MiniPC under
`bench\arsfi\runs\wle-auto\sub26c-*` and `bench\arsfi\runs\wle-s4\`.

## Not covered here

The rest of what the standard asks for (the build and its files, the settings, the host resources,
the gateway behaviour, the sysop's page, occupied bandwidth, the claimed path and the limitations)
is in [`docs/arsfi/`](../../docs/arsfi/README.md).
