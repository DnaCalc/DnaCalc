#!/usr/bin/env bash
# Keep just the rounded number (or its control) and its neighbour, with no edits.
set -eu
fixtures=crates/calc-host/tests/fixtures/engine
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT
for case in finite ordinary cached; do
    jq '{format,case,workbook:{sheets:[{name:"Grid",cells:(.workbook.sheets[0].cells | {C2,C3})}]},steps:[]}' \
        "$fixtures/ms-dbedit-$case/scenario.json" > "$out/$case.json"
done

cargo build --locked -p workbook-cases --bin workbook-fuzz --target-dir "${CARGO_TARGET_DIR:-target}" \
    --config 'profile.dev.package."*".opt-level=0'
fuzz="${CARGO_TARGET_DIR:-target}/debug/workbook-fuzz"
"$fuzz" values "$out"/{finite,ordinary,cached}.json --count 0 --out "$out/results"
cat "$out/results"
"$fuzz" check "$out"/{finite,ordinary,cached}.json --property displays
