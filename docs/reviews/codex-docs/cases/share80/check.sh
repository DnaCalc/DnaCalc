set -eu
args=(--addin FirstAddIn.xll --macro-level unguarded --locale de-DE --json)
dnacalc recalc loads.xlsx --out bill.xlsx "${args[@]}" >recalc.json
dnacalc get bill.xlsx B2 B3 C2 C3 C4 D2 D3 E2 E3 E4 "${args[@]}" >get.json
dnacalc diff bill.xlsx "${args[@]}" >diff.json
dnacalc print bill.xlsx --out bill.pdf "${args[@]}" >print.json
dnacalc set bill.xlsx B2 1200 --out numeric.xlsx "${args[@]}" >set.json
dnacalc get numeric.xlsx B2 B3 C2 C3 C4 D2 D3 E2 E3 E4 "${args[@]}" >control.json
dnacalc print numeric.xlsx --out numeric.pdf "${args[@]}" >numeric.json
