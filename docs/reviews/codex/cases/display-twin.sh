#!/usr/bin/env bash
# Reduce the recorded workbooks to one formula and, for a display or reader, its neighbour.
set -eu
fixtures=crates/calc-host/tests/fixtures/engine
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT
property=${1:-displays}
case "$property" in
    displays) cases=(finite ordinary cached) ;;
    explained) cases=(finite ordinary fullfirst) ;;
    save|loaded|tiny-bars) cases=(1021 1022) ;;
    tiny-if) cases=(at below inline) ;;
    *) echo "usage: $0 [displays|explained|save|loaded|tiny-bars|tiny-if]" >&2; exit 2 ;;
esac
for case in "${cases[@]}"; do
    if [[ $property == tiny-if ]]; then
        jq --arg variant "$case" '
            (if $variant == "at" then "1.0625" else "(1.0625-2^-52)" end) as $factor
            | ($factor + "*2^-1022-2^-1022") as $test
            | {format,case:$variant,workbook:{sheets:[.workbook.sheets[0] | {name,cells:
                (if $variant == "inline" then {C3:(.cells.C3|sub("B1";$test))}
                 else {B1:("="+$test),C3:.cells.C3} end)}]},steps:[]}' \
            "$fixtures/ms-dep-threshold/scenario.json" > "$out/$case.json"
        continue
    fi
    if [[ $case == 1021 || $case == 1022 ]]; then
        jq --arg exponent "$case" --arg property "$property" '
            {format,case:(.case+"-"+$exponent),workbook:{sheets:[.workbook.sheets[0] | {name,cells:{B1:(.cells.B1|gsub("1022";$exponent))}}]},steps:[]}
            | if $property == "tiny-bars" then .workbook.sheets[0].cells.B2 = 0 else . end' \
            "$fixtures/ms-reopen-fresh/scenario.json" > "$out/$case.json"
        continue
    fi
    jq --arg property "$property" '
        {format,case,workbook:{sheets:[.workbook.sheets[0] | {name,cells}]},steps:[]}
        | if $property == "explained" then
              .workbook.sheets[0].cells |= {C2,D3} | .steps = [["calculate-full"]]
          else .workbook.sheets[0].cells |= {C2,C3} end' \
        "$fixtures/ms-dbedit-$case/scenario.json" > "$out/$case.json"
done
if [[ $property == tiny-bars ]]; then property=displays; fi
if [[ $property == explained ]]; then
    jq '.workbook.sheets[0].cells.D3 = "=C2"' "$out/fullfirst.json" > "$out/direct.json"
    cases+=(direct)
    jq '.states[1] | {op, cells:.sheets[0].cells}' "$fixtures/ms-dbedit-fullfirst/excel.json"
fi
if [[ $property == tiny-if ]]; then property=explained; fi

cargo build --locked -p workbook-cases --bin workbook-fuzz --target-dir "${CARGO_TARGET_DIR:-target}" \
    --config 'profile.dev.package."*".opt-level=0'
fuzz="${CARGO_TARGET_DIR:-target}/debug/workbook-fuzz"
files=()
for case in "${cases[@]}"; do files+=("$out/$case.json"); done
"$fuzz" values "${files[@]}" --count 0 --out "$out/results"
cat "$out/results"
"$fuzz" check "${files[@]}" --property "$property"
