#!/bin/bash
# usage: run.sh in out
cd /home/koderbot/projects/DnaCalc/DnaCalc-lb1 && SCRATCH_IN="$1" SCRATCH_OUT="$2" CARGO_BUILD_JOBS=5 CARGO_PROFILE_DEV_DEBUG=0 timeout 900 cargo test -q -p calc-func --lib lb1_scratch_probe -- --ignored 2>&1 | grep -v "^warning\|^ *|\|^ *-->\|^ *=\|^$\|^ *[0-9]* |" | tail -8
