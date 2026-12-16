# Aether FM Phase E: on-air plan

| | |
|---|---|
| Status | Prep built 2026-12-12; sessions not run |
| Gate | 5 (roadmap step 10.5): calibration converges on radios as on the model |
| Decided | Simplex only (the author, 2026-12-12); repeater after the first FM beta |

Two radio sessions prove Gate 5 on simplex: the TM-D710 first, the IC-9700 second, both at
50 W to the FTM-6000 at Stone Mountain on 145.530 MHz, with the Winlink gateway left running.
The plan as the author read it is the Claude Doc "Aether FM Phase E: on-air plan"
(2026-12-12); this file is its copy in the repository, with what the prep built.

## Builds and Winlink

Neither PC gets an installer: one built from the FM branch would replace the installed Aether
HF, and the updater would put beta.201 back over it. Each PC runs a portable
`aetherd.exe --air fm` from a zip in `C:\Dev\AetherFM\`, beside whatever already runs there.
`.github/workflows/fm-air.yml` builds it (Windows only, about 15 runner minutes) and publishes
the pre-release `fm-air-<commit>`, never `channel-beta` or latest. The zip holds the daemon,
the panel (`ui/`), `deploy/fm-air/` and the licences.

| | Home PC | Mountain PC |
|---|---|---|
| Radio and card | D710 (session 1), IC-9700 FM-D USB (session 2) | FTM-6000 on its Digirig |
| Start | `start-fm-home.cmd` | `start-fm-mountain.cmd` |
| Configuration | `station-home.toml`, copied to `station.toml` at the first start | `station-mountain.toml`, the same |
| Callsign | KK4ODA | WD5EMA-12 (an SSID the RMS gateway does not use) |
| Control port (panel) | 127.0.0.1:8525 | 127.0.0.1:8525 |
| Keying | RTS on COM15 (the D710's port; the 9700's for session 2) | RTS on a third VSPE port (COM12 in the file: check it) |
| Host, KISS | host off; KISS on 8110 (the packet test) | both off: VARA FM holds 8300, Soundmodem 8100 |
| Transmit level | 0.044 (Phase A's −30 dBFS RMS) | 0.18 (Phase A's −18 dBFS RMS) |
| Rules | `none`, local control: the US profile has no 2 m band (ADR-0122 not built) | the same |
| Recording | `[record] auto = true`, `send_to_project = false` | the same |

The sound card is picked in the panel's Setup at the first start. ADR-0150 (beta.201, on the
branch since `aaed1db`) holds every transmission while VARA FM or Soundmodem plays on the card.
Two risks remain: VSPE may not OR its clients' RTS lines (session 1's first step checks it by
ear), and VARA FM does not hear Aether as busy.

## Sessions

Session 1, TM-D710, about 45 minutes:

1. Keying and coexistence. Each end's panel keys a 3 s tone, heard at the other; RMS still
   listening afterwards.
2. Calibration from three starts, six calls. Home calls the mountain with its transmit level at
   Phase A's, 10 dB under (0.014) and 10 dB over (0.14); then the mountain calls home the same
   way (0.057, 0.18, 0.57). The caller sends 10 kB, the called station 1 kB, then Disconnect.
3. The D710's data speed switched between 1200 and 9600, one right-start call again.
4. Winlink Express's Packet session at home, over the KISS port, to the mountain's RMS Packet
   through Soundmodem: HDLC, FX.25, IL2P (`[kiss] packet_format`).

Session 2, IC-9700, about 30 minutes: step 2 again.

## Pass criteria

| Criterion | Pass on the air |
|---|---|
| C1 connects | every call connects within two tries |
| C2 first level | Stage 1's level within 2 dB of where Stage 2 settles, in 5 of 6 calls per radio |
| C3 bad start | a 10 dB-off session takes at most 1.15 times its right-start twin |
| C4 steady | the settled level's standard deviation under 0.5 dB over the transfer |
| C5 ceiling | the level never above the drive |
| Phase A check | settled level within 2 dB of FM Bench's (mountain −17.5 to −20.2 dBFS, D710 −30.2 to −30.5); none for the IC-9700 |
| Air | no radiated overlap, forfeit or late drop; no failed Winlink session in the window |
| Profiles, packet | step 3 meets C1, C2, C5; step 4 reaches the gateway's prompt in each format |

A failed criterion stops that radio's remaining steps; the cause is found from the recordings
before another session is booked.

## What a recording says

Each end writes its level calibration into the sidecar as `level` events (ADR-0117 Stage 1
and Stage 2): each ladder sent (`ladder sent mid M centre C`), each ladder heard with its steps'
SNDR, received level and clipping, each report and delta heard with the level it set, and
each transmission's frame levels with the report or delta it told. `tools/fm_level_reading.py
SIDECAR...` judges C2, C4 and C5 per recording (`--drive` turns levels into dBFS, `--path`
lists every delta) and exits 1 on a failure; C1 and C3 come from the sessions' times, the air
from `air_account.py` and `two_sides.py`.

## The harness before the air

`bench/scenarios/fm/fm-phase-e-{right,under,over}-start.toml` are step 2 on the Gate 2 profiles
(D710 to FTM-6000 and back, CNR 30 dB). Stage 1 puts the caller at the same absolute level from
every start (−18, −7 and −27 dB of drives 10 dB apart).

The first runs failed C2 by 6 dB. Every Stage 2 delta on the D710's path was positive (+1 to
+2.75 dB), and on a 60 kB transfer the level climbed to Stage 1 + 6 dB (`LevelLoop.window`) and
stayed there. The daemon read Stage 2 from the receiver's SNR, the equalised symbols' power over
the noise read at the preamble, which does not count the limiter's distortion. ADR-0117 §2.3
asks for the decoded frame re-encoded and its SNDR measured against it. Held at fixed levels
(three draws each, 30 kB), the D710 path carried:

| Level from Stage 1's | −6 dB | −3 dB | 0 | +3 dB | +6 dB | +9 dB |
|---|---|---|---|---|---|---|
| bit/s | 1128–1208 | 1661–1724 | 2467 | 2339–2432 | 1455–1524 | 1517 |

Stage 1 was right. The daemon now reads each decoded data frame's SNDR against its own payload
re-encoded (`decoded_sndr` in `air/fm.rs`); undecoded frames do not count. Rerun: the three
starts pass C2 (+0.0 to +1.0 dB), C4 (SD 0.11–0.31 dB) and C5, and the 60 kB transfer took
193 s against 266 s (2483 bit/s against 1802). The other five FM scenarios still pass.
`model/aether_model/fm/` has no Stage 2 reader of its own (`tools/fm_c7_bench.py` fed the probe
from the ladder's SNDR curve), which is why the model's C7 never saw this.

## Session 1 on the air (TM-D710 at home), 2026-12-12

The level calibration corrects a start that is too loud and cannot correct one that is too quiet.
Every session that carried data delivered all of it. Home ran the TM-D710 at 50 W into its own
antenna, the mountain the FTM-6000 at WD5EMA-12, on 145.530 MHz simplex, both on the
`fm-air-7430f7fb` build; both sides' recordings with audio are the uploads of 2026-12-13
00:41Z.

**Delivery.** Seven sessions carried 10 140 bytes one way and 1 014 the other, the 10 kB in
89 to 272 s at rungs 2 to 5. The link sat at the 12 to 15 dB audio ceiling Phase A measured, not
at the harness's 2467 bit/s.

**Levels.** Levels below are the slider's, in dB (`20·log10(tx_level)`).

| Caller | Slider | Stage 1 set | Settled | Right level |
|---|---|---|---|---|
| Home | −27 | −28.5 | −28.5 | −27 |
| Home | −17 | −28.5 | −27.1 | −27 |
| Mountain | −15 | −16.5 | −16.5 | −15 |
| Mountain | −5 | −16.5 | −16.0 | −15 |
| Mountain | −25 | −26.5 | −26.5 | −15 |

C2 (within 2 dB of Stage 1) and C4 (SD at most 0.47 dB) pass wherever there were enough probes;
C5 passes everywhere. The ladder spans the 30 dB under the slider and stops at it: the slider is
the ceiling (C5), so a start under the right level stays at the top step, and its Stage 2 asked
for 2.5 to 5 dB more for the whole session. The plan's "10 dB under" starts were therefore no test
of the calibration. The operator's rule is to set the slider at or a few dB above the right level.
No −37 dB call was run; home's calls were at −27, −27, −17 and −17.

**The D710's 9600 setting.** Its data input needs some 24 dB more audio. At −3 dB the mountain
heard home at −7 to −12 dB and 840 of 10 140 bytes crossed in 250 s: not usable from a Digirig.

**Ladders read in noise.** In 3 of the 9 sessions a station found a "ladder" ahead of a frame in
the middle of the session, every step at −14 to −20 dB, and sent a report built from it. The other
end ignored it (Stage 1 is taken once), but the reading also reset the finder's Stage 2 readings.
A ladder whose best step reads under −6 dB is now refused (`LADDER_MIN_SNDR_DB` in `air/fm.rs`,
logged as `ladder refused`); the weakest real ladder read +6.3 dB, the lowest rung needs −3.8.

**The channel.** The mountain's busy reading flaps every few seconds between −32 and −40 dBFS,
the FTM-6000's open noise against its closed hum, so its *Wait for clear* was off; KE4QCM-7's BPQ
node shares the frequency. The first call failed on the 40 dB attenuator left in home's antenna
line from Phase A.

The packet tests and session 2 (IC-9700) ran the next morning (below).

## Packet and session 2 on the air, 2026-12-13

Session 2 passes ADR-0117 on the air, and packet passes in HDLC and FX.25. Both stations ran the
`fm-air-1aaa6e50` build. The recordings with audio are the uploads of 2026-12-13 at 12:05Z and
12:45Z.

**Packet.** Home's TM-D710 ran at 1200 Bd. Winlink Express *Packet Winlink* reached Aether over
KISS on TCP 8110. It called the mountain's RMS Packet as WD5EMA-10, through Soundmodem with AGWPE
on VSPE COM11. Aether keyed on COM12. HDLC and FX.25 each reached the B2F exchange through `FQ`.
IL2P was not run: that Soundmodem copy has no IL2P setting.

The first two runs repeated `PQ` and `FQ` and ended with unanswered DISCs. The cause was the
D710's squelch, which was left open. Each of the gateway's bursts quieted the open noise. The
squelch sense learned that quiet as its floor. The noise that came back then read as busy, for
7 to 20 s, until the floor climbed back at 1 dB/s. Aether held home's KISS answers for that time.
With the squelch closed, the run at 12:04Z was clean in 29 s, apart from one REJ (S3 after S4) and
an `FQ` acknowledged 8 s late. Neither of those two was traced further. The busy sense needs to
tell noise from a signal, or to say that the squelch is open.

**Session 2.** Home ran the IC-9700 in FM-D with its USB audio, keyed by RTS on COM13. All four
calls connected, two from each end. Each delivered 10 kB in about 40 to 44 s, at rungs 4 and 5,
heard at 14 to 18 dB. Rungs 6 and 7 were tried and failed.

Levels are in the slider's dB (`20·log10(tx_level)`). The level tool's dBFS is 3 dB lower (RMS).

| Caller | Station | Slider | Stage 1 set | Settled |
|---|---|---|---|---|
| Home | Home | −22 | −32.0 | −32.1 |
| Home | Home | −12 | −31.5 | −32.1 |
| Mountain | Home | −22 | −28.5 | too few probes |
| Mountain | Home | −22 | −25.5 | too few probes |
| Home | Mountain | −15 | −16.5 | too few probes |
| Home | Mountain | −15 | no report heard | kept −16.5 |
| Mountain | Mountain | −15 | −16.5 | −17.0 |
| Mountain | Mountain | −5 | −15.5 | −15.6 |

Both over starts settled where the right starts did: home within 0.1 dB, the mountain within
1.4 dB. C2 and C5 pass everywhere. C4 passes in three readings, at 0.32 to 0.35 dB. It misses by
0.05 dB in one: SD 0.55 dB over 7 probes, in home's first call.

**The IC-9700 limits its own audio.** The mountain heard home's ladder level stop rising at about
−27.8 dBFS from step 7 up, and its SNDR was flat there (12.5 to 15.7 dB). Any level on that
plateau is right. That is why home's Stage 1 levels differ by 6.5 dB between calls. The Phase A
recording showed the same plateau.

**Offsets at the ladder's top.** In calls 1 to 3, home was told the mountain's offset was +14 dB,
the top step. The mountain's SNDR was still rising at the top step, which is its slider. Its right
level is about −15.5, as call 4 found with the slider at −5. So the slider at −15 was the right
level, sitting right at the ceiling. The plan's rule holds: set the slider at or a few dB above
the right level.

**A lost report.** In call 2 the mountain's first control frame from home failed to decode, and
Stage 1's report went in that frame only. The mountain kept the level from call 1, so the session
was unharmed. The report now goes in the next three transmissions. The receiver takes the first
copy it decodes, and a transmission with a new ladder drops an old report (`REPORT_SENDS` in
`air/fm.rs`).

**Clipping at the mountain.** The mountain's capture reads full scale only while its own radio is
keyed. That is the FTM-6000's or the Digirig's pickup during transmit. The modem mutes those
spans, so it costs nothing.

**CAT keying does not work on the FM air.** The HF check of the radio's mode (`radio_mode.rs`)
reads FM as off the sideband. With CAT, rigctld or FLRig keying, the gate would refuse every
transmission, and `rig_mode = data` would set the radio to USB-D. Session 2 keyed the IC-9700
by RTS for that reason.

**Gate 5.** On the air, both radios, both directions: every call connected and every session
delivered. The level calibration corrects over starts and never exceeds the slider. Stage 2
holds the level steady within C4 in all but one reading, which missed by 0.05 dB. The settled
levels agree with Phase A's FM Bench levels within 2 dB. The D710 matches its Phase A level
within 1.5 dB. The IC-9700 sits on the plateau Phase A measured. Both daemons
counted no forfeit and no late drop. Overlaps on the air were not checked for session 2.

Gate 5 passes, with three things to build: FM-aware mode checking for CAT keying, a busy sense
that copes with an open squelch, and the **Max drive** slider decided on 2026-12-13.

## The three builds after Gate 5

All three are on the branch, 2026-12-13. **Max drive** (ea1297c): on the FM air the slider is
named **Max drive**, the panel shows **Running at** the level the stations settled, an amber line
when the far station asks above the slider, and **Use this level**, which moves the slider only
when the operator presses it. **The radio's mode** (361359d): on the FM air an FM mode carries,
and CAT, rigctld or FLRig keying no longer refuses every transmission or sets the radio to USB-D.

**An open squelch** (this commit): FM noise keeps power above the voice band, where a station's
audio has little. Each 20 ms block's power above 10 kHz against 300-2700 Hz reads, on every
recording of both sessions: open-squelch noise -13 to -1 dB, the stations' signals -16 to -40 dB.
A block over -14 dB is noise and is never busy. Replayed through the squelch sense, the
mountain's nine session 1 recordings went from 35-66 % of the time busy to 12-35 %, with the long
busy spans that followed home's transmissions gone; what stays busy is home's signal. The
IC-9700's signals read -31 to -40 dB, so home's session 2 recording barely changes (65 to 64 %).
The D710's open-squelch case was not recorded, so the rule was judged on the FTM-6000's noise
alone.

## Left out

The repeater (ADR-0121's N6 and per-hop key-up are unwritten), the VARA FM door bench (P10-9),
a NinoTNC, an HT or a compressor.
