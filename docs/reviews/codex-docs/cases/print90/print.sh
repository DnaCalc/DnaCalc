set -eu
opts=(--addin "$PWD/objects.xll" --macro-level unguarded --json)
dnacalc set receipt.xlsx B6 '=FORMULA_OF("B5")' --out sample.xlsx "${opts[@]}" >set.json
dnacalc recalc sample.xlsx --out again.xlsx "${opts[@]}" >recalc.json
dnacalc set receipt.xlsx B6 '=FORMULATEXT(B5)' --out sheet.xlsx "${opts[@]}" >sheet.json
for book in receipt sample again sheet; do
    dnacalc diff "$book.xlsx" "${opts[@]}" >"$book-diff.json"
    dnacalc get "$book.xlsx" B5 B6 "${opts[@]}" >"$book-get.json"
    for fmt in pdf png; do
        code=0
        dnacalc print "$book.xlsx" --out "$book.$fmt" "${opts[@]}" >"$book-$fmt.json" || code=$?
        echo "$book $fmt $code"
    done
done
