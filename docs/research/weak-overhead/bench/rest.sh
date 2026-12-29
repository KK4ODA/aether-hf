#!/usr/bin/env bash
# Study 2 §9.2 steps 4, 5 and 3 with AETHER_WS2=d12; each part skipped once its DONE exists.
set -uo pipefail
export AETHER_WS2=d12
bin=/home/user/s2runs/aetherd-ws2
echo "31f74bf28d114dab76dbfb9cb9ddf6c2a306d29f2e61ea9f7a199509faa4f5f1  $bin" | sha256sum -c - || exit 1
root=/home/user/aether-hf; cd "$root"; s=bench/scenarios; r=$s/rate5
(cd bench/arsfi/ionos-stream && cargo build --release -q)
for part in peak speed typical short survival weakshort pp; do
  work=/home/user/s2runs/$part; out=/mnt/project-files/weak-signal/study2-harness/$part
  [ -f "$out/DONE" ] && continue
  rm -rf "$work"; mkdir -p "$work" "$out"
  case $part in
    peak) uv run python bench/arsfi/link_weak.py --out "$work" --daemon "$bin" --seeds 20 --jobs 3 --reference tone --back tone ;;
    speed) uv run python bench/arsfi/link_speed.py --out "$work" --daemon "$bin" --seeds 5 --jobs 2 ;;
    typical) uv run python tools/session_matrix.py --daemon "$bin" --out "$work" --csv "$work/results.csv" \
           --jobs 3 --seeds 10 $r/40m-strong-moderate-mail-2300.toml $r/40m-strong-good-mail-2300.toml \
           $r/30m-weak-qsb-reply-2300.toml $r/80m-strong-qsb-mail-2300.toml \
           $r/80m-strong-deep-fades-mail-2300.toml $s/80m-weak-wide-test-2300.toml \
           $s/20m-dx-moderate-2300.toml $s/80m-steady-mail-2300.toml ;;
    short) uv run python tools/session_matrix.py --daemon "$bin" --out "$work" --csv "$work/results.csv" \
           --jobs 3 --seeds 10 $s/40m-winlink-exchange-2300.toml $r/30m-weak-qsb-reply-2300.toml \
           $s/40m-wle-p2p-500.toml $s/80m-varac-chat-and-ping-500.toml ;;
    survival) uv run python tools/session_matrix.py --daemon "$bin" --out "$work" --csv "$work/results.csv" \
           --jobs 3 --seeds 3 $s/quick-awgn-2300.toml $s/40m-good-throughput-2300.toml \
           $s/15m-equatorial-flutter-2300.toml $s/40m-rtty-contest-2300.toml \
           $s/40m-moderate-2300-vara-qrm.toml $s/20m-long-path-echo-2300.toml \
           $s/80m-band-closes-2300.toml ;;
    weakshort) uv run python tools/session_matrix.py --daemon "$bin" --out "$work" --csv "$work/results.csv" \
           --jobs 3 --seeds 10 /home/user/s2tools/scen/weak-winlink-*.toml ;;
    pp) for p in "MPG -1.18" "MPP -0.99"; do set -- $p
          uv run python bench/arsfi/link_weak.py --out "$work/$1" --daemon "$bin" --seeds 20 --jobs 3 \
            --reference ofdm --back ofdm --only $1 --snr $2; done ;;
  esac > "$out/summary.txt" 2>&1
  cp "$work"/results.csv "$out/" 2>/dev/null || true
  tar czf "$out/sidecars.tar.gz" -C "$work" --exclude='*.wav' . 2>/dev/null
  date -u > "$out/DONE"
done
