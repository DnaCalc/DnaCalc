set -eu
for book in prices costs start empty; do
    dnacalc text "$book.xlsx" >"$book.txt"
    dnacalc run "$book.xlsx" --macro FILL_REPORT --addin "$PWD/objects.xll" --macro-level unguarded --out "$book-report.xlsx" B5 D1 --json >"$book-run.json"
    dnacalc text "$book-report.xlsx" >"$book-report.txt"
    dnacalc diff "$book-report.xlsx" --json >"$book-diff.json"
    dnacalc print "$book-report.xlsx" --out "$book.pdf" --json >"$book-pdf.json"
    dnacalc print "$book-report.xlsx" --out "$book.png" --json >"$book-png.json"
done
diff prices.txt costs.txt
diff prices-report.txt costs-report.txt
