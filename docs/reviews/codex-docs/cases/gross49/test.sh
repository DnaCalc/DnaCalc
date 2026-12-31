set -e
office=(--addin manifest.xml --macro-level guarded)
dnacalc set book.xlsx B2 '=FIRST.GROSS(100)' --out price.xlsx "${office[@]}" --json >price.log
dnacalc set book.xlsx B2 '=IFERROR(FIRST.GROSS(B1),B1)' --out fallback.xlsx "${office[@]}" --json >fallback.log
dnacalc set book.xlsx B2 '=B1*1.15' --out plain.xlsx --json >plain.log
for x in price fallback plain; do
 dnacalc recalc "$x.xlsx" --out "$x-copy.xlsx" "${office[@]}" --json >"$x.recalc"
 for f in "$x" "$x-copy"; do
  sha256sum "$f.xlsx" > "$f.sha"
  dnacalc get "$f.xlsx" B2 B4 "${office[@]}" --json > "$f.get"
  dnacalc diff "$f.xlsx" "${office[@]}" --json > "$f.diff"
  for ext in pdf png; do
   dnacalc print "$f.xlsx" --out "$f.$ext" "${office[@]}" --json > "$f.$ext.log"
  done
  sha256sum --check "$f.sha"
 done
done
