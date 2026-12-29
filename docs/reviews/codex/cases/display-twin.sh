#!/usr/bin/env bash
# Keep just the rounded number (or its control) and its neighbour, with no edits.
set -eu
fixtures=crates/calc-host/tests/fixtures/engine
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT
property=${1:-displays}
case "$property" in
    displays) cases=(finite ordinary cached) ;;
    explained) cases=(finite ordinary fullfirst) ;;
    *) echo "usage: $0 [displays|explained]" >&2; exit 2 ;;
esac
for case in "${cases[@]}"; do
    jq --arg property "$property" '
        {format,case,workbook:{sheets:[.workbook.sheets[0] | {name,cells}]},steps:[]}
        | if $property == "explained" then
              .workbook.sheets[0].cells |= {C2,D3} | .steps = [["calculate-full"]]
          else .workbook.sheets[0].cells |= {C2,C3} end' \
        "$fixtures/ms-dbedit-$case/scenario.json" > "$out/$case.json"
done
if [[ $property == explained ]]; then
    jq '.workbook.sheets[0].cells.D3 = "=C2"' "$out/fullfirst.json" > "$out/direct.json"
    cases+=(direct)
    jq '.states[1] | {op, cells:.sheets[0].cells}' "$fixtures/ms-dbedit-fullfirst/excel.json"
fi

cargo build --locked -p workbook-cases --bin workbook-fuzz --target-dir "${CARGO_TARGET_DIR:-target}" \
    --config 'profile.dev.package."*".opt-level=0'
fuzz="${CARGO_TARGET_DIR:-target}/debug/workbook-fuzz"
files=()
for case in "${cases[@]}"; do files+=("$out/$case.json"); done
"$fuzz" values "${files[@]}" --count 0 --out "$out/results"
cat "$out/results"
"$fuzz" check "${files[@]}" --property "$property"
