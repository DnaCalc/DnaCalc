set -eu
opts=(--addin "$PWD/objects.xll" --macro-level unguarded --json)
dnacalc recalc quote.xlsx --out priced.xlsx "${opts[@]}" >recalc.json
dnacalc get priced.xlsx E2 F2 G2 H2 E3 F3 G3 H3 "${opts[@]}" >formulas.json
for src in F2 G2 F3; do
    text=$(jq -er --arg cell "Sheet1!$src" '.cells[] | select(.cell == $cell) | .value.value' formulas.json)
    echo "$src  ${#text} characters ending in ${text: -12}"
    dnacalc set priced.xlsx G6 "$text" --out "$src.xlsx" "${opts[@]}" >"$src-set.json"
    dnacalc get "$src.xlsx" E6 F6 G6 H6 "${opts[@]}" >"$src-get.json"
    jq -c '[.cells[].value.value]' "$src-get.json"
    dnacalc diff "$src.xlsx" "${opts[@]}" >"$src-diff.json"
    dnacalc print "$src.xlsx" --out "$src-direct.pdf" "${opts[@]}" >"$src-direct.json" || test $? = 2
    labels=()
    for ref in F2 F3; do
        label=$(jq -er --arg cell "Sheet1!$ref" '.cells[] | select(.cell == $cell) | .value.value' formulas.json)
        labels+=("Sheet1!$ref" "'$label")
    done
    dnacalc set "$src.xlsx" "${labels[@]}" --out "$src-print.xlsx" --json >"$src-print.json"
    dnacalc diff "$src-print.xlsx" --json >"$src-plain.json"
    dnacalc print "$src-print.xlsx" --sheet Sheet1 --out "$src.pdf" --json >"$src-pdf.json"
    dnacalc print "$src-print.xlsx" --sheet Sheet1 --out "$src.png" --json >"$src-png.json"
done
