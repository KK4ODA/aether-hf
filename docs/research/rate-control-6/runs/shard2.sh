#!/bin/bash
# SPDX-License-Identifier: MIT OR Apache-2.0
# Rate review 6, round 2's screen (05-round2.md §4): one shard of it.
#
#   bash docs/research/rate-control-6/runs/shard2.sh N      (N = 1..4)
#
# Run from a checkout of branch claude/rate-review-6 at the commit the request names, after
# `uv sync`; the commit is written beside the results. It copies the two daemons from the project files, checks their SHA-256, runs the
# equivalence cell first (beta.25, MPP, draws 0-5; every draw must deliver and the aggregate must
# be within 5 % of 1,706 B/min), then its share of the screen, two runs at a time. Each finished
# cell is copied to the project files at once; run it again after an interruption and it skips
# what is done. Detach it: setsid nohup bash .../shard.sh N > shardN.out 2>&1 &
set -u
N=${1:?shard number 1..4}
REPO=$(cd "$(dirname "$0")/../../../.." && pwd)
PF=/mnt/project-files/rate-review-6
BIN=$PF/bin
OUT=$PF/screen2/shard$N
WORK=${RR6_WORK:-$HOME/rr6-r2-shard$N}
mkdir -p "$WORK" "$OUT"
cd "$REPO" || exit 1
git rev-parse HEAD >"$OUT/commit.txt"
(cd bench/arsfi/ionos-stream && cargo build --release --locked -q) || exit 3
nproc >"$OUT/cores.txt"

B25_SHA=12a13d60b358efbf3025c5a44922bce3b0b297658d77b4ea2d0f2e60a604e381
RR6_SHA=$(awk '/aetherd-r2/ {print $1}' "$BIN/SHA256SUMS")
for d in aetherd-b25 aetherd-r2; do
    [ -x "$WORK/$d" ] || { cp "$BIN/$d" "$WORK/$d" && chmod +x "$WORK/$d"; }
done
echo "$B25_SHA  $WORK/aetherd-b25" | sha256sum -c - || exit 2
echo "$RR6_SHA  $WORK/aetherd-r2" | sha256sum -c - || exit 2

# cell NAME DAEMON SWITCH CHANNEL VARIANTS: one cell, skipped when its copy is already there
cell() {
    local name=$1 daemon=$2 switch=$3 channel=$4 variants=$5
    local want
    want=$(($(tr -cd , <<<"$variants" | wc -c) + 1))
    if [ -f "$OUT/$name/results.csv" ] && [ $(($(wc -l <"$OUT/$name/results.csv") - 1)) -ge "$want" ]; then
        return
    fi
    rm -rf "${WORK:?}/runs/$name"
    mkdir -p "$WORK/runs"
    AETHER_RR6=$switch uv run python bench/arsfi/link_weak.py --out "$WORK/runs/$name" \
        --daemon "$WORK/$daemon" --variant "$variants" --jobs 2 --reference ofdm --back ofdm \
        --only "$channel" >"$WORK/runs/$name.log" 2>&1
    mkdir -p "$OUT/$name"
    cp "$WORK/runs/$name/results.csv" "$OUT/$name/" 2>/dev/null
    cp "$WORK/runs/$name.log" "$OUT/$name.log"
    tail -1 "$WORK/runs/$name.log"
}

cell equiv-b25-MPP aetherd-b25 "" MPP 0,1,2,3,4,5
# the equivalence cell must have delivered all six draws, or nothing after it means anything
if ! uv run python - "$OUT/equiv-b25-MPP/results.csv" <<'PY'
import csv, sys
rows = list(csv.DictReader(open(sys.argv[1])))
sys.exit(0 if len(rows) >= 6 and all(r.get("pass") == "True" for r in rows) else 1)
PY
then
    echo "equivalence cell failed: see $OUT/equiv-b25-MPP.log" | tee "$OUT/FAILED"
    exit 4
fi
# 140 runs: D, E and F on MPP and MPG, draws 0-19, and beta.25 on draws 10-19 (its 0-9 are
# round 1's); about 35 a shard after the equivalence cell
A10="0,1,2,3,4,5,6,7,8,9"; B10="10,11,12,13,14,15,16,17,18,19"
case $N in
1)
    cell D-MPP-1 aetherd-r2 d MPP $A10
    cell D-MPP-2 aetherd-r2 d MPP $B10
    cell D-MPG-1 aetherd-r2 d MPG $A10
    cell b25-MPP-2a aetherd-b25 "" MPP 10,11,12,13,14
    ;;
2)
    cell D-MPG-2 aetherd-r2 d MPG $B10
    cell E-MPP-1 aetherd-r2 e MPP $A10
    cell E-MPP-2 aetherd-r2 e MPP $B10
    cell b25-MPP-2b aetherd-b25 "" MPP 15,16,17,18,19
    ;;
3)
    cell E-MPG-1 aetherd-r2 e MPG $A10
    cell E-MPG-2 aetherd-r2 e MPG $B10
    cell F-MPP-1 aetherd-r2 de MPP $A10
    cell b25-MPG-2a aetherd-b25 "" MPG 10,11,12,13,14
    ;;
4)
    cell F-MPP-2 aetherd-r2 de MPP $B10
    cell F-MPG-1 aetherd-r2 de MPG $A10
    cell F-MPG-2 aetherd-r2 de MPG $B10
    cell b25-MPG-2b aetherd-b25 "" MPG 15,16,17,18,19
    ;;
*)
    echo "no shard $N" >&2
    exit 1
    ;;
esac
echo done >"$OUT/DONE"
