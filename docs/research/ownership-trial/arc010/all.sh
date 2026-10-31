#!/bin/sh
cd /tmp/arc010/work
export CARGO_TARGET_DIR=/tmp/arc010/work-target
for a in '-p goport_core --lib' '-p goport_core --lib --tests' '-p ts_goport --all-targets --tests --bins' '-p ts_goport --test go_baselines'; do
  python3 /tmp/arc010/tools/cxmod3.py "$a" 400 > /tmp/arc010/cx.log 2>&1
  tail -1 /tmp/arc010/cx.log | cut -c1-200
  tail -1 /tmp/arc010/cx.log | grep -q 'fixed point' || { echo "STOP at: $a"; exit 1; }
done
echo ALLDONE
