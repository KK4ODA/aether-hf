# Two FM daemons on the scenario harness (Phase D, step 10.4)

Two `aetherd --air fm` daemons complete every FM scenario on the harness: 15 runs of 15 (five
scenarios, three draws each), no radiated overlap, no collision, every session ended by DISC.
The FM air is hidden behind `--air fm` (ADR-0112 §4, the author's O8); the harness passes it when
a scenario says `air = "fm"`, and runs each direction through the FM channel model
(`aether_model.fm.channel.FmLink`, `channel_server.FmPath`).

## Results

Built from aether-hf `2bb41a9` with the squelch below; `bench/scenarios/fm/`, three draws each.
A 3000-byte message one way and a 600-byte reply the other.

| Scenario | Path | Message, bit/s | Reply, bit/s | Air, s |
|---|---|---|---|---|
| `fm-wide-quick` | 25 kHz voice path, 40 dB CNR | 4444–5106 | 1455–1920 | 23.8 |
| `fm-narrow` | 12.5 kHz, 30 dB | 4444–4528 | 1455–1500 | 24.4–24.5 |
| `fm-wide-weak` | 25 kHz, 14 dB | 2376–2553 | 800–814 | 31.3–32.1 |
| `fm-mobile-rician` | 25 kHz, 25 dB, Rician K 6 dB, 10 Hz | 2553–4444 | 727–1500 | 24.4–32.0 |
| `fm-recorded-d710-ftm6000` | Gate 2's TM-D710 and FTM-6000, 30 dB | 1633 | 716–727 | 37.3 |

Every call connected at its first try in 8.4–8.9 s: the 2.75 s level ladder, the call's frame,
the acceptance's ladder and frame. The reply's rate is lower than the message's because 600
bytes fill few frames and each exchange costs a turnaround. The recorded radios' path is the
slowest: the mountain station's sound card noise sits at -32 dBFS (Gate 2's 12 dB ceiling), so
the ladder holds the top rungs out of reach.

## The squelch's floor

The first recorded-radio run never connected. The FM air sensed the channel as busy whenever the
receive audio stood over a fixed -40 dBFS, and the FTM-6000 to TM-D710 direction has no squelch
and a -32 dBFS noise floor: the caller waited for a clear channel that never came. The squelch now
learns the audio's floor (down at once, up 1 dB a second) and reads 8 dB over it as someone on the
frequency. A carrier that quiets an open receiver's noise with little audio of its own still reads
as nothing; the frames the receiver detects mark the channel busy, as before.

## Not checked

The harness runs no third station on an FM channel, no repeater (ADR-0121), no VOX or squelch tail
at the radios, and no level change mid-session (the Stage 2 loop's tracking is the C7 bench's,
`07-c7-engine.md`). The daemons' levels were not read out of the harness runs; the Rust test
`aetherd/tests/fm_air.rs` checks that two stations calibrate under a -12 dB limiter.
