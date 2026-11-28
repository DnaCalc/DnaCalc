#!/bin/bash
# usage: run2.sh testname in out
cd /home/koderbot/projects/DnaCalc/DnaCalc-lb1 && SCRATCH_IN="$2" SCRATCH_OUT="$3" CARGO_BUILD_JOBS=5 CARGO_PROFILE_DEV_DEBUG=0 timeout 900 cargo test -q -p calc-func --lib "$1" -- --ignored 2>&1 | grep -E "^error|test result|panicked|^  -->|cannot find|unresolved|private" | head -30
