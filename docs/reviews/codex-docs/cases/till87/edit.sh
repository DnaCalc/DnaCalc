set -e
dnacalc text Budget.xlsx
dnacalc set Budget.xlsx B2 1200 C2 '=B2*1.15' --out New.xlsx --json
dnacalc get New.xlsx C2 --json
for name in Fixed Different Plain; do
 dnacalc set "$name.xlsx" B2 1200 C2 '=B2*1.15' --out "edited$name.xlsx" --json
 mv "edited$name.xlsx" "$name.xlsx"
done
