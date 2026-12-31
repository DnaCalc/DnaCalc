set -e
gross=(--addin manifest.xml --macro-level guarded --json)
rows=(F3 '=ROUND(FIRST.GROSS(D3)*$B$3,2)' F4 '=ROUND(FIRST.GROSS(D4)*$B$3,2)' F5 '=ROUND(FIRST.GROSS(D5)*$B$3,2)')
dnacalc set book.xlsx B2 '=FIRST.GROSS(100)' --out sample.xlsx "${gross[@]}"
dnacalc set book.xlsx B2 '=FIRST.GROSS(B1)' "${rows[@]}" --out direct.xlsx "${gross[@]}"
dnacalc set book.xlsx B2 '=IFERROR(FIRST.GROSS(B1),B1)' "${rows[@]}" --out fallback.xlsx "${gross[@]}"
dnacalc set book.xlsx B2 '=B1*1.15' "${rows[@]}" --out basic.xlsx "${gross[@]}"
for name in sample direct fallback basic; do
    dnacalc recalc "$name.xlsx" --out "new-$name.xlsx" "${gross[@]}" >"$name-recalc.json"
    for file in "$name.xlsx" "new-$name.xlsx"; do
        dnacalc get "$file" B2 B4 E2 D3 E3 F3 D4 E4 F4 D5 E5 F5 "${gross[@]}" >"$file.json"
        dnacalc diff "$file" "${gross[@]}" >"$file.diff"
    done
done
