# Aether FM Bench

A Windows app for the measurements Aether FM is designed from, made between two FM stations on
the air. It plays Aether FM's test sequence into one radio and records what the other radio
hears, and it sends the recordings to the project. The procedure is
`docs/research/aether-fm/02-recording-plan.md`, *Over the air*.

## Install and update

Download `aether-fm-bench_<version>_x64-setup.exe` from the newest `fm-bench-v…` release on the
project's releases page and run it. It installs for the signed-in user, with no administrator
prompt, so it works the same over Remote Desktop.

At every start the app looks for a newer version. When there is one, a bar at the top says so;
**Update and restart** installs it and starts the new version. A run must be finished first.

## What it does

- **Key test**: keys the radio for 2 s with no audio, then sends the Morse ID.
- **Tone test**: a 1 kHz tone for 5 s at −20 dBFS plus the gain, then the Morse ID.
- **Send sequence**: the Morse ID, the test sequence (117 s in eight transmissions, the same as
  `tools/fm_bench.py make`), the Morse ID again. It writes a note file with the times it keyed.
  The sequence is queued a second ahead of the sound card. If the card still runs dry (the PC
  stalled for longer), the run's message says so, and the note file's `starved` lists each hole:
  where in the sequence, and how many milliseconds of silence went out.
- **Listen**: records the radio's receive audio for the minutes set, or until **Stop**, to a
  48 kHz WAV with a note file beside it. The note's `lost_samples` and `capture_skips` say what
  the sound card dropped while recording.
- **Level test** (ADR-0117): **Answer level tests** at the far station, then **Start level
  test** here. This station sends ladders (six steps of the training signal 3 dB apart around
  its level), the far station measures the SNDR of each step and answers with a report, and
  this station moves its level by it; then probes (steps 1.5 dB under and over) fine-tune it,
  one exchange each. The headers and reports go in Aether HF frames (2300 Hz air, BPSK ½).
  **Start error** begins off the start level on purpose, to see whether the test finds its way
  back. Both ends record everything they hear and keep each exchange in a note file, with
  `starved` and `capture_skips` as above. A station's Morse ID goes before its first frame, so
  the far station's answer never keys while it is still sending. A ladder's top step more than
  10 dB under the one before it (a burst, a dropout) is left out of the decision. A ladder the
  far station cannot read is sent again, twice at most. A ladder whose steps lie within 2 dB of
  each other is flat and keeps the level; one that rises into a plateau moves the level to the
  plateau's middle, not its edge. A probe step more than 6 dB under the round's best is a
  dropout and is left out.
- **Send to the project**: zips every file not sent yet, with the log and the settings, and
  uploads it to the project's Drive (the same upload Aether HF uses).

The files are in `Documents\Aether FM Bench\recordings`. **Open folder** shows them.

The key goes down when a run ends, when **Stop** is pressed, when the window closes, and after
30 s keyed in any case.

## For developers

`src-tauri/` is a Tauri app that borrows the daemon's sound card, keying line, Morse
identifier and upload (`core/aetherd`). `ui/` is its page, with no build step. The sequences are
made when the installer is built (`.github/workflows/fm-bench.yml`); to try the app locally,
make them first:

```bash
python -m uv run python tools/fm_bench.py make --port voice --out app/fm-bench/sequences
```

```bash
cd app/fm-bench/src-tauri && cargo test --release && cargo clippy --all-targets -- -D warnings
```

`src/level/` is the level test: the training signal (`training.rs`), the measurement
(`measure.rs`: a least-squares filter fitted to the known signal, the rest counted as noise and
distortion), the decisions (`decide.rs`, ADR-0117's classes and control law), the messages
(`message.rs`) in Aether HF frames (`frames.rs`), and the two ends (`session.rs`). Its test
runs both ends through a soft limiter and noise: from starts 24 dB apart they settle within
0.5 dB of each other.

**Publishing a version:** raise `version` in both `src-tauri/Cargo.toml` and
`src-tauri/tauri.conf.json` and push to `master`. The workflow builds and signs the installer,
publishes the pre-release `fm-bench-v<version>` and points the rolling `fm-bench` release's
`latest.json` at it. A push that leaves the version as it is builds nothing.
