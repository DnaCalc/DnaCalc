# An audit sample of 20 picks the same invoice 20 times

**High — a check of 1,000 invoices can cover just one.** Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, guides at `ad16559e5643925bab657f9d831cab684c4ffb35`.

1. In a fresh folder install the published wheel or npm package following `docs/guide/libraries/python.md` or `javascript.md`. Run [sample13.py](cases/sampling/sample13.py) with `python3 sample13.py` or [sample13.mjs](cases/sampling/sample13.mjs) with `node sample13.mjs`.
2. The scripts put 1000 in B1. Using the guide’s Excel object model, call Evaluate on the same application with `=RANDBETWEEN(1,B1)` 20 times. Fully recalculate the workbook before each call. Record the results in A3:A22.
3. Compare three ways to request the same draw in B through D. Call RANDBETWEEN directly, read a standalone formula with B1 set to 1000, and read the recalculated E1 formula. Count distinct invoice numbers using ROWS and UNIQUE in row 23.
4. Compare the default settings and seeds 7 and 8. Check the saved numbers with `dnacalc text py-seven.xlsx` or the corresponding js- file.

| Engine | All 20 Evaluate results | Distinct picks via each of the other three methods |
|---|---:|---:|
| Default | 648 | 19–20 |
| [Seed 7](cases/sampling/py-seven.xlsx) | 404 | 20 |
| Seed 8 | 36 | 20 |

**Observed** — Within one open workbook every Evaluate call returns the same pick. Even a full calculation between calls makes no difference. This occurs with explicit seeds too, so choosing a separate seed for each batch still leaves each batch covering one invoice.

**Expected** — Under “The same answers every time”, the common guide promises new numbers without a seed. The C header describes a seed as a fixed start for RAND. Draws can coincide, but readers should be able to repeat a sequence across runs and still sample different invoices within a run. Warn that repeated Evaluate calls here give a single draw. The direct function worked for this loop.

**Reproduction** — 2/2 fresh folders and processes per language, each with three fresh engines. All 12 saved lists in column A contained one distinct number. This differs from [fresh workbooks repeating a sample](random-replay.md), which compares separate runs.

**C# cross-check** — In a fresh .NET 10 console project add DnaCalc.Excel with both packages available as in the C# guide. Run [Pick.cs](cases/sampling/Pick.cs) as Program.cs with `dotnet run`. The compiler warned of a possible null assignment for the standalone formula result. Both fresh runs with seed 7 saved twenty copies of 404 in A and twenty distinct numbers in each other column.
