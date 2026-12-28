#!/usr/bin/env bash
# SPDX-License-Identifier: MIT OR Apache-2.0
# Study 3's harness A/B (03-reply.md §9): one arm at one reference, 20 draws a channel on study 1's
# seeds. Usage: harness.sh ARM REF [SEEDS]  (ARM: off | r1 | l15 | r1,l15; REF: a2 | peak)
# Results go to /mnt/project-files/weak-signal/study3-harness/<arm>-<ref>/ with a DONE marker.
set -euo pipefail
arm=$1; ref=$2; seeds=${3:-20}
root=$(git -C "$(dirname "$0")" rev-parse --show-toplevel)
# The project-files mount runs no programs: copy the daemon to local disk first.
# aetherd-ws3 (839cb8fb) carried the wrong 16-frame room; aetherd-ws3b (faa37654) has `l15`
# (03-reply.md §10). With the switch unset both are beta.32.
case $arm in *l15*) daemon=aetherd-ws3b; sum=faa3765499e2cf7ce3cf65a9b6d2eb6a13c551eddb5bdcaa0d9bc470c1d465fa ;;
  *l16*) echo "l16 is withdrawn (03-reply.md §10): use l15" >&2; exit 2 ;;
  *) daemon=aetherd-ws3; sum=839cb8fb9406f4f57414b1a9f2affda047c4b643f5989db3c697440a4b97048b ;; esac
mkdir -p /home/user/study3-bin; bin=/home/user/study3-bin/$daemon
cp /mnt/project-files/weak-signal/study3-harness/bin/$daemon "$bin"; chmod +x "$bin"
echo "$sum  $bin" | sha256sum -c -
(cd "$root/bench/arsfi/ionos-stream" && cargo build --release -q)
name=${arm//,/+}-$ref
work=/home/user/study3-h/$name; out=/mnt/project-files/weak-signal/study3-harness/$name
rm -rf "$work"; mkdir -p "$work" "$out"; rm -f "$out/DONE"
case $ref in a2) refs=(--reference ofdm --back ofdm) ;; peak) refs=(--reference tone --back tone) ;; esac
if [ "$arm" = off ]; then unset AETHER_WS3; else export AETHER_WS3=$arm; fi
cd "$root"
uv run python bench/arsfi/link_weak.py --out "$work" --daemon "$bin" --seeds "$seeds" --jobs 3 \
  "${refs[@]}" | tee "$out/summary.txt"
cp "$work/results.csv" "$out/"
tar czf "$out/sidecars.tar.gz" -C "$work" --exclude='*.wav' .
date -u > "$out/DONE"
