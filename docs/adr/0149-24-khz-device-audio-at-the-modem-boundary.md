# ADR-0149: 24 kHz device audio at the modem boundary

**Status:** proposed; implemented and tested locally on macOS, 2026-12-10. No wire, protocol,
configuration-key or schema change. The local desktop build was installed for validation;
the AetherSDR driver remains unchanged.

## Context

On macOS, the installed AetherSDR DAX driver advertises eight stereo capture devices and a
separate stereo output, `AetherSDR TX`. All advertise 24000 Hz only. Aether's waveform and
station clock use 48000 Hz; changing `audio.sample_rate` would change waveform timing rather
than adapt the device. It remains restricted to 48000.

The installed beta.195 also misclassifies TX as neither input nor output. In cpal 0.15.3,
even the output-format query binds an input-enabled AudioUnit. With this output-only device,
that bind returns -10851 (`InvalidPropertyValue`); an output-mode bind succeeds. ADR-0148's
cpal 0.18 migration removes that probe, but does not itself add rate conversion.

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
Other rates, including 44100, remain unsupported.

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

## Validation and upstream review

Regression tests cover native-rate preference, 24 kHz fallback, unsupported formats, the
Windows default-rate restriction, stereo output, odd producer blocks and changing callback
sizes, clock units, capture padding and bounded-queue losses, onset deadlines, canceled
filter history and full tail emission. Signal tests check passband amplitude and delay,
alias rejection and interpolation-image suppression. A callback round trip feeds actual
tone and OFDM frames through the unchanged receiver at both implemented bandwidths, 500 and
2300 Hz. The reserved 2750 Hz option has no implemented air interface in this checkout.

`cargo test --release -p aetherd audio:: --lib` runs these checks. The opt-in macOS test
`dax_native_devices_open_with_a_48k_modem_clock` opens installed DAX capture and TX streams,
plays silence only, and checks the modem clocks and stream health. Run explicitly with
`cargo test --release -p aetherd --lib dax_native_devices -- --ignored --nocapture`.
It never creates PTT control or keys a radio.

Local results on 2026-12-10:

**Platform scope:** this report and hardware validation cover the macOS build only. The
resampler is in shared audio code; Windows/Linux conversion has not been tested on hardware.
Reported and tested by Eduardo N4EAC on a MacBook Pro (`Mac16,7`), Apple M4 Pro (14 CPU cores),
24 GB RAM, macOS 27.2.1 (build 26B131), native arm64. Installed AetherSDR: 26.11.2; DAX driver:
0.1.0, advertising 24000 Hz. No serial number or hardware UUID is needed to reproduce this.
The intended use includes AetherSDR controlling FlexRadio or Hermes-Lite 2 radios; operator-supplied
receive/transmit radio-test screenshots are recorded under
[`docs/research/macos-dax/evidence/`](../research/macos-dax/evidence/README.md). A completed
decoded over-the-air exchange and testing of both radio families remain unverified.

| Check | Result |
|---|---|
| `cargo test --release --workspace` | 1065 passed; the opt-in hardware test ignored by default |
| Opt-in DAX hardware test | Passed; silent capture/TX streams opened at 24000 Hz, modem clocks at 48000 Hz |
| macOS HID lifetime regression | Passed; discovery survives eight successive short-lived callers |
| Repeated live discovery | 20 device-list refreshes with DAX capture/TX open passed; clean shutdown |
| `cargo clippy --all-targets --all-features -- -D warnings` | Passed |
| `cargo fmt --all --check` | Passed |
| Panel tests and JavaScript syntax | 22 tests passed; syntax check passed |
| `model/tests/test_manual.py`, figure generation, changed Python lint/format | 4 manual tests passed; figure and lint/format checks passed |
| Quick two-daemon scenarios | All 5 scenarios passed across the initial run and isolated retries |
| Live panel against the locally built daemon and DAX | TX listed for Playback; both directions show 24 kHz conversion; readings populated; no console warnings/errors |
| Driver after testing | TX still reports 24000 Hz; driver unchanged |

The installed desktop app was then verified as Idle and connected, with `AetherSDR TX` in
its Playback list. Its saved playback selection was left at system default; the isolated
hardware check explicitly opened TX without changing the operator's settings.

The first quick run used two jobs while the Rust integration tests were also running.
Trimode failed at startup because its randomly chosen control port was already occupied;
the multi-client gateway timed out delivering a reply. Each passed when rerun alone after
the core suite finished. Retain that distinction in a PR's validation report rather than
claiming the initial combined run was green. CI's sequential checks remain appropriate.

Operator-supplied screenshots now document actual-radio receive and transmit testing
([evidence](../research/macos-dax/evidence/README.md)). Before upstream merge, complete a
decoded DAX session with recordings from both stations.
The silent device check establishes stream compatibility, not end-to-end routing or RF
performance. Linux and Windows physical-device conversion also need hardware confirmation.

This is suitable for an upstream draft PR: it reproduces a concrete fixed-rate-device
limitation while preserving the published waveform. Disclose the remaining hardware/on-air
checks. Do not claim that upgrading cpal alone makes 24 kHz devices compatible.
