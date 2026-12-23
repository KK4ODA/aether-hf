#!/bin/bash
cd /home/user/aether-hf
D=/home/user/rr6/aetherd-b25
R=/home/user/rr6/runs
run() { name=$1; shift; [ -f $R/$name/results.csv ] && [ $(wc -l < $R/$name/results.csv) -gt 6 ] && return; uv run python bench/arsfi/link_weak.py --out $R/$name --daemon $D --seeds 6 --jobs 2 --reference ofdm --back ofdm "$@" > $R/$name.log 2>&1; }
mkdir -p $R
run MPP-free --only MPP
run MPP-p9 --only MPP --pin 9
run MPP-p10 --only MPP --pin 10
run MPP-p8 --only MPP --pin 8
run MPP-p11 --only MPP --pin 11
run MPP-p7 --only MPP --pin 7
run MPG-free --only MPG
run MPG-p9 --only MPG --pin 9
run MPG-p10 --only MPG --pin 10
run MPG-p8 --only MPG --pin 8
echo done > $R/ALL-DONE
