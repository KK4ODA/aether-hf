# The open benchmark's tools

These tools run `docs/spec/modem-benchmark.md` on the audio bench: two modems on four virtual
cables, with the IONOS channel between them in real time (`bench/ab/ionos_cable.py`, started by
`bench/ab/cable_drive.py`).

| File | What it does |
|---|---|
| `vara_driver.py` | One trial through two modems' VARA-style host ports: the call, 600 s of SplitMix64 bytes one way, the bytes that arrived in order and matching. Standard library only. |
| `txstats.py` | What the sender put on the cable: its mean level, each transmission's mean and 99.9 % envelope peak, and the CCDF. The channel keeps one per direction. |
| `views.py` | One trial's CSV row: the measured S:N (receiver view), `x_same` (same-radio view), the peak-to-average figures. |
| `run_point.py` | One trial, or one clean-path level, on the bench: channel, modems, driver, then `views.py`. |

## The pilot (§4.8)

The pilot runs one seed at four points (WGN +30, MPG +10, MPP 0 and MPP −10) for each mode. Its
trials are marked `pilot` and are not counted. On the bench PC, from the repository's root, for
each modem and mode:

    python bench/open/run_point.py --modem aether --version 0.3.0-beta.32 --mode 2300 --path WGN --seed 1 --level
    python bench/open/run_point.py --modem aether --version 0.3.0-beta.32 --mode 2300 --path WGN --point 30 --seed 1 --pilot

Run the `--level` line once for each path the pilot uses (WGN, MPG, MPP), then the four points.
Each trial takes about 11 minutes. Trials go to `C:\Dev\AetherBench\vara-ab\open-runs\` and
their rows to `results.csv` there. The clean-path levels go to `open-levels.json`.

The driver was tried on two Aether stations joined by Aether's own simulated channel; the
channel and `run_point.py` run only where the virtual cables are.
