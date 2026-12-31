# The preview quotes an unrelated expense of 75 for a weekly total of 600

**High — two different amounts from identical inputs and formula text.** Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Guides at `487f6c21b10b0bd94f058cc0533047cc2b9bef87`.

1. Install the Python wheel or npm archive in a new folder following `docs/guide/libraries/python.md` or `javascript.md`. Run [weekly.py](cases/weekly.py) with `python3 weekly.py` or [weekly.mjs](cases/weekly.mjs) with `node weekly.mjs`.
2. Put three sales of 100, 200 and 300 in B1:B3 and a separate expense of 75 in X1. Give these same cells to a standalone formula and a new workbook. Use `=LET(x,B1,y,B3,SUM(x:y))` for both, placing it in D1 on the sheet. Check the formula's problems, reads and value against D1.
3. Change only X1 to 85 in both. Save the workbook, reopen it and calculate in full. Compare with two controls that change only the way the limits of the sum are expressed.

| Limits | Standalone cells read | Preview before and after | Workbook before and after |
|---|---|---:|---:|
| `x:y` | X1:Y1048576 | **75, 85** | 600, 600 |
| `(x):(y)` | B1:B3 | 600, 600 | 600, 600 |
| `first:last` with matching LET names | B1:B3 | 600, 600 | 600, 600 |

**Observed** — All three problem lists are empty. The preview treats x and y together as two whole columns. The workbook treats them as the two ends of the sales list. All three [saved totals](cases/weekly-py.xlsx) are 600. The Linux CLI also matches all three.

**Expected** — The shared library guide recommends checking a formula before putting it in a workbook. With these same inputs, a reader needs a consistent result or a warning about which cells the preview will use. Check the reads and use names like first and last. The example uses local LET names in the formula itself, with no named arguments passed from the program. I have not verified which interpretation Excel gives.

**Reproduction** — 2/2 fresh directories, processes and workbooks per language. Both controls passed every time.

**C and C# cross-check** — The first two cases give 75 versus 600 with x and y, then 600 on both routes with first and last. Repeated in 2/2 fresh directories per language. With the C guide’s environment variables set, put [explain-sales.c](cases/explain-sales.c) in the unpacked folder and run `cc explain-sales.c $(pkg-config --cflags --libs dnacalc) -o sales && ./sales`. For C# use [ExplainSales.cs](cases/ExplainSales.cs) as Program.cs in a new .NET 10 console project, add the released DnaCalc.Excel package following the C# guide, and run `dotnet run`.
