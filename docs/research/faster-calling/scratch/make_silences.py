"""04-plan-silences.md §4's sets beside the scanning grid: D, P-good, P-weak, G-weak and N.

    python make_silences.py OUT_DIR

The grid G is make_grid.py's (docs/research/scanning/scratch). Scenario and seed shapes follow
make_arms.py, so beta.46 and both candidates run the same draws.
"""

import sys
from pathlib import Path

from make_arms import scenario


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
                (out / f"Pgood-{profile}-{bw}-o{k}.toml").write_text(scenario(
                    f"Pgood-{profile}-{bw}-o{k}", bw, profile, 10.0, 7200 + b + p + k,
                    [f"wait {2.0 + 0.7 * k:.1f}", "connect", "disconnect", "wait 15"],
                    "connected = true", fixed=True))
            for lab, cs in (("plain", ""), ("lasting", " call_s=54")):
                (out / f"N-{lab}-{bw}-d{k}.toml").write_text(scenario(
                    f"N-{lab}-{bw}-d{k}", bw, "awgn", 10.0, 7700 + b + k + (0 if cs == "" else 20),
                    [f"wait {2.0 + 0.7 * k:.1f}", f"call a N0NE{cs}", "until a idle 200", "wait 5"],
                    "connected = false", seconds=300))
        for k in range(20):
            for profile, p in (("moderate", 0), ("good", 30)):
                (out / f"Pweak-{profile}-{bw}-o{k}.toml").write_text(scenario(
                    f"Pweak-{profile}-{bw}-o{k}", bw, profile, -16.0, 8200 + b + p + k,
                    [f"wait {2.0 + 0.35 * k:.2f}", "connect", "disconnect", "wait 15"],
                    "connected = true", fixed=True))
            (out / f"G-weak-moderate-{bw}-3ch-p{k}.toml").write_text(scenario(
                f"G-weak-moderate-{bw}-3ch-p{k}", bw, "moderate", -16.0, 8500 + b + k,
                [f"wait {round(2.0 + k * 3 * 4.5 / 20, 2)}", "connect call_s=scan", "wait 15"],
                "connected = true", n=3))
    print(f"{len(list(out.glob('*.toml')))} scenarios in {out}")


if __name__ == "__main__":
    main()
