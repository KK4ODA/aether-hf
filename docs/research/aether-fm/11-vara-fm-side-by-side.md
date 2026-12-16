# Aether FM and VARA FM side by side on one path (2026-12-15)

On 2026-12-15 the author ran Aether FM and VARA FM in turn between his home station and the Stone
Mountain station, on 145.530 MHz, through the same radios and antennas. Aether FM carried a 50 kB
random file from the mountain to home at 2.95 to 3.77 kbit/s, averaged over the whole transfer,
in five runs; its panel read 4.15 to 4.62 kbit/s in the middle of a transfer. VARA FM 4.4.0, a
registered copy in WIDE mode at both ends, showed 1188 bps in its own window for most of each
transfer, with one bar near 2400 bps; the operator saw about 2.5 kbit/s at most. VARA's average
over a whole transfer was not recorded. This is one path, one day and one direction: an
observation, not a benchmark.

## How the two were compared

The proposal's Decision 10 said there would be no A/B with VARA FM and that comparisons would use
its published figures only ([00-proposal.md](00-proposal.md), R15). The author chose to run this
side by side on the air himself. VARA appears here only through what its own window displayed and
through the operator's report. Its signal was not recorded or analysed, under the project's rule
that VARA is a black box.

Labels, as in the proposal: **[meas]** measured from Aether's uploads (sidecars and logs, read in
[ADR-0151](../../adr/0151-fm-rooms-of-22-frames.md) §7 and §8); **[screen]** read from a
screenshot of the program's own window; **[anec]** the operator's report.

## Stations and conditions

| | Home | Stone Mountain |
| --- | --- | --- |
| Radio | Icom IC-9700, FM-D, USB audio, keyed by RTS | Yaesu FTM-6000 on a Digirig |
| Power | 5 W in every Aether run; 5 W in the VARA runs, one at 50 W with no difference the operator could see [anec] | 50 W |
| Aether FM | portable `aetherd --air fm`, 0.2.0-beta.202 (zips `fm-air-b2fcf4bc` in the morning, `fm-air-6c8ac7b0` in the evening), RadioPost client 0.1.0-beta.58/59 | the same, RadioPost Gateway as WD5EMA-12 |
| VARA FM | WIDE, registered copy; drive set by VARA's Auto Tune at the home station [anec] | 4.4.0 WIDE [screen], RMS gateway WD5EMA-15 |
| Drive | set by Aether's level calibration, the far station measuring (ADR-0117); home's slider −27 dB, the mountain's −15 or −12 dB | |
| Channel | 145.530 MHz simplex, about 7 miles | |

Both modems sent from the mountain to home in every screenshot: the mountain's window shows TX in
both programs.

## Aether FM

| Run (UTC) | Mountain slider | 50 kB random file, whole transfer [meas] |
| --- | --- | --- |
| F4-1, about 11:57 | −15 dB | 3.29 kbit/s; opened at rung 3, rung 5 after four rooms |
| F4-2, about 12:02 | −15 dB | 3.21 kbit/s; one room lost to a stall since fixed (ADR-0151 §2.8) |
| F4-3, to 12:09 | −5 dB | 2.95 kbit/s; acceptance read strong, opened at rung 6, stayed at rung 4 |
| F5-1, about 23:30 | −15 dB | 3.68 kbit/s; opened at rung 4, rung 5 after about 35 s |
| F5-2, to 23:38 | −12 dB | 3.77 kbit/s, 80 % of rung 5's frame rate |

Rung 5 is 16-QAM 5/6: 397 bytes in a 0.668 s frame, 4.75 kbit/s on the air. The mountain's
panel during the runs [screen]:

| Time (UTC) | Run | Mode | SNR here / there | Throughput (last 30 s) | Still to send |
| --- | --- | --- | --- | --- | --- |
| 12:02:36 | F4 | rung 5, 16-QAM 5/6 | 15.2 / 18.0 dB | 4.15 kbit/s | 37 174 B |
| 12:07:53 | F4 | rung 5, 16-QAM 5/6 | 11.6 / 16.0 dB | 4.29 kbit/s | 24 016 B |
| 23:31:57 | F5 | rung 5, 16-QAM 5/6 | 15.1 / 17.0 dB | 4.53 kbit/s | 28 039 B |
| 23:37:20 | F5 | rung 5, 16-QAM 5/6 | 13.3 / 13.0 dB | 4.62 kbit/s | 12 569 B |

*SNR here* is how the mountain read home's answers; *there* is how home read the mountain. The
panel's throughput counts data both ways over the last 30 seconds, so it reads above the whole
transfer's average, which includes the call, the opening climb and the closing. The panel also
showed the mountain's receive audio clipping at 0.1 to 0.3 % of samples.

## VARA FM

| Time (UTC) | Window's speed | Bytes sent | Bars [screen] |
| --- | --- | --- | --- |
| 12:13:00 | (2) 1188 bps | 7 755 | 1200 bps throughout |
| 12:14:57 | (2) 1188 bps | 23 291 | 1200 bps, one bar at about 2400, then 1200 |
| 23:49:43 | (2) 1188 bps | 19 035 | 1200 bps throughout |
| 23:55:42 | (2) 1188 bps | 21 163 | 1200 bps, one bar at about 2400, then 1200 |

Every screenshot shows WIDE, TX Delay 21 ms, and "A new VARA version is available": the mountain
ran 4.4.0. The operator reports 4.4.3, the latest, in some runs [anec]. The highest rate seen was
about 2.5 kbit/s [anec], matching the single 2400 bps bars.

The Winlink Express log sent with the screenshots covers 2026-12-15 00:46 to 00:47Z only: a packet
check-in with WD5EMA-10 and a VARA FM check-in with WD5EMA-15 (connected in 2 s, the B2F handshake,
no messages, 12 s). It holds none of the transfers above, so VARA's transfer times are not known.

## What it shows, and what it does not

On this path, with these radios, Aether FM ran at rung 5 (4.75 kbit/s on the air) through most of
each transfer and averaged 2.95 to 3.77 kbit/s over a 50 kB file. VARA FM's window showed its
1188 bps level through most of each transfer, and its 2400 bps level briefly. VARA FM's published
top rate in WIDE is 25 210 b/s through a 9600 data port; through a radio's microphone and speaker
path, as here, users report 3 to 9 kb/s on handhelds ([00-proposal.md](00-proposal.md) §H) [anec].
So this VARA install ran well under what others report, and why is not known from here: its level,
its Auto Tune's result, the FTM-6000's audio path and the mountain's 1200 baud Soundmodem port
sharing the radio are all candidates, and none was checked.

Not compared: the time to connect, the sessions' total air time, a weak path, the other direction,
a repeater, or the same file through both. The drive was set two different ways (VARA's Auto Tune
at home; Aether's calibration at both ends), as each modem is meant to be used. A fair statement
for a README is therefore: on one strong simplex path, Aether FM moved a 50 kB file at 3 to
3.8 kbit/s and VARA FM's window showed 1.2 kbit/s, rising briefly to 2.4.

## Open

- VARA's transfer times, from the home Winlink Express log of the IC-9700 install or from the
  mountain's RMS log for 12:13Z and 23:49 to 23:55Z.
- Whether VARA carried the same 50 kB random file.
- Which station ran VARA 4.4.3, and in which runs.
