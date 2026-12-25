# Host resources for Aether HF 0.3.0-beta.26

A 4-core Windows mini PC ran every trial of the record with room to spare: two daemons, two
copies of Winlink Express, the IONOS channel software and, for Section 4, RMS Trimode and RMS Relay,
all on the one computer, with no audio starved or lost in any of 92 screening trials and 92
Section 4 sessions. The modem's receiver runs at 0.08 of real time on one core of a 2.6 GHz
server processor. No smaller computer has been measured.

## The computer the trials ran on

HAM-MiniPC, the computer of the live KK4ODA-1 gateway (stopped for the runs): Windows, 4 cores.
Its processor model and memory were not recorded with the trials.

Each trial recorded, for both daemons, the audio the daemon had no samples ready for
(`starved_*`), the received audio it lost (`capture_lost_ms_*`) and the share of samples at full
scale (`clipping_*`). All three were 0 in all 92 screening trials and in every Section 4 session
that reached its daemons (`bench/arsfi/record-beta26/*.csv`). The audio went through the channel
software, not sound cards, so these counters show the daemons kept up with the channel; they say
nothing about a sound card's driver.

## What the modem uses

Measured on the scenario harness (Linux, Intel Xeon at 2.6 GHz, 4 cores) with the daemon built
from the tag:

| Quantity | Value |
|---|---|
| Receiver cost | 0.08 of real time: 91.7 s of a session's recorded audio in 7.5 s, the slowest 20 ms block 11 ms (`aetherd --replay`) |
| Memory, idle | 11.4 MB resident, 7 threads, a minute after start |
| Memory, in a session | 25 to 33 MB resident, 11 threads |
| Disk, recordings | 96,000 bytes a second of audio (48 kHz, 16-bit, one channel), about 5.8 MB a minute, while a session is recorded (`[record] auto`, on in the trials) |
| Disk, logs | one file a run, kept 30 days |
| Disk, installed | the Windows installer is 22.3 MB |

A gateway runs one daemon. The desktop window (Tauri, the system's web view) adds its own memory,
which was not measured.

## Not measured

* The slowest processor that keeps up with real time, and the least memory.
* A Raspberry Pi or other ARM computer running the gateway (the Linux ARM daemon is built and
  published, and has not run a trial).
* Processor load on HAM-MiniPC during the trials.
* A sound card's driver under load: the trials used no sound card.
