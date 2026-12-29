#!/usr/bin/env bash
# From the DnaCalc root on Linux. Give the folder containing model-drive and libdnacalc.so.
set -eu
bin=${1:-target/debug}
driver="$bin/model-drive"
lib="$bin/libdnacalc.so"
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT
cp crates/calc-host/tests/fixtures/uncalculated/xlsxwriter.xlsx "$out/book.xlsx"
cat > "$out/total.drive.json" <<'JSON'
{"format":"dnacalc-drive/1","case":"total","workbook":"book.xlsx",
 "each":[["ramp","Sheet1!A1",5,1,2],["read","Sheet1!B1"]],"whole":["Sheet1!B1"]}
JSON
run() {
    "$driver" run "$out/total.drive.json" --route lib --library "$1" --out "$out/$2"
}
run "$lib" reference
run "$lib" reused
cat "$out/reference/total.answers.tsv"
grep -Fxq $'before\tSheet1!B1\tn:4018000000000000' "$out/reference/total.answers.tsv"
grep -Fxq $'after\tSheet1!B1\tn:402e000000000000' "$out/reference/total.answers.tsv"
"$driver" compare "$out/reference" "$out/reused"

for folder in new reused; do
    code=0
    run "$out/unavailable.so" "$folder" || code=$?
    test "$code" = 1
    jq -e '.runs | length == 1 and (.[0].failed | length > 0)' "$out/$folder/total.times.json" >/dev/null
    code=0
    "$driver" compare "$out/reference" "$out/$folder" || code=$?
    echo "$folder: failed run, comparison exit $code"
    if test "$code" = 0; then
        echo "A run with no answers passed comparison" >&2
        exit 1
    fi
done
