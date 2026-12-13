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

Not run: the packet tests and session 2 (IC-9700).

## Left out

The repeater (ADR-0121's N6 and per-hop key-up are unwritten), the VARA FM door bench (P10-9),
a NinoTNC, an HT or a compressor.
