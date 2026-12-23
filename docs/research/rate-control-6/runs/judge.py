# SPDX-License-Identifier: MIT OR Apache-2.0
"""Rate review 6: judge a screen by 03-candidates.md section 6 (round 1) or 05-round2.md
section 4 (round 2: --cands D,E,F --draws 20 --more ROUND1_SCREEN_DIR).

    python docs/research/rate-control-6/runs/judge.py SCREEN_DIR STEP2_RUNS_DIR

SCREEN_DIR holds shardN/<cell>/results.csv; STEP2_RUNS_DIR holds step 2's MPP-free and MPG-free
cells (beta.25's draws 0-5). Every draw is keyed by (build, channel, seed); beta.25's equivalence
cells are checked against step 2 seed by seed, not counted twice.
"""

import argparse
import csv
import re
import sys
from pathlib import Path

SIZE = 32_000
LIMIT_MIN = 40.0
BUILDS = {c: c for c in "ABCDEF"} | {"b25": "beta.25"}


def minutes(transfers: str) -> float | None:
    call = re.search(r"call a ([\d.]+) s", transfers)
    sent = re.search(rf"message {SIZE} B ([\d.]+) s", transfers)
    return (float(call[1]) + float(sent[1])) / 60 if call and sent else None


def load(path: Path, build: str, draws: dict) -> None:
    for row in csv.DictReader(path.open(encoding="utf-8")):
        channel = "MPP" if "MPP" in row["scenario"] else "MPG"
        key = (build, channel, int(row["seed"]))
        if key in draws:
            raise SystemExit(f"draw {key} twice ({path})")
        draws[key] = row


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("screen", type=Path)
    ap.add_argument("step2", type=Path)
    ap.add_argument("--cands", default="A,B,C")
    ap.add_argument("--draws", type=int, default=10)
    ap.add_argument("--more", type=Path, action="append", default=[], help="beta.25's draws only")
    args = ap.parse_args()
    step2 = args.step2
    draws: dict = {}
    for n, screen in enumerate([args.screen, *args.more]):
        for f in sorted(screen.glob("shard*/*/results.csv")):
            build = f.parent.name.split("-")[0]
            if build == "equiv":
                load(f, f"equiv-{n}-{f.parent.parent.name}", draws)
            elif n == 0 or build == "b25":
                load(f, BUILDS[build], draws)
    for ch in ("MPP", "MPG"):
        load(step2 / f"{ch}-free" / "results.csv", "beta.25", draws)

    # each machine's equivalence draws against step 2, seed by seed
    for key in sorted(k for k in draws if k[0].startswith("equiv")):
        ref = minutes(draws[("beta.25", key[1], key[2])]["transfers"])
        got = minutes(draws[key]["transfers"])
        same = ref is not None and got is not None and abs(got - ref) * 60 < 1.0
        print(f"{key[0]} {key[1]} s{key[2]}: {'same' if same else 'DIFFERENT'}")

    base = {k[1:]: v for k, v in draws.items() if k[0] == "beta.25"}
    verdicts = []
    for cand in args.cands.split(","):
        lines, ratios, ok = [], {}, True
        for ch in ("MPP", "MPG"):
            seeds = sorted(s for (b, c, s) in draws if b == cand and c == ch)
            missing = [s for s in seeds if (ch, s) not in base]
            if len(seeds) != args.draws or missing:
                lines.append(f"  {ch}: incomplete ({len(seeds)} draws, beta.25 missing {missing})")
                ok = None
                continue
            spent = {"cand": 0.0, "base": 0.0}
            got = {"cand": 0, "base": 0}
            per = []
            for s in seeds:
                for who, row in (("cand", draws[(cand, ch, s)]), ("base", base[(ch, s)])):
                    t = minutes(row["transfers"])
                    spent[who] += t if t is not None else LIMIT_MIN
                    got[who] += SIZE if t is not None else 0
                    if who == "cand":
                        if t is None:
                            ok = False
                        if row["invariants"] or row["rf_overlaps"] not in ("", "0"):
                            ok = False
                c = minutes(draws[(cand, ch, s)]["transfers"])
                b = minutes(base[(ch, s)]["transfers"])
                per.append(f"s{s} {SIZE / c if c else 0:,.0f}/{SIZE / b if b else 0:,.0f}")
            agg_c, agg_b = got["cand"] / spent["cand"], got["base"] / spent["base"]
            ratios[ch] = agg_c / agg_b
            lines.append(
                f"  {ch}: {agg_c:,.0f} vs beta.25 {agg_b:,.0f} B/min, x{ratios[ch]:.3f}"
                f" ({100 * (ratios[ch] - 1):+.1f} %); each cand/base {'; '.join(per)}"
            )
        if ok is None:
            verdict = "incomplete"
        elif ok and ratios["MPP"] >= 1.10 and ratios["MPG"] >= 1.00:
            verdict = "PASS"
        elif ok and ratios["MPP"] >= 1.07 and ratios["MPG"] >= 0.97:
            verdict = "narrow miss (to the author)"
        else:
            verdict = "dropped"
        verdicts.append(verdict)
        print(f"{cand}: {verdict}")
        print("\n".join(lines))
    return 0


if __name__ == "__main__":
    sys.exit(main())
