# SPDX-License-Identifier: MIT OR Apache-2.0
"""The dense layout on the 500 Hz air (narrow_dense.py) at the pilot's points, genie naming (gate 1, L3 at the weak point: slower dense modes).

    python -I screen2.py OUT.jsonl [--jobs 4]

Resumes: a line already in OUT is not run again.
"""
import itertools, json, subprocess, sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

HERE = Path(__file__).resolve().parent
POINTS = [("MPP", 0.0, (21, 22, 23, 24, 25)), ("MPG", 10.0, (24, 25))]
SEEDS = (1, 2, 3)

def key(p, s, r, seed): return f"{p}|{s}|{r}|{seed}"

def main():
    out = Path(sys.argv[1]); jobs = int(sys.argv[3]) if len(sys.argv) > 3 else 4
    done = set()
    if out.exists():
        for line in out.read_text().splitlines():
            d = json.loads(line); done.add(key(d["profile"], d["snr"], d["rung"], d["seed"]))
    work = [(p, s, r, seed) for p, s, rr in POINTS for r in rr for seed in SEEDS
            if key(p, s, r, seed) not in done]
    def one(w):
        p, s, r, seed = w
        res = subprocess.run([sys.executable, "-I", str(HERE / "ionos_frames.py"), "--bw", "500", "--dense500", "--genie",
            "--rung", str(r), "--profile", p, "--snr", str(s), "--payloads", "60", "--per-tx", "6",
            "--copies", "3", "--gap", "2.6", "--seed", str(seed)], capture_output=True, text=True)
        return res.stdout.strip().splitlines()[-1] if res.returncode == 0 else None
    with ThreadPoolExecutor(jobs) as ex, out.open("a") as f:
        for line in ex.map(one, work):
            if line: f.write(line + "\n"); f.flush()

main()
