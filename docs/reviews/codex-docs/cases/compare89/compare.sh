set -e
dnacalc text book.xlsx
diff <(dnacalc text old.xlsx) <(dnacalc text book.xlsx)
echo $?
dnacalc set book.xlsx D2 '=SUM(B2:B4*C2:C4)' --out restored.xlsx --json
for name in old book control restored; do
    dnacalc get "$name.xlsx" D2 --json > "$name.get"
    dnacalc text "$name.xlsx" --json > "$name.list"
    dnacalc set "$name.xlsx" B3 10 --out "$name-tea.xlsx" --json
    dnacalc set "$name.xlsx" B4 5 --out "$name-bread.xlsx" --json
    dnacalc set "$name.xlsx" B2 7 --out "$name-milk.xlsx" --json
    for type in "" -tea -bread -milk; do
        file="$name$type"
        dnacalc get "$file.xlsx" B2 B3 B4 D2 --json > "$file.json"
        dnacalc diff "$file.xlsx" --json > "$file.diff"
        dnacalc print "$file.xlsx" --out "$file.pdf"
    done
done
diff <(dnacalc text old-tea.xlsx) <(dnacalc text book-tea.xlsx) || test $? = 1
