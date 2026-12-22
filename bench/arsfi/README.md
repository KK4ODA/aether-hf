# ARSFI's Appendix A screen on Aether HF

This folder runs the screen in Appendix A of ARSFI's *Winlink HF Modem Acceptance Standard*
(3 December 2026) on Aether HF, in software, and keeps its record. The scripted runs here use
two copies of Pat over two `aetherd` daemons; ARSFI names Winlink Express, so the baseline of
record is a Winlink Express check run by hand on the same channel (`BASELINE.md`). The audio between the daemons passes
through IONOS SIM's firmware, as the standard asks. The first run is the baseline of
0.3.0-beta.22, recorded with no change to the modem: [`BASELINE.md`](BASELINE.md).

## What runs

- **Clients.** Pat 1.1.0 at each end, on its station's VARA HF host port (`varahf`, 2300 Hz).
  The sender's Pat holds one message with one incompressible attachment of the screen's size.
  The receiver's Pat listens (`pat --listen varahf http`) and the sender's Pat connects
  (`pat connect varahf:///<call>?bw=2300`). Each Pat has its own configuration and its own XDG
  folders under the trial's folder. Its Winlink account check is marked done, since the
  bench's callsigns have no accounts and Pat would otherwise stop to ask.
- **Modem.** Two `aetherd` (`core/target/release/aetherd`, or `$AETHER_DAEMON`), started by
  the scenario harness (`tools/session_matrix.py`) with a host port each. Calls W4ODA (a) and
  KK4XYZ (b); transmit level 0.25.
- **Channel.** The harness's channel server (`tools/channel_server.py`) with an `ionos` path
  each way. Each direction runs `ionos-stream`, a small Rust program here that wraps Ion HF's
  port of the firmware (`ion_dsp::ionos`, Apache-2.0, pinned at commit `f063c1b`). The firmware
  runs at its own 44.1 kHz with its 3 kHz setting; the program resamples to and from the
  daemons' 48 kHz. It returns the faded signal and the noise apart, so the server can measure
  each as A2 asks: the signal with the noise off and the noise with the signal muted, both
  through an eighth-order Butterworth band-pass from 300 to 3300 Hz. The server adds the two and
  passes the sum to the other daemon.
- **Profiles.** WGN (no fading), MPG (two paths 0.5 ms apart, 0.1 Hz Doppler) and MPP (2 ms,
  1 Hz), as the firmware defines them.
- **S:N.** Mean-square signal over mean-square noise in 300–3300 Hz, each direction measured
  apart. The signal counts only the blocks its sender radiated whole. `calibration.json` holds
  each profile's mean gain on a signal shaped like Aether's (12 seeds of 90 s, noise off) and the
  share of the firmware's 3 kHz noise that the band-pass keeps. Each trial's noise is set from
  them and the sender's mean square. The speed screen sets it against Aether's OFDM frames; the
  weak screen against its tone frames, which run 5.5 dB higher, since at 0 dB the link runs on
  them. Each trial records what each receiver measured.
- **Trials.** Every trial is a fresh pair of daemons and a fresh channel seed each way, drawn
  from the trial's name. The sender alternates between a and b. A trial's time runs from the
  sender's `connect` to the message whole in the receiver's mailbox, in seconds of the channel's
  air. The attachment's SHA-256 is checked against what was sent. The channel runs at most four
  times real time, so that Pat's own waits, which use the wall clock, keep their meaning.

The speed screen sends 120,000 B within 10 minutes at +20, +25 and +30 dB on each profile,
five trials a point; a point qualifies when all five deliver and the cell's goodput reaches A3's
target, and a profile passes at two of its three points. The weak screen sends 32,000 B within
40 minutes at 0 dB on MPG and MPP, five trials each; a profile passes when at least four deliver
and the cell's goodput reaches 1,500 B/min. Goodput is Section 3's: the verified attachment bytes
over all the cell's minutes, a failed trial counting no bytes and its whole deadline. Five WGN
trials at 0 dB are recorded too.

## Running it

```
cd bench/arsfi/ionos-stream && cargo build --release        # once; about a minute
python -m uv run python bench/arsfi/calibrate.py             # only to remake calibration.json
python -m uv run python bench/arsfi/screen.py check          # 6 short transfers, all profiles
python -m uv run python bench/arsfi/screen.py speed --jobs 2 # 45 trials, about 75 min
python -m uv run python bench/arsfi/screen.py weak --jobs 2  # 15 trials, about 75 min
python -m uv run python bench/arsfi/screen.py score          # results.csv and the verdicts
```

Pat is found on `$PATH`, at `$AETHER_PAT` or at `~/go/bin/pat`
(`go install github.com/la5nta/pat@v1.1.0`). Trials go to `runs/<set>/<profile>-<snr>-<n>/`
(git-ignored: each holds both daemons' recordings) with a `trial.json` each; a rerun skips any
trial that has one. `$AETHER_ARSFI_RUNS` puts a run's trials elsewhere, so a build under test
does not mix with the baseline; `--only MPG` and `--limit N` run part of a set. The firmware's
own tests passed before the first run (`ionos-selfcheck.log`, 7 of 7).

`score` also reads each receiving daemon's recording for the bytes the link handed to Pat
(`bytes_delivered`, B2F's own lines included), so a trial that ran out of time still shows the
rate the link carried.

## Where this differs from ARSFI's own run

- ARSFI's record names its client and its harness; this one uses Pat 1.1.0 and Aether's scenario
  harness. The client matters: see *Pat's pacing* in `BASELINE.md`.
- The firmware runs in software, through two resamplers, not in an IONOS SIM box between two
  sound cards.
- The S:N is set in each trial from the calibrated mean gain, and checked after. On MPG one
  ten-minute realisation's mean gain differs from the long-run mean by up to about 1.5 dB, so a
  few trials miss A2's ±1 dB; `results.csv` gives what each receiver measured.
