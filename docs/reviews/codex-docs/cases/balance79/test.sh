set -e
dnacalc text Budget.xlsx
dnacalc set Budget.xlsx B2 1200 C2 '=B2*1.15' --out New.xlsx --json
dnacalc get New.xlsx C2 --json
dnacalc set New.xlsx D2 1380 --out full.xlsx --json
dnacalc set New.xlsx B2 100 --out bill.xlsx --json
dnacalc get bill.xlsx C2 D4 F4 --json
dnacalc set Compare.xlsx B2 100 C2 '=B2*1.15' --out custom.xlsx --json
dnacalc set bill.xlsx C2 '=ROUND(B2*1.15,2)' --out rounded.xlsx --json
dnacalc set bill.xlsx C2 '=B2+B2*15%' --out addition.xlsx --json
for kind in bill custom rounded addition; do
    for amount in 114.99 115 115.00 115.01; do
        stem=$kind-$amount
        status=0
        dnacalc set "$kind.xlsx" D2 "$amount" --out "$stem.xlsx" --json >"$stem.json" || status=$?
        echo "$stem $status"
    done
done
