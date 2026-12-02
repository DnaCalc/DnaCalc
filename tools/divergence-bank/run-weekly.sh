#!/usr/bin/env bash
# Weekly firehorse run of the divergence bank (dc-a1r06): every registered divergence case this
# host can run, through `cargo xtask accept --bank` (no other tool). Not part of any per-commit
# check. Logs go to ~/codex-runs/divergence-bank/<UTC stamp>.log; the last line is the result.
# Usage: tools/divergence-bank/run-weekly.sh [<clone dir>]   (default: the clone this file is in)
set -u
clone="${1:-$(cd "$(dirname "$0")/../.." && pwd)}"
logdir="$HOME/codex-runs/divergence-bank"
mkdir -p "$logdir"
log="$logdir/$(date -u +%Y%m%d-%H%M).log"
free_kb=$(df -Pk "$clone" | awk 'NR==2 {print $4}')
if [ "$free_kb" -lt 20971520 ]; then
  echo "SKIPPED: under 20 GB free ($free_kb KB); the bank starts a build" | tee "$log"
  exit 3
fi
cd "$clone" || exit 2
{
  git pull --no-rebase
  export CARGO_BUILD_JOBS=6 CARGO_PROFILE_DEV_DEBUG=0
  timeout 7000 cargo xtask accept --bank --require-all
  echo "EXIT $?"
} >"$log" 2>&1
tail -n 1 "$log"
