# Activating South leaves the next edit on North’s bill

**High — a script overwrites the wrong file.** Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Library guides at `ad16559e5643925bab657f9d831cab684c4ffb35`.

1. In a fresh folder install the release wheel or npm archive as in `docs/guide/libraries/python.md` or `javascript.md`. Run [switch14.py](cases/activate/switch14.py) with `python3 switch14.py` or [switch14.mjs](cases/activate/switch14.mjs) with `node switch14.mjs`.
2. The scripts make North.xlsx with 100 units and South.xlsx with 200. Both charge 10 per unit. Open both by absolute path in one engine. Take North’s application as in “Excel's object model”. Retrieve South.xlsx through its Workbooks collection. Check the returned Name.
3. Call Activate on South. Immediately set the application’s Range("A2").Value2 to 250. Save both books to separate files and reopen in a fresh engine.
4. Repeat with the original files, this time setting A2 through the returned South workbook’s first worksheet. Compare the saved charges. With the Linux CLI, `dnacalc text activate-North.xlsx` and `dnacalc text activate-South.xlsx` show the stored results independently.

| Route | [North](cases/activate/activate-North.xlsx) | [South](cases/activate/activate-South.xlsx) |
|---|---:|---:|
| Activate South, then use application Range | 2,500 | 2,000 |
| Use South’s worksheet Range | 1,000 | 2,500 |

**Observed** — Lookup returns South.xlsx and Activate completes without a warning. The very next call writes to North.xlsx. ActiveWorkbook also reports North.xlsx. The files have distinct names and the script makes no intervening calls.

**Expected** — After a successful switch to South, its charge should become 2,500 and North should stay at 1,000. The shared guide describes one engine as one application. The language guides say the application has the originating workbook active. Readers need to know this applies again on each call, including immediately after Activate. Keep the target worksheet and qualify the edit. This differs from [a lookup by an ambiguous name](monthly-files.md). Here the lookup itself is correct.

**Reproduction** — 2/2 fresh directories each in Python and Node, including both controls.

**C# check** — In a fresh .NET 10 console project with the released DnaCalc.Excel 0.3.1 package, use [Activate14.cs](cases/activate/Activate14.cs) as Program.cs and run `dotnet run`. The same two pairs of charges appeared in 2/2 independent projects.
