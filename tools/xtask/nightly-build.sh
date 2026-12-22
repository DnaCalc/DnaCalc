#!/bin/bash
# Starts the nightly build (tools/xtask/src/nightly.rs) from cron on dna-koderbot:
#   0 22 * * * $HOME/nightly-build/DnaCalc/tools/xtask/nightly-build.sh
# It only sets what cron leaves out and pulls, so that the build which runs is master's own.
main() {
    export PATH="$HOME/.cargo/bin:$HOME/.local/bin:$HOME/.npm-global/bin:/snap/bin:$PATH"
    export DNACALC_PAINT_PYTHON=/usr/bin/python3 CARGO_INCREMENTAL=0
    export CHROMEDRIVER=/snap/bin/chromium.chromedriver GECKODRIVER=/snap/bin/geckodriver
    export DNACALC_AGENT_LOG="dna-koderbot:$HOME/nightly-build/logs"
    cd "$HOME/nightly-build/DnaCalc" || exit 1
    mkdir -p ../logs
    { git pull --no-rebase --no-edit -q; nice -n 10 timeout 8h cargo xtask nightly "$@"; } \
        >"../logs/$(date +%F).log" 2>&1
    find ../logs -type f -mtime +30 -delete
}
main "$@"; exit
