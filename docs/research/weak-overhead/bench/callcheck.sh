#!/usr/bin/env bash
cd /home/user/aether-hf
bin=/home/user/s2c/aetherd-2c
for arm in off on; do
  if [ $arm = on ]; then export AETHER_LAYOUT=d12; else unset AETHER_LAYOUT; fi
  uv run python /home/user/s2tools/speed_calls.py N4ABC KD9QRS --out /home/user/s2c/runs/callcheck-$arm --daemon $bin --seeds 3 --jobs 3 --only WGN > /home/user/s2c/runs/callcheck-$arm.log 2>&1
done
date -u > /home/user/s2c/runs/callcheck.DONE
