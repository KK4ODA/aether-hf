#!/usr/bin/env bash
# SPDX-License-Identifier: MIT OR Apache-2.0
# Study 3's harness A/B (03-reply.md §9): one arm at one reference, 20 draws a channel on study 1's
# seeds. Usage: harness.sh ARM REF [SEEDS]  (ARM: off | r1 | l16 | r1,l16; REF: a2 | peak)
# Results go to /mnt/project-files/weak-signal/study3-harness/<arm>-<ref>/ with a DONE marker.
set -euo pipefail
arm=$1; ref=$2; seeds=${3:-20}
root=$(git -C "$(dirname "$0")" rev-parse --show-toplevel)
# The project-files mount runs no programs: copy the daemon to local disk first.
mkdir -p /home/user/study3-bin; bin=/home/user/study3-bin/aetherd-ws3
cp /mnt/project-files/weak-signal/study3-harness/bin/aetherd-ws3 "$bin"; chmod +x "$bin"
echo "839cb8fb9406f4f57414b1a9f2affda047c4b643f5989db3c697440a4b97048b  $bin" | sha256sum -c -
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
