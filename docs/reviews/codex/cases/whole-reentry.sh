#!/usr/bin/env bash
# Reduce the recorded case to its first entry. Compare it to typing the recorded display.
set -eu
case_dir=crates/calc-host/tests/fixtures/engine/wholelines-entered
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT
jq '.workbook.sheets = [{name:"Grid", cells:{}}] | .steps = [.steps[0]]' \
    "$case_dir/scenario.json" > "$out/ends.json"
shown=$(jq -er '.states[1].sheets[0].formulas.C3' "$case_dir/excel.json")
jq --arg shown "$shown" '.steps[0][2] = $shown' "$out/ends.json" > "$out/shown.json"

cargo build --locked -p workbook-cases --bin workbook-fuzz --target-dir "${CARGO_TARGET_DIR:-target}" \
    --config 'profile.dev.package."*".opt-level=0'
fuzz="${CARGO_TARGET_DIR:-target}/debug/workbook-fuzz"
"$fuzz" values "$out/ends.json" "$out/shown.json" --count 0 --out "$out/result"
cat "$out/result"
diff <(sed -n 's,^ends/1/,,p' "$out/result") <(sed -n 's,^shown/1/,,p' "$out/result")
"$fuzz" check "$out/shown.json" --property reentry
"$fuzz" check "$out/ends.json" --property reentry
