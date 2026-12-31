set -eu
calc() {
    dnacalc "$@" --addin FirstAddIn.xll --macro-level unguarded --json
}
calc get fallback.xlsx B2 B4 > default.json
calc get fallback.xlsx B2 B4 --wait 60 > long.json
calc set book.xlsx B2 '=IFNA(SLOW_TWICE(B1),B1)' --wait 5 --out ifna.xlsx > ifna.json
calc set book.xlsx B5 '=SLOW_TWICE(B1)' B2 '=IFERROR(B5,B1)' --wait 5 --out helper.xlsx > helper.json
calc set fallback.xlsx B5 '=SLOW_TWICE(B1)' --wait 5 --out extra.xlsx > extra.json
for mode in ifna helper extra; do
    calc get "$mode.xlsx" B2 B4 B5 --wait 5 >"$mode-cells.json"
    calc print "$mode.xlsx" --out "$mode.pdf" --wait 5 >"$mode-paper.json"
done
