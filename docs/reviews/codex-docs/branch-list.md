# A list that gives the largest sale fails when used to total the same sales

**Dead end for a report that skips missing prices.** Documentation gap in `docs/guide/libraries/` at `727c33869171a7d238b0bc2cc313a6e38e618a57`. Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`.

1. In an empty folder install the wheel as in `python.md`. Run [branches.py](cases/branch-list/branches.py) with Python 3. The script uses the guide's one-column list for 100, −25, 0, 200, −35 and 120. It repeats the test with the zero replaced by the error value #N/A.
2. Compare `e.AGGREGATE(14, 6, sales, 1)` for the largest item with `e.AGGREGATE(9, 6, sales)` for the sum. Option 6 skips errors. Repeat the sum with `Cells(sales)` and with the worksheet range in `=AGGREGATE(9,6,A2:A7)`.
3. Run `dnacalc text py-branches.xlsx` on [the result](cases/branch-list/py-branches.xlsx). Compare C2:G3. Run `dnacalc diff py-branches.xlsx`.
4. For JavaScript install the released archive as in `javascript.md` and run [branches.mjs](cases/branch-list/branches.mjs) with Node beside the workbook. For C# use [Branches.cs](cases/branch-list/Branches.cs) as Program.cs in a new .NET 10 console project. Add DnaCalc.Excel from the local packages as in `csharp.md`, copy the workbook into the folder and run `dotnet run`.

**Observed** — Both lists give 200 for the largest item. Both give #VALUE! for the sum, including the list with six numbers. The same data in Cells or on the sheet gives 360 in every language. If the report uses `IFERROR(C2,0)`, it saves zero. All four formulas pass diff because the error in C2 is a stored value.

**Expected** — A reader following the list examples needs to know when to supply a reference. Here the choice depends on the first argument of the same function. For a sum, use `Cells(sales)` in Python, `new Cells(sales)` in JavaScript or `new DnaCalcCells(sales)` in C#. The guides omit this distinction. The reference requirement itself may be intentional.

**Reproduction** — 2/2 fresh installations and processes per language. All six files were byte-for-byte identical.

## The VBA example's cell reader also returns a list for this purpose

Same library release, Linux CLI v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, guides at `09ef964092a49686e6350d52587d5b7d400c2697`.

1. In a fresh directory put [py-branches.xlsx with 999 as a marker](cases/vba53/py-branches.xlsx), [totals.xlsm](cases/vba53/totals.xlsm) and the verified Linux release's libdnacalc.so beside one another as in `vba.md`. Inspect `dnacalc text totals.xlsm` before allowing its library calls. It contains DnaCalc.bas and [this test](cases/vba53/totals.bas).
2. Run `dnacalc run totals.xlsm --macro Examples.CheckThis --macro-level unguarded --vba-backend jit --json`. Repeat with vm3 in a fresh folder. Check `dnacalc text sales.xlsx` and `dnacalc diff sales.xlsx` after each run.
3. Compare the new C and F results with the worksheet sums in E. The VBA routine passes the same DnaGet result straight to each DnaCall. No flat array or hand conversion is involved.

Both columns of sales again give 200 for the largest sale and #VALUE! for the sum. Both fallback totals read zero while both sheet totals show 360. The four markers were replaced. For a sum like this in VBA, use the formula over a worksheet range and read its result with DnaGet. Reproduced in 2/2 fresh runs per backend, all 16 formula checks matched.
