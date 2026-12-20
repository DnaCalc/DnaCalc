#!/usr/bin/env bash
# One full check of master a night (dc-a5lay). It replaces the keeper loop, which pushed a commit
# and filed a bead every ten minutes. This writes one line to ~/keeper/nightly.tsv and the whole
# output to ~/keeper/nightly/<date>.log. It commits nothing, files nothing and uses no model.
# tools/housekeeping/housekeeping.py reads the line each morning.
#
#   crontab: 0 22 * * * $HOME/keeper/DnaCalc/tools/xtask/nightly-check.sh >/dev/null 2>&1
main() {
    set -u
    export PATH="$HOME/.cargo/bin:$HOME/.local/bin:$PATH"
    export DNACALC_PAINT_PYTHON=/usr/bin/python3
    export CARGO_INCREMENTAL=0   # incremental state filled 34 GB here on 2026-11-13
    root="$HOME/keeper"; mkdir -p "$root/nightly"
    exec 9>"$root/nightly.lock"; flock -n 9 || exit 0
    day=$(date +%F); log="$root/nightly/$day.log"; start=$(date +%s)
    line() {  # result, passed, failed, note
        printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\n' "$day" "$(git rev-parse --short=9 HEAD 2>/dev/null)" "$1" "$2" "$3" \
            "$(( ($(date +%s) - start) / 60 ))" "$4" >>"$root/nightly.tsv"
    }
    [ -s "$root/nightly.tsv" ] || printf 'date\tcommit\tresult\tpassed\tfailed\tminutes\tnote\n' >"$root/nightly.tsv"
    cd "$root/DnaCalc" || exit 1
    free=$(df --output=avail -BG / | tail -1 | tr -dc 0-9)
    if [ "$free" -lt 30 ]; then line skipped 0 0 "only $free GB free"; exit 0; fi
    if ! git pull --no-rebase -q >"$log" 2>&1; then line error 0 0 'git pull failed'; exit 0; fi
    nice -n 10 timeout 5h cargo xtask check --all >>"$log" 2>&1
    code=$?
    passed=$(grep -Eo 'test result: [a-zA-Z]+\. [0-9]+ passed' "$log" | awk '{n += $4} END {print n + 0}')
    failed=$(grep -c '^CHECK failed' "$log")
    case $code in 0) result=green ;; 124) result=error ;; *) result=red ;; esac
    note=$(grep -m3 '^CHECK failed' "$log" | cut -c14-90 | tr '\n\t' '; ')
    [ "$code" -eq 124 ] && note='stopped after 5 hours'
    line "$result" "$passed" "$failed" "${note:--}"
    rm -rf "$root/DnaCalc/target"   # this clone's own build output, 16-45 GB; the host has little room
    find "$root/nightly" -name '*.log' -mtime +30 -delete
}
main "$@"; exit
