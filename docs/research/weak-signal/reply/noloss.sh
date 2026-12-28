#!/usr/bin/env bash
# SPDX-License-Identifier: MIT OR Apache-2.0
# Study 3's no-loss sets (03-reply.md §9 step 4; the method's §4), one arm and one part.
# Usage: noloss.sh ARM PART   (ARM: off | r1 | l15 | r1,l15; PART: speed | typical | short | survival | weakshort
#   | rerun:SCENARIO, the method's §4 rerun: 10 fresh draws, variants 20-29, seed + 20000 ...)
# Results go to /mnt/project-files/weak-signal/study3-harness/noloss/<arm>-<part>/ with DONE.
set -euo pipefail
arm=$1; part=$2
root=$(git -C "$(dirname "$0")" rev-parse --show-toplevel)
case $arm in *l15*) daemon=aetherd-ws3b; sum=faa3765499e2cf7ce3cf65a9b6d2eb6a13c551eddb5bdcaa0d9bc470c1d465fa ;;
  *) daemon=aetherd-ws3; sum=839cb8fb9406f4f57414b1a9f2affda047c4b643f5989db3c697440a4b97048b ;; esac
mkdir -p /home/user/study3-bin; bin=/home/user/study3-bin/$daemon
cp /mnt/project-files/weak-signal/study3-harness/bin/$daemon "$bin"; chmod +x "$bin"
echo "$sum  $bin" | sha256sum -c -
(cd "$root/bench/arsfi/ionos-stream" && cargo build --release -q)
name=${arm//,/+}-${part//:/-}; name=${name%.toml}; name=${name//\//-}
work=/home/user/study3-h/noloss/$name; out=/mnt/project-files/weak-signal/study3-harness/noloss/$name
rm -rf "$work"; mkdir -p "$work" "$out"; rm -f "$out/DONE"
if [ "$arm" = off ]; then unset AETHER_WS3; else export AETHER_WS3=$arm; fi
cd "$root"; s=bench/scenarios; r=$s/rate5
case $part in
  speed) uv run python bench/arsfi/link_speed.py --out "$work" --daemon "$bin" --seeds 5 --jobs 2 \
           | tee "$out/summary.txt" ;;
  typical) uv run python tools/session_matrix.py --daemon "$bin" --out "$work" --csv "$work/results.csv" \
           --jobs 3 --seeds 10 $r/40m-strong-moderate-mail-2300.toml $r/40m-strong-good-mail-2300.toml \
           $r/30m-weak-qsb-reply-2300.toml $r/80m-strong-qsb-mail-2300.toml \
           $r/80m-strong-deep-fades-mail-2300.toml $s/80m-weak-wide-test-2300.toml \
           $s/20m-dx-moderate-2300.toml $s/80m-steady-mail-2300.toml | tee "$out/summary.txt" ;;
  short) uv run python tools/session_matrix.py --daemon "$bin" --out "$work" --csv "$work/results.csv" \
           --jobs 3 --seeds 10 $s/40m-winlink-exchange-2300.toml $r/30m-weak-qsb-reply-2300.toml \
           $s/40m-wle-p2p-500.toml $s/80m-varac-chat-and-ping-500.toml | tee "$out/summary.txt" ;;
  survival) uv run python tools/session_matrix.py --daemon "$bin" --out "$work" --csv "$work/results.csv" \
           --jobs 3 --seeds 3 $s/quick-awgn-2300.toml $s/40m-good-throughput-2300.toml \
           $s/15m-equatorial-flutter-2300.toml $s/40m-rtty-contest-2300.toml \
           $s/40m-moderate-2300-vara-qrm.toml $s/20m-long-path-echo-2300.toml \
           $s/80m-band-closes-2300.toml | tee "$out/summary.txt" ;;
  weakshort) uv run python tools/session_matrix.py --daemon "$bin" --out "$work" --csv "$work/results.csv" \
           --jobs 3 --seeds 10 docs/research/weak-signal/reply/scenarios/weak-winlink-*.toml \
           | tee "$out/summary.txt" ;;
  rerun:*) sc=${part#rerun:}
           seq 20 29 | xargs -P 3 -I K uv run python tools/session_matrix.py --daemon "$bin" \
             --out "$work" --csv "$work/r-K.csv" --variant K "$sc" > "$out/summary.txt" 2>&1
           python3 -c 'import csv,glob,sys; fs=sorted(glob.glob(sys.argv[1]+"/r-*.csv")); rows=[r for f in fs for r in csv.DictReader(open(f))]; w=csv.DictWriter(open(sys.argv[1]+"/results.csv","w",newline=""),fieldnames=list(rows[0])); w.writeheader(); w.writerows(rows)' "$work" ;;
esac
cp "$work"/results.csv "$out/" 2>/dev/null || true
tar czf "$out/sidecars.tar.gz" -C "$work" --exclude='*.wav' .
date -u > "$out/DONE"
