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
- **Listen**: records the radio's receive audio for the minutes set, or until **Stop**, to a
  48 kHz WAV with a note file beside it.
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
cd app/fm-bench/src-tauri && cargo test && cargo clippy --all-targets -- -D warnings
```

**Publishing a version:** raise `version` in both `src-tauri/Cargo.toml` and
`src-tauri/tauri.conf.json` and push to `master`. The workflow builds and signs the installer,
publishes the pre-release `fm-bench-v<version>` and points the rolling `fm-bench` release's
`latest.json` at it. A push that leaves the version as it is builds nothing.
