set -eu
opts=(--addin "$PWD/objects.xll" --macro-level unguarded --json)
dnacalc recalc depots.xlsx --out costs.xlsx "${opts[@]}" >calc.json
dnacalc get costs.xlsx 'Sheet1!C2' 'Sheet1!C3' 'Sheet1!D3' 'Sheet1!C4' "'南'!B2" "'W'!B2" "${opts[@]}" >rates.json
jq -c '.cells[]|[.cell,.formula,.value]' rates.json
for src in C3 D3 C4; do
    text=$(jq -er --arg cell "Sheet1!$src" '.cells[] | select(.cell == $cell) | .value.value' rates.json)
    dnacalc set costs.xlsx 'Sheet1!C7' "$text" --out "$src.xlsx" "${opts[@]}" >"$src-set.json"
    dnacalc get "$src.xlsx" 'Sheet1!B7' 'Sheet1!C7' 'Sheet1!D7' "${opts[@]}" >"$src-get.json"
    jq -c '[.cells[].value.value]' "$src-get.json"
    dnacalc diff "$src.xlsx" "${opts[@]}" >"$src-diff.json"
    dnacalc print "$src.xlsx" --out "$src-direct.pdf" "${opts[@]}" >"$src-direct.json" || test $? = 2
    labels=()
    for ref in C2 C3 C4; do
        label=$(jq -er --arg cell "Sheet1!$ref" '.cells[] | select(.cell == $cell) | .value.value' rates.json)
        labels+=("Sheet1!$ref" "'$label")
    done
    dnacalc set "$src.xlsx" "${labels[@]}" --out "$src-print.xlsx" --json >"$src-print.json"
    dnacalc diff "$src-print.xlsx" --json >"$src-plain.json"
    dnacalc print "$src-print.xlsx" --sheet Sheet1 --out "$src.pdf" --json >"$src-pdf.json"
    dnacalc print "$src-print.xlsx" --sheet Sheet1 --out "$src.png" --json >"$src-png.json"
done
