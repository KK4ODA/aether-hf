"""Plan §4.2's harness sets beside the scanning grid: D, P, N and the weak grid cell.

    python make_arms.py OUT_DIR

* D: make_grid's good cells at 3 dials with the plain `connect` (no call_s).
* G-weak: Moderate, 3 dials, the call lasting, at the half-decode SNR (-16 dB, both airs).
* P: one channel, the plain `connect`, +10 dB and the half-decode SNR (AWGN -20, Moderate -16),
  both airs, the call placed at ten offsets.
* N: nobody there: the plain call and a 3-dial lasting call (54 s), both airs, ten draws each.
"""

import sys
from pathlib import Path

DIALS = [3_590_000, 10_145_000, 14_105_000, 18_105_000]
WEAK = {"awgn": -20.0, "moderate": -16.0}


def scenario(name, bw, profile, snr, seed, steps, expect, n=0, tag="fc", seconds=600, fixed=False):
    b_dial = f"dial_hz = {DIALS[0]}\n" if fixed else ""  # P: a station on one dial
    dials = DIALS[:n] if n else DIALS[:1]
    scan = [f'  "scan b {",".join(str(d) for d in dials)}",'] if n else []
    body = "\n".join(scan + [f'  "{s}",' for s in steps])
    return f'''name = "{name}"
description = "Faster calls (docs/research/faster-calling): {name}."
tags = ["{tag}"]
bandwidth = {bw}
seconds = {seconds}
seed = {seed}
connect_within_s = 240

[stations.a]
callsign = "W4ODA"
dial_hz = {dials[-1]}
[stations.b]
callsign = "KK4XYZ-10"
{b_dial}
[path]
profile = "{profile}"
snr_db = {snr}

[script]
steps = [
{body}
]

[expect]
{expect}
max_collisions = 0
'''


def main() -> None:
    out = Path(sys.argv[1])
    out.mkdir(parents=True, exist_ok=True)
    for bw in (2300, 500):
        b = 0 if bw == 2300 else 50
        for k in range(10):
            for profile in ("awgn", "moderate"):
                p = 0 if profile == "awgn" else 20
                wait = round(2.0 + k * 3 * 4.5 / 10, 1)
                (out / f"D-{profile}-{bw}-3ch-p{k}.toml").write_text(scenario(
                    f"D-{profile}-{bw}-3ch-p{k}", bw, profile, 10.0, 7000 + b + p + k,
                    [f"wait {wait}", "connect", "disconnect", "wait 15"],
                    "connected = true", n=3))
                for snr, lab in ((10.0, "good"), (WEAK[profile], "half")):
                    q = 0 if lab == "good" else 100
                    (out / f"P-{profile}-{bw}-{lab}-o{k}.toml").write_text(scenario(
                        f"P-{profile}-{bw}-{lab}-o{k}", bw, profile, snr, 7200 + b + p + q + k,
                        [f"wait {2.0 + 0.7 * k:.1f}", "connect", "disconnect", "wait 15"],
                        "connected = true", fixed=True))
            (out / f"G-weak-moderate-{bw}-3ch-p{k}.toml").write_text(scenario(
                f"G-weak-moderate-{bw}-3ch-p{k}", bw, "moderate", -16.0, 7500 + b + k,
                [f"wait {round(2.0 + k * 3 * 4.5 / 10, 1)}", "connect call_s=scan", "wait 15"],
                "connected = true", n=3))
            for lab, cs in (("plain", ""), ("lasting", " call_s=54")):
                (out / f"N-{lab}-{bw}-d{k}.toml").write_text(scenario(
                    f"N-{lab}-{bw}-d{k}", bw, "awgn", 10.0, 7700 + b + k + (0 if cs == "" else 20),
                    [f"wait {2.0 + 0.7 * k:.1f}", f"call a N0NE{cs}", "until a idle 200", "wait 5"],
                    "connected = false", seconds=300))
    print(f"{len(list(out.glob('*.toml')))} scenarios in {out}")


if __name__ == "__main__":
    main()
