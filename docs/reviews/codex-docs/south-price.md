# The C++ example reads West’s price when asked for South’s formula

**High for copying orders between depots.** The example supplies a valid six-character formula from a different sheet. Using it bills 150 for an order worth 1,500. Linux x64, objects.cpp and guides at `9dfabff335557760d2d969c2a675be985edb9504`, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`.

1. In a clean checkout follow “Excel's objects in C++” in section 2 of `docs/architecture/LINUX_ADDINS.md`, linked from the Linux guide. Run the listed cargo xtask, cc and clang++ commands. In a fresh folder put the locally built objects.xll beside [depots.xlsx](cases/south90/depots.xlsx) with the released CLI on PATH.
2. The sheet named 南 (South) charges ten times 150 in B2. W (West) charges ten times 15. A control sheet called South repeats 南’s order. Run the following in Bash with jq using only the trusted local build.

   ```sh
   opts=(--addin "$PWD/objects.xll" --macro-level unguarded --json)
   dnacalc recalc depots.xlsx --out costs.xlsx "${opts[@]}"
   dnacalc get costs.xlsx 'Sheet1!C2' 'Sheet1!C3' 'Sheet1!D3' 'Sheet1!C4' '南!B2' 'W!B2' "${opts[@]}" >rates.json
   jq -r '.cells[] | [.cell,.formula,.value.value] | @tsv' rates.json
   ```

3. Compare C3, `=FORMULA_OF("'南'!B2")`, with D3, `=FORMULATEXT('南'!B2)`. Use the returned text as the South billing formula. Repeat from costs.xlsx with D3 in place of C3 throughout.

   ```sh
   text=$(jq -r '.cells[] | select(.cell=="Sheet1!C3") | .value.value' rates.json)
   dnacalc set costs.xlsx 'Sheet1!C7' "$text" --out C3.xlsx "${opts[@]}"
   dnacalc get C3.xlsx 'Sheet1!B7' 'Sheet1!C7' 'Sheet1!D7' "${opts[@]}"
   dnacalc diff C3.xlsx "${opts[@]}"
   ```

4. Change only West with `dnacalc set costs.xlsx 'W!B2' '=10*28' --out west.xlsx "${opts[@]}"`. Run `dnacalc get west.xlsx 'Sheet1!B3' 'Sheet1!C3' 'Sheet1!D3' "${opts[@]}"`.

| [Using the sample](cases/south90/C3.xlsx) | [Using the sheet](cases/south90/D3.xlsx) |
|---|---|
| ![South order 1500 billed 150](cases/south90/C3-crop.png) | ![South order 1500 billed 1500](cases/south90/D3-crop.png) |

**Observed** — C3 gives `=10*15` and then `=10*28` as West changes. South’s order stays at 1,500. Both D3 and the sample reading the English name in C4 give `=10*150`. Both saved bills match all 18 formula checks. In [a copy with West spelled out](cases/south90/separate.xlsx) the same request for 南 gives #VALUE! instead.

**Expected** — Asking for South’s formula should return `=10*150` or clearly fail. The example in `docs/guide/linux/addins/cpp/objects.cpp` puts the address into a narrow std::string one UTF-16 unit at a time. Here 南 (U+5357) becomes W (0x57). The guide should warn that the example assumes ASCII addresses even with the prescribed compiler options. Quoting the name did not prevent the substitution. FORMULATEXT read all 12 tested names correctly.

**Reproduction** — 2/2 fresh directories with separately compiled copies of the sample and new workbooks. For regeneration run [depots.py](cases/south90/depots.py) with the Python wheel from libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, then `bash depot.sh` with [depot.sh](cases/south90/depot.sh). Direct print asked for calculation after recalc and exited 2. The script saves separate print copies with only C2:C4 replaced by the returned text. All six PDFs agreed with the original bills, including both English-name controls. The original orders remain intact.
