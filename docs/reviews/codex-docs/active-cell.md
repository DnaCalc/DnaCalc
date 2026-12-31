# Writing to the saved selection overwrites the invoice heading in Python, JavaScript and C#

**High — an edit lands in A1 and the intended cell stays empty.** Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, CLI linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, guides and C example at `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. In a fresh directory install the wheel or Node package following `docs/guide/libraries/python.md` or `javascript.md`. Copy [selected.xlsx](cases/selected.xlsx) and the repository's `crates/calc-host/tests/fixtures/information/play.xlsx` here.
2. Check each file with `unzip -p selected.xlsx xl/worksheets/sheet1.xml`, substituting play.xlsx for the second. The selection's `activeCell` and `sqref` both say B3 in selected.xlsx and B2 in play.xlsx. The fixture README explains that play.xlsx has the selection used in Excel.
3. Run [active.py](cases/active.py) with `python3 active.py` or [active.mjs](cases/active.mjs) with `node active.mjs`. The scripts use the guide's workbook application, read ActiveCell and Selection, write a greeting through ActiveCell.Value2, save to a new file and reopen. They repeat with an explicit Select first.
4. For comparison, in a scratch copy of the repository build first.xll as in `docs/architecture/LINUX_ADDINS.md` section 2. Put that sample beside the input files. From there run `dnacalc run selected.xlsx --macro GREET_HERE --addin "$PWD/first.xll" --macro-level unguarded --out greeting.xlsx A1 B3 --json`. Use only the inspected C sample for this step. Repeat with play.xlsx, B2 and a different output name.

**Observed** — The Python and JavaScript libraries report `$A$1` for both properties on both files. On reopening selected.xlsx's edited copy, “Hello from C” has replaced “Invoice” in A1 and B3 is empty. In play.xlsx's copy A1 gets the greeting and B2 keeps 3. The C sample writes to B3 and B2 respectively, as do the two scripts with an explicit Select. All checks use the first sheet, with no sheet changes.

**Expected** — The file gives a specific cell, and the C example's active-cell command honors it. The guides should tell readers that a workbook opened in the tested libraries can start at A1 even when a different cell was saved. A script should address the intended range directly or select it explicitly before writing. This concerns importing a single selected cell, separate from the grid's multi-cell highlighting in dc-971p.43.2.

**Reproduction** — 2/2 fresh folders for each language and the CLI, both workbooks in each run. The explicit-selection controls passed each time.

**C# cross-check** — In two more fresh .NET 10 console projects, add the released DnaCalc.Excel package, use [Active.cs](cases/Active.cs) as Program.cs, put both input files in the working folder and run `dotnet run`. The C# application also returned A1, overwrote Invoice and left B3 empty in 2/2 runs. Selecting the stored address first worked for both workbooks.
