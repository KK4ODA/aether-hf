"""04-plan-silences.md §5's lines from three arms of harness runs, paired by scenario name.

    python judge04.py BASE_DIR CAND_DIR

S1: in N, the longest silence between two of the caller's connect tries (keyed spans).
S2: G (scan-*), median T <= base + 1 s and the paired mean difference's 95 % upper bound <= +1 s.
S3: Pgood, median T <= base + 1 s, every call up.
S4: each Pweak cell and G-weak, up >= base's up - 2.
S5 (report only): invariants, radiated overlaps, collisions.
"""
import re, statistics as st, sys

from judge import boot, report, runs


def silences(r):
    s = r["air"]["stations"]["W4ODA"]
    k = [x for t, x in zip(s["transmissions"], s["keyed"])
         if any(f.get("kind") == "ConnectReq" for f in t["frames"])]
    return max((b[0] - a[1] for a, b in zip(k, k[1:])), default=0.0), len(k), k[-1][1] - k[0][0] if k else 0


def main():
    base, cand = runs(sys.argv[1]), runs(sys.argv[2])
    keys = sorted(set(base) & set(cand))
    name = lambda k: k.split("#")[0]
    t = lambda arm, k, budget=240.0: arm[k]["t"] if arm[k]["t"] is not None else budget
    up = lambda arm, ks: sum(arm[k]["t"] is not None for k in ks)
    verdict = {}

    print("S1, N: longest silence / tries / first try to last end, s")
    worst = 0.0
    for g in ("N-plain-2300", "N-plain-500", "N-lasting-2300", "N-lasting-500"):
        ks = [k for k in keys if name(k).startswith(g + "-d")]
        for lab, arm in (("base", base), ("cand", cand)):
            v = [silences(arm[k]) for k in ks]
            print(f"  {g:16} {lab}  silence {min(x[0] for x in v):5.1f}-{max(x[0] for x in v):5.1f}"
                  f"  tries {sorted({x[1] for x in v})}  span {min(x[2] for x in v):5.1f}-{max(x[2] for x in v):5.1f}")
            if lab == "cand":
                worst = max(worst, max(x[0] for x in v))
    verdict["S1"] = worst <= 7.0

    gk = [k for k in keys if name(k).startswith("scan-")]
    report(base, cand, gk, label="S2 G all")
    d = [t(cand, k) - t(base, k) for k in gk]
    lo, hi = boot(d)
    verdict["S2"] = st.median([t(cand, k) for k in gk]) <= st.median([t(base, k) for k in gk]) + 1 and hi <= 1.0

    pk = [k for k in keys if name(k).startswith("Pgood-")]
    report(base, cand, pk, label="S3 Pgood all")
    for g in sorted({re.sub(r"-o\d+$", "", name(k)) for k in pk}):
        report(base, cand, [k for k in pk if name(k).startswith(g + "-o")], label="   " + g)
    verdict["S3"] = (st.median([t(cand, k) for k in pk]) <= st.median([t(base, k) for k in pk]) + 1
                     and up(cand, pk) == len(pk))

    ok4 = True
    for g in sorted({re.sub(r"-[op]\d+$", "", name(k)) for k in keys
                     if name(k).startswith(("Pweak-", "G-weak-"))}):
        ks = [k for k in keys if re.sub(r"-[op]\d+$", "", name(k)) == g]
        report(base, cand, ks, label="S4 " + g)
        ok4 &= up(cand, ks) >= up(base, ks) - 2
    verdict["S4"] = ok4

    dk = [k for k in keys if name(k).startswith("D-")]
    report(base, cand, dk, label="D (reported)")

    print("S5 (reported): runs with an invariant fault base/cand",
          sum(bool(base[k]["inv"]) for k in keys), "/", sum(bool(cand[k]["inv"]) for k in keys),
          " rf", sum(base[k]["rf"] for k in keys), "/", sum(cand[k]["rf"] for k in keys))
    for k in keys:
        if cand[k]["inv"] or base[k]["inv"]:
            print("  invariant:", k, "base:", base[k]["inv"], "cand:", cand[k]["inv"])
    print("VERDICT", verdict)


if __name__ == "__main__":
    main()
