#!/usr/bin/env bash
# Run from the DnaCalc root. Arguments: folder with workbook-fuzz, optional path to xtask.
set -eu
bin=${1:-target/debug}
compare=${2:-$bin/xtask}
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT
mkdir -p "$out"/{a,b,changed} "$out"/runs/{one,two}/values
echo '{"system":"linux-x64","broken":[]}' > "$out/runs/one/system.json"
echo '{"system":"control","broken":[]}' > "$out/runs/two/system.json"
book() {
    cat > "$out/$1/scenario.json" <<JSON
{"format":"dnacalc-engine-scenario/1","case":"$2",
 "workbook":{"sheets":[{"name":"Data","cells":{"A1":$3,"B1":"=A1*3","C1":"=B1+1"}}]},
 "steps":[["set","Data!A1",$4],["undo"],["redo"]]}
JSON
}
book a sales 2 5
book b stock 8 9
book changed sales 2 6
a=$out/a/scenario.json
b=$out/b/scenario.json
cp "$a" "$out/sales.json"
values() {
    local dest=$out/runs/$1/values/fuzzer.tsv
    shift
    "$bin/workbook-fuzz" values "$@" --count 0 --out "$dest"
    test "$(wc -l < "$dest")" = "$((13 * $#))"
    grep 'Data!C1' "$dest" | cut -f2 | cut -d' ' -f1 | paste -sd' '
}
failed=0
check() {
    local code=0
    "$compare" systems compare "$out/runs" --out "$out/$1" > /dev/null || code=$?
    printf '%s (exit %s): ' "$1" "$code"
    grep '^| fuzzer ' "$out/$1/summary.md"
    if ! jq -e ".passed == $2" "$out/$1/result.json" >/dev/null; then failed=1; fi
}
values one "$out/sales.json" "$b"
values two "$out/sales.json" "$b"
check identical true
values two "$b"
check distinct_names false
values one "$a" "$b"
check omitted false
values two "$out/changed/scenario.json" "$b"
check changed false
exit "$failed"
