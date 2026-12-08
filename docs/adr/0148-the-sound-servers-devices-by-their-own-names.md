# ADR-0148: The sound server's devices by their own names

**Status:** accepted for building, 2026-12-08 (the author: "Yes" to moving Aether to cpal 0.18 so
that it lists PipeWire's devices itself). Built and tried in a container through PipeWire 1.0.5
and pipewire-pulse: a loop through a stand-in radio, under load too, and a whole Test session
between two daemons. Not tried on a radio, on Windows or macOS, with a PulseAudio server, or on
the reporter's Ubuntu 26.04. No wire change, no configuration key, no schema bump.

## 1. Context

Issue #26 (2026-12-08): an operator on Ubuntu 26.04 with PipeWire has two USB codecs of one
model, the FTDX10's own and a SignaLink, renamed in WirePlumber. VARA under Wine and Data2G list
them by those names. Aether did not. On Linux cpal 0.15 has only ALSA, and Aether listed ALSA's
names alone:

- `pipewire`, `pulse` and `default` go through PipeWire, but to the desktop's default input and
  output, whichever card that is;
- `hw:`, `plughw:`, `front:`, `sysdefault:`, `dmix:` and `dsnoop:` open the card without the
  sound server, which then cannot use it, nor can the operator's other modems;
- a name set in WirePlumber is a PipeWire property, which ALSA never sees.

A block in `~/.asoundrc` naming one PipeWire device (the linbpq guide's recipe) worked, and the
manual's Setup step 2 gave it the same day (manual 1.49.0). cpal 0.15 could not do better: it
opens only names it listed itself, so even `pipewire:NODE=<name>`, which PipeWire's ALSA plugin
defines, was out of reach.

## 2. Decision

### 2.1 cpal 0.18 on every platform

`aetherd` moves from cpal 0.15.3 to 0.18.2. Every name already in an `[audio]` table still
matches: on Linux the ALSA PCM name (cpal's device ID), on Windows the endpoint's friendly name
and on macOS Core Audio's device name (cpal's description). Both read the properties 0.15 read.
ALSA's `null` and its numbered names (`hw:CARD=1,DEV=0`, `plughw:CARD=0,DEV=0`), which 0.18 adds
and 0.15 never listed, are left out of the lists.

The modem still resamples nothing. cpal 0.18 offers a Windows playback device at every rate,
through Windows' own resampler; Aether takes only the device's default format's rate there, both
ways, as with 0.15. A stream that cpal says is `StreamInvalidated` (the sound server restarted,
Core Audio's rate changed under it) is opened again, as one whose device went away always was.
An xrun is not said on standard error: 0.18 reports each one, 0.15 none, and the timestamps
already count what it cost.

### 2.2 The sound server's devices on Linux

With a sound server running for the user (PipeWire through pipewire-pulse, or PulseAudio),
Aether lists its sinks and sources ahead of ALSA's, through cpal's PulseAudio host. That host speaks
the protocol in Rust (the `pulseaudio` crate, MIT), so nothing more is linked and a machine
without a server lists ALSA's devices as before. A device is named `sound server: ` and the
description the server gives it, which is the name a WirePlumber rule sets and the name VARA and
Data2G show. Two devices of one direction with one description go by the server's own names for
them (`node.name`). A monitor (`<sink>.monitor`) is left out: it is no radio's audio. The server
is reached once and kept, since the card's retry asks for the names every second while the card
is down (ADR-0137).

A sound server's stream moves 20 ms at a time (`SERVER_PERIOD_FRAMES`, 960 frames). Asked for
nothing, cpal takes the server's default, two seconds each way in both PulseAudio and
pipewire-pulse: a receiver two seconds late and a key two seconds ahead of its audio. Starting a
stream on the server is bounded at 5 s, where a hung server would otherwise hold it for ever.

### 2.3 A sound server's timestamps say nothing of skips

cpal stamps a sound server's callbacks with the wall clock at the call, less the latency the
server last reported. They jitter by a callback's length while the server delivers every sample.
ADR-0089's rule took the jitter for audio lost and put silence in: through PipeWire, 125 jumps of
up to 23 ms in 40 s, 2.5 s of silence where every sample had arrived. The loop through the
server, which should not move, grew by 120 ms every two seconds. On a sound server's device
neither the capture nor the playback timestamps are judged for skips (`timestamps_tell_skips`).
The output latency and the onset guard (ADR-0071) still read them.

### 2.4 A span of rates names the modem's rate

A device that runs at a span of rates was listed by the span's two ends. `pipewire` and
`default` read 1 to 384000 Hz, and the panel, which looks for 48000 in the list, warned that
they do not run at 48 kHz. A span with 48 kHz inside it now names 48000 as well.

## 3. Measurements

A stand-in radio on PipeWire 1.0.5 (a null sink and a source remapped from its monitor), four
cores, Aether's own `SoundCard` playing 0.5 s bursts into the sink and capturing them from the
source for 40 s (a scratch example, not kept):

| Route | Loop delay over 20 bursts | Skips judged | Samples captured, played |
|---|---|---|---|
| `sound server: FTDX10`, timestamps judged | 95 ms, growing 120 ms a burst | 125 lost, 2.5 s padded; 124 repeated | 2 039 411, 1 921 920 |
| `sound server: FTDX10`, timestamps not judged | 32.0 ms, every burst | none | 1 920 000, 1 921 920 |
| the same, six busy processes on four cores | 32.0 ms, one burst 53.4 ms | none | 1 920 000, 1 922 944 |
| ALSA's `pipewire` (the desktop default set to the stand-in) | 42.7 ms, one burst 64.0 ms | none | 1 918 976, 1 921 024 |
| the same, under the same load | 42.7 ms, every burst | none | 1 917 952, 1 921 024 |

Two daemons, each playing into one stand-in radio's sink and capturing the other's source, ran a
Test session from `KK4ODA-1` to `KK4ODA-2` at 2300 Hz on this build: complete, the message at
2374 bit/s and the 16 kB file at 3270 bit/s, rungs 18 and 19 decoded 4 of 4. No transmission was
dropped late, no slot went silent or was forfeited, and nothing starved. One transmission went on
the air 69 ms after its slot opened (render 64 ms, typically 43 ms). The keyed-audio watch warned
that the radio may not be transmitting, as it should with no radio to hear.

## 4. What else changes

- **Windows.** cpal 0.18 puts the audio pipeline's latency (`GetStreamLatency`) and what is
  buffered into the playback timestamp; 0.15 put in the free space of its buffer. The output
  latency Aether reads changes with it, and so do the keyed tail (ADR-0038) and the time the
  engine is told a transmission takes to reach the air (ADR-0071). Both follow what the card
  says, more truly now.
- **macOS.** cpal 0.18's timestamps include the device's latency and safety offset: the same
  consequence.
- **Linux, ALSA.** cpal 0.18 lists ALSA's names without opening them; Aether still asks each for
  its formats, as before, so a device another program holds is still left out. Its timestamps
  use the hardware's cross-timestamps where the driver has them.
- **The dependency tree.** cpal 0.15's `coreaudio-sys` and its `bindgen` and `clang-sys`, and
  `oboe`, are gone. On Linux `pulseaudio`, `mio` and `futures` come in.

## 5. Alternatives

- **cpal's PipeWire host.** It links `libpipewire-0.3` (bindgen and the library's headers at
  build): a gateway without PipeWire, a Raspberry Pi with no desktop for one, could not start the
  daemon at all.
- **The `pulseaudio` crate directly, keeping cpal 0.15.** A second audio backend of Aether's own,
  with its own threads, buffers and timestamps, beside cpal's.
- **ALSA's `pipewire:NODE=<name>`.** It keeps ALSA's steady timestamps (§3). cpal opens only names
  it listed itself, 0.18 too.
- **The `~/.asoundrc` block alone.** Each operator edits a file Aether cannot check, for every
  radio; it stays in the guides for programs that speak only ALSA.

## 6. Owed

- A session on the air with a radio through `sound server: …`, and the reporter's Ubuntu 26.04
  with two identical codecs.
- Windows and macOS with a radio on this build: the keyed tail and the slot timing with the new
  output latency, and the Windows names of a station's `[audio]` still found.
- A PulseAudio server (not pipewire-pulse): not tried.
- Skips on a sound server's device are neither found nor put back. Whether audio is ever lost
  between the server and Aether is not known; under full load in §3 none was.
