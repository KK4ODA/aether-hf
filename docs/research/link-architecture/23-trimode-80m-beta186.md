# A Winlink check-in through the scanning Trimode gateway on 80 m (2026-12-01)

One session, 22:25:49–22:27:35Z (local 17:25–17:27), beta.186 at both ends: Winlink Express at the
mobile, as `WD5EMA`, checks in through RMS Trimode at home, `KK4ODA-1`, on 80 m at 2300 Hz. No
mail went either way. The session took 105 s. While data moved, the stations kept within 0.6–0.8 s
of each other. Two exchanges were lost to Aether's timing, an exchange's worth of time to one lost
tone frame, and 30.3 s to Trimode not hanging up after its `FQ`. The disconnect itself ran as
ADR-0075 has it. The author asked about the fluidity of the exchange (§2 to §5) and whether
anything was wrong in the disconnect (§6). §7 says what the author decided and what was built,
and §8 how it fared on the harness.

* **Who**:
  * **The mobile**: Aether's own callsign `KK4ODA-2`, the TS-480, the 22-core laptop. Winlink
    Express 1.8.6.0 as `WD5EMA` on the host port, keying the radio on `PTT ON`.
  * **Home**: `KK4ODA-1`, the FTDX10, the 4-core mini PC. RMS Trimode 1.4.4.2 on the host port,
    keying the radio on `PTT ON` and scanning (it turned `LISTEN` on and off 28 times in the minute
    before the call; *Scans channels* on). Aether identifies in Morse at both stations.
* **The files**, none committed: the debug zips `20261201-222825Z KK4ODA-1` and
  `20261201-222828Z KK4ODA-2`, each one station's side of the session with audio, its log (home's
  with the host trace) and the diagnostic bundle, fetched through temporary copies. Two videos from
  the author's phone of the mobile's screen, with the TS-480's speaker in the background: 80.5 s
  from 22:25:39Z and 43.2 s from 22:27:13Z. Winlink Express's session log is legible in them.
* **Read with** `tools/two_sides.py --from-loops`, the two sidecars' frames merged on one clock,
  the logs, the video frames and the speaker's audio.
* **The clocks**: the two laptops agree within 3 ms (the loops' offset, −3.9675 s between the
  recordings' clocks, against their start stamps). The phone runs 0.3–0.45 s behind them, by the
  TS-480's speaker going silent while the mobile transmits.
* **Not in hand**: Trimode's own logs for the session. §6.1 says what they would settle.

## 1. The session, phase by phase

| What | UTC | s |
|---|---|---|
| The call (one both-ways try, heard at home at +1.0 dB) and the acceptance on the floor | 22:25:49.8–22:26:00.5 | 10.7 |
| The mobile's first header; home's answer asks for two tone frames of room | 22:26:00.8–22:26:06.6 | 5.8 |
| Trimode's welcome, 225 bytes in two tone frames at rung 5; one lost and sent again | 22:26:06.6–22:26:31.8 | 25.2 |
| Winlink Express's reply (90 bytes) in two transmissions, then Trimode's `FQ` | 22:26:31.8–22:26:50.4 | 18.6 |
| Idle: nobody hangs up | 22:26:50.4–22:27:20.7 | 30.3 |
| The disconnect and both identifiers | 22:27:20.7–22:27:35.2 | 14.5 |

Winlink Express's log, read off the second video: *Winlink Vara Connection to KK4ODA-1 @
2026/12/01 22:26:01 USB Dial: 3590.000*, *Signal bandwidth 2300 Hz*, Trimode's welcome, its own
reply lines ending `FF`, then `FQ`; *End of session with KK4ODA-1 at 2026/12/01 22:26:50*;
*Disconnecting*; *Disconnected from Winlink RMS: KK4ODA-1 @ 2026/12/01 22:27:35*, *Session: 1.6 min
… Average SNR: −5.3 dB*.

The path was lopsided. The mobile read home's control frames at −2.9 to −9.6 dB (the acceptance at
−6.7) and home's data at −8.4 to −4.9. Home read the mobile's headers at −0.2 to +4.1 dB. So every
transmission of home's went on the floor (a 3.2 s control frame, 5.36 s a data frame), and the
mobile's went in ordinary frames (a 0.43 s header, 1.05 s a data frame).

## 2. Timing on the air

`two_sides.py`: no overlap; the least clear air between the stations 0.608 s; home's seven
answers 82–102 ms after their slots' starts, at least 248 ms inside their limits; loop latency
59 ms each way; handover delays 70–82 ms. Every frame either station decoded, it decoded at its
first copy but one (§5). Home's keyed-audio watch and capture said nothing; one 38 ms and two
18–48 ms capture skips at home came before the call.

## 3. A reply written in two pieces cost an exchange

The mobile was handed the last of the welcome at 22:26:31.78. Winlink Express wrote its reply in
two pieces: 57 bytes (`;FW: WD5EMA`, `[RMS Express-1.8.6.0-B2FHM$]`, `;PR: 43404718`) at 32.016 and
33 bytes (`; KK4ODA-1 DE WD5EMA (EM73WT)`, `FF`) at 32.083. The mobile, the master, was holding its
next transmission for the reply (ADR-0135 §2.1), and the first write ended the hold: it keyed at
32.026 with a header and one data frame (rung 9, 57 bytes). The header gave home's answer a frame of
room on the floor for its program's reply. Home's answer (35.06–38.26) carried only the
acknowledgement, because Trimode had nothing to answer yet. `FF` went in the mobile's next
transmission (38.62–40.39, rung 7), reached Trimode at 40.50, and Trimode wrote `FQ` 0.27 s later,
at 40.77. `FQ` went in home's next answer (41.67–50.23: a floor control frame and a tone-24 frame)
and reached Winlink Express at 50.37.

Had both pieces gone at 32.0, `FF` would have reached Trimode at about 33.9 and its `FQ`, written
0.27 s later, would have been in time for the answer at 35.06. It would have reached the mobile at
about 22:26:43.7, 6.7 s sooner.

**Classification:** Aether's (the hold's rule), not the program's: Winlink Express wrote its whole
reply within 0.31 s of the welcome, inside the 0.35 s the hold allows. **Built:** ADR-0135 §6.

## 4. The welcome waited an exchange for its room

Trimode was told `CONNECTED` at 22:25:57.02, when the acceptance keyed (ADR-0103), and wrote its
welcome at 57.21–58.38, 3.3 s before the mobile read the acceptance. So home had data before the
mobile's first header. That header (22:26:00.78) granted two frames of room counted in ordinary
frames, the rule until the slave has said what it has: 2.1 s. Home's rate controller, seeded from
the reading the header reported (−7 dB), put the welcome in two tone frames at rung 5, 10.7 s.
They did not fit, so home answered (02.28–05.48) with only a request for two tone frames, and the
welcome went after the next header, at 22:26:07.34. That was an exchange, 5.8 s.

A called station almost always speaks first. Every session whose called station sends tone frames
pays this exchange, and on a lopsided path like this one that is every session.

**Classification:** Aether's (the first grant's rule). **Built:** ADR-0144.

## 5. One of the welcome's two frames was lost

Home sent the welcome in two tone100-153 frames (rung 5). The mobile read the first at −8.4 dB and
lost it, and decoded the second at −5.5 dB. The first went again alone after the next header and
decoded at −4.9 dB. Rung 5 needs −4.3 dB on Moderate fading and −4.1 on Poor. The copy cost a floor
control frame, a tone frame and an exchange, about 10 s.

**Classification:** the path, and evidence for the rate controller's review, which waits for the
air (CLAUDE.md, 2026-11-17). Rung 4 would have taken three frames for the welcome; nothing here
says it would have been faster. No change.

## 6. The end

### 6.1 Nobody hung up for 30.3 s after `FQ`

Trimode wrote `FQ` at 22:26:40.77 and Aether said `BUFFER 3`, then `BUFFER 0` at about 22:26:51.7,
when the mobile's header acknowledged it. Trimode sent no `DISCONNECT`. Winlink Express logged
*End of session* at 22:26:50, on reading `FQ`, and *Disconnecting* 30 s later: the video shows the
line absent at 22:27:19 and present at 22:27:21 by the phone's clock, and the mobile's Aether
logged the `DISCONNECT` at 22:27:20.699. Meanwhile the mobile kept the link with headers every 5 to
10 s: open windows at 22:26:50.94 and 56.63, one at 22:27:06.31 that home did not hear, a keepalive
at 22:27:11.54 that home answered (22:27:13.01–16.21), and another open window at 22:27:16.57.

This is the standoff of 2026-11-07, unchanged: Trimode does not hang up after its `FQ` with Aether,
and Winlink Express waits 30 s for it and then forces it. On the bench of 2026-11-07 Trimode logged
*Starting Vara disconnect on confirmed sent* and *Finished* in the second it wrote `FQ`, and a later
`BUFFER 0` changed nothing. Trimode's own logs for this session would say whether it did the same.

**Classification:** Trimode's with Aether, cause not known. No change.

### 6.2 The disconnect itself

* 22:27:20.70: Winlink Express says `DISCONNECT` to the mobile's Aether.
* 22:27:22.25–22.95: the mobile's DISC, sent once the slot its last header had granted home was
  over (1.5 s).
* 22:27:23.45–31.04: home keyed: its DISC_ACK on the floor (23.72–26.92 on the mobile's clock of
  arrival), then its Morse identifier as `KK4ODA`. The mobile read the DISC_ACK and closed at
  22:27:27.04.
* 22:27:31.04: Trimode is told `DISCONNECTED`, after its station's identifier (ADR-0075 §2.6), then
  `PTT OFF`.
* 22:27:31.77–35.21: the mobile's Morse identifier as `WD5EMA`, 0.73 s after home's ended.
* 22:27:35: Winlink Express is told `DISCONNECTED`, after its station's identifier.

The speaker's audio in the second video shows home's Morse at 1500 Hz from about 22:27:26.5 to
22:27:30.5 by the phone's clock, the speaker silent while the mobile transmits (22:27:21.8–22.5 and
22:27:31.5–34.8), and nothing from home after its identifier through 22:27:56: Trimode let the
FTDX10 go when told `PTT OFF` after `DISCONNECTED`.

The mobile's panel shows *Session ended: closed* in red, as every ended session does; *closed* is a
normal ending. Nothing was wrong in the disconnect. Its 14.5 s are the DISC's wait for the slot, a
floor DISC_ACK and two Morse identifiers (about 7.5 s of the 14.5).

### 6.3 The scanning Trimode answered the first try

The call's first try arrived while Trimode scanned. Home's Aether told Trimode `PENDING` as the try
arrived (ADR-0138), held the `CONNECTED` for the end of a listening window, and said it once
Trimode held its scan for the `PENDING`. The order Trimode heard was `PENDING`, `PTT ON`,
`PENDING`, `CONNECTED`, `PTT OFF` (ADR-0103). This is the first time the early `PENDING` has been
seen working on the air.

## 7. What the author decided, and what was built (2026-12-01)

The author asked for fixes 2 and 3 of the answer to be explained, then said "build both".

* **A reply written in pieces goes whole** (ADR-0135 §6): each piece moves the master's hold to
  `reply_quiet_s` (0.1 s) after it, never past the 0.35 s it began with. Model, port, the granted
  vectors (with `reply_quiet_s` in their settings), three model tests.
* **The first grant is counted in the slave's family** (ADR-0144): before the slave has answered,
  its room is counted in the family its rate controller will choose from the reading the header
  reports, and the master keeps that as what it knows of the slave's family until an answer with no
  data states it. Model, port, the granted vectors (with `first_grant_predicted`), three model
  tests. In the model at 2300 Hz, with the master hearing the slave at −6 dB and the slave hearing
  it at +2, a greeting arrives 5.1 s sooner; at 500 Hz, where the greeting is three tone frames,
  it takes the same 32.0 s either way.
* The port was checked by planting each rule's fault in it: the replay of the granted vectors
  failed on both.
* The harness: the Winlink Express stand-in can write a reply in pieces after a think time
  (`host-send N split=K gap=S think=S`), the Trimode stand-in writes its welcome when told
  `CONNECTED` (`host b trimode greet=N`, `host-greeting`), and `80m-trimode-weak-welcome-2300` is
  this session: −6/+2 dB on Moderate fading, a 222-byte welcome (the `BUFFER` Aether reported; the
  four writes made 225), the reply 0.22 s after it in pieces of 57 and 33 bytes 66 ms apart, `FQ`.

Not changed: §5 (the rate controller's), §6.1 (Trimode's).

## 8. On the harness

The criteria are ADR-0135 §6.4's and ADR-0144 §5's, registered before the runs. beta.186
(`c915db5`) against the build with both rules (`5e77def`): 13 scenarios, three draws each (seeds
s, s+1000, s+2000), the same draws on each build, 39 runs a build.

* **K1, passed.** No radiated overlap and no broken invariant on the new build. beta.186 broke
  one twice: `80m-trimode-gateway-client-vanishes-500` s1046 and s2046, *CONNECTED with no PTT ON
  since the PENDING*.
* **K2, passed.** No draw that passed on beta.186 failed on the new build. The new build failed
  `80m-trimode-gateway-client-vanishes-500` s1046, its first call lost; beta.186 failed the same
  draw (the invariant above), its first call taking 40.9 s. Both rules act only inside a connected
  session.
* **K3, missed.** The reply (`host-send 90`) crossed in 9.0, 2.0 and 10.0 s on the new build
  against 9.0, 10.0 and 9.0 on beta.186 (draws 1201, 2201, 3201): the median 0.0 s sooner, where
  3 s was asked. In every draw of the new build the mobile's first transmission after the welcome
  carried the whole 90-byte reply (one 95-byte frame at rung 9 in 1201 and 2201, two 70-byte frames
  at rung 8 in 3201), and in every draw of beta.186 the second piece went a transmission later, as
  on the air. In 1201 and 3201 a frame of that whole reply was lost to the fade (−6/+2 dB on
  Moderate) and went again, an exchange, so the crossing came out the same. In 2201 it decoded,
  and the reply crossed 8 s sooner.
* **K4, passed.** Air time over the other twelve scenarios, paired by draw: ×0.929 geometric
  mean. No scenario's median ratio exceeds ×1.10; the highest is
  `40m-gateway-three-clients-2300` at ×1.086 (×1.086, ×0.901, ×1.098), whose steps run on the
  wall clock and whose draws do not repeat (ADR-0135 §5.1).
* **K5, passed.** The welcome (`host-greeting`) arrived in 79.6, 27.3 and 19.5 s on the new build
  against 86.8, 21.9 and 35.2 on beta.186: the median 7.2 s sooner. In every draw of the new build
  home's first answer carried the welcome's two tone frames; in every draw of beta.186 it asked for
  room. In 2201 the welcome's second frame was lost twice on the new build (−5.3 and −11.3 dB),
  where beta.186 decoded both at their first copy.
* The new scenario's whole session: 138.3, 74.1 and 86.3 s of air on beta.186; 133.6, 72.0 and
  72.0 on the new build.

ADR-0144 passes its criteria. ADR-0135 §6 misses K3 as registered: the rule did what it says in
three draws of three, and the measure was decided by which frames the fade took. The author kept
both rules (2026-12-02: "keep fix 2 and 3, merge to master and cut a beta"), and 0.2.0-beta.187
carries them.
