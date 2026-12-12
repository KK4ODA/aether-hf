# ADR-0149: 24 kHz device audio at the modem boundary

**Status:** proposed; implemented and tested locally on macOS, 2026-12-10. No wire, protocol,
configuration-key or schema change. The local desktop build was installed for validation;
the AetherSDR driver remains unchanged.

## Context

On macOS, the installed AetherSDR DAX driver advertises eight stereo capture devices and a
separate stereo output, `AetherSDR TX`. All advertise 24000 Hz only. Aether's waveform and
station clock use 48000 Hz; changing `audio.sample_rate` would change waveform timing rather
than adapt the device. It remains restricted to 48000.

ADR-0148's move to cpal 0.18 resolves the earlier output-only device discovery failure;
fixed 24 kHz device adaptation remains a separate requirement.

Desktop validation also exposed an independent macOS startup/refresh crash: SIGTRAP in
`CFRunLoopAddSource`, called by HIDAPI while listing GPIO interfaces. HIDAPI initializes a
process-wide `IOHIDManager` on the first caller's run loop; the temporary device-list thread
then exits, leaving that manager attached to a dead run loop. The next listing can crash.
The macOS-only companion fix initializes and enumerates HID on a persistent worker, handing
the resulting device-list cache to callers. Both GPIO listing and GPIO opening use this
worker. A regression test requests eight scans from eight successive short-lived threads.
This does not change radio-control policy or key any interface during discovery. The same
failure mechanism is discussed in [SDL issue 11673](https://github.com/libsdl-org/SDL/issues/11673).

## Decision

Prefer a native 48000 Hz float stream for each direction independently. If unavailable,
accept 24000 Hz float audio, converting inside the sound-card callbacks. No device-name
heuristics, new dependencies or arbitrary-rate conversion. On Windows, continue respecting
the default format's rate rather than accepting the audio engine's broad output-rate range.
This is a narrow exception to [ADR-0137](0137-the-sound-card-comes-back.md)
§4, item 4: exact 2:1 conversion only; other rates, including 44100, remain unsupported.

Use the existing public FIR-design routine: a 129-tap Kaiser-windowed sinc, cutoff 10500 Hz,
80 dB design attenuation. Interpolation inserts zeros and doubles gain; decimation filters
before keeping the odd phase of each pair. History is carried across callbacks. The modest
transition band around 10500 Hz is far above the modem's audio, below 3 kHz. No modem or link
algorithm, reference-model waveform, or vector changes are needed: this is a device adapter.

Queues, drop/starvation counters, capture-gap counts, onset positions and playback clocks
remain in 48000 Hz modem samples. Each 24000 Hz playback frame consumes two queued modem
samples; callback boundaries never reset the decimator phase. Capture timestamp skips are
measured at 24000 Hz and padded before conversion. Playback timestamp diagnostics likewise
use the physical device's rate, not the modem's rate.

The playback FIR's 64-sample group delay is included in onset checking. The reported output
latency includes the full 128-sample filter support (2.667 ms), plus one modem sample for odd
queue rounding, so the key remains down through the filter tail after the input queue drains.
Callbacks continue filtering silence to emit that tail. Explicit clear and rejected onset
both reset the filter under the queue lock, preventing canceled audio from leaking later.
No extra hardware stream is opened, and no alternate path can key the radio.

The panel accepts both device rates and identifies directions using conversion. The daemon's
audio description reports each device's actual rate and the unchanged modem rate. Recordings
remain the modem's 48000 Hz audio. Existing 48000 Hz devices have no conversion filter.

## Checks

Automated regressions cover 48 kHz preference and 24 kHz fallback, unsupported formats,
stereo identity, odd writes and variable callbacks, capture padding and loss counts, modem
clock units, onset deadlines, canceled filter history and complete tail emission. Signal
checks cover passband gain/delay, alias rejection and interpolation images. Tone and OFDM
frames decode through the conversion callbacks at both implemented bandwidths, 500 and
2300 Hz. No waveform vectors or test thresholds changed.

Hardware validation used macOS 27.2.1 on an Apple M4 Pro MacBook Pro with 24 GB RAM,
AetherSDR 26.11.2 and its unchanged DAX 0.1.0 driver. The opt-in
`dax_native_devices_open_with_a_48k_modem_clock` test opened DAX capture and TX at 24000 Hz
while exposing 48000 Hz modem clocks. It played silence and created no PTT control.
The HID regression survived eight successive short-lived callers; 20 device-list refreshes
with DAX streams open completed without a crash, followed by a clean shutdown.

The installed macOS application remained connected and listed TX for Playback. Operator
[receive/transmit screenshots](../research/macos-dax/evidence/README.md) support the local
radio exercise; a decoded DAX Test session recorded at both ends remains to be checked.
The shared adapter also applies on Windows and Linux, but physical-device conversion was
validated on macOS only.
