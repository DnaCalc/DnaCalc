#!/usr/bin/env bash
# Keep the first edit of two recorded chains. The second has one more array.
set -eu
fixtures=crates/calc-host/tests/fixtures/engine
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT
for n in 32 33; do
    jq '.steps = .steps[:1]' "$fixtures/gc-wave-backward-$n/scenario.json" > "$out/$n.json"
done

cargo build --locked -p workbook-cases --bin workbook-fuzz --target-dir "${CARGO_TARGET_DIR:-target}"
fuzz="${CARGO_TARGET_DIR:-target}/debug/workbook-fuzz"
"$fuzz" values "$out/32.json" "$out/33.json" --count 0 --out "$out/results"
for n in 32 33; do
    bits=$(jq -er '.states[1].sheets[0].cells.A4' "$fixtures/gc-wave-backward-$n/excel.json")
    grep -F "$n/1/Grid!A4"$'\t'"$bits calculated =A2 " "$out/results"
done
"$fuzz" check "$out/32.json" "$out/33.json" --property fresh
"$fuzz" check "$out/32.json" "$out/33.json" --property modelled
