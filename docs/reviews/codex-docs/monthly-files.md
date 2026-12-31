# Looking up February’s active workbook by name writes the correction into January

**High — a batch can change the wrong file without an error.** Linux x64, Python and JavaScript libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, guides at `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. Install the wheel or Node package in a fresh folder as in `docs/guide/libraries/python.md` or `javascript.md`. Run [monthly.py](cases/monthly.py) with `python3 monthly.py` or [monthly.mjs](cases/monthly.mjs) with `node monthly.mjs`. Use an empty working directory for each run.
2. The scripts create Jan/Sales.xlsx and Feb/Sales.xlsx with quantities 100 and 200 in A1 and `=A1*10` in B1. Open both by absolute path in one engine, January first.
3. Take February's `application` as in “Excel's object model”. Check the folder of `ActiveWorkbook.FullName`. Retrieve the workbook from the application's Workbooks collection using `ActiveWorkbook.Name` as the key. Set Sheet1 A1 to 250 through that object. Save both under separate names and reopen in a new engine.
4. Repeat from the original files using `ActiveWorkbook.FullName` as the lookup key.

| Key | Active folder | Selected folder | January total | February total |
|---|---|---|---:|---:|
| Name | Feb | Jan | **2500** | **2000** |
| FullName | Feb | Feb | 1000 | 2500 |

**Observed** — The engine permits both files to open. The short name Sales.xlsx silently selects the first one. The script saves the wrong totals despite using February's application.

**Expected** — A correction for February should leave January at 1000 and put February at 2500. The shared guide recommends one engine for the open workbooks. The language guides say that the supplied workbook is active. That is true here. The gap is that its name need not identify it uniquely. Explain that readers processing repeated filenames should keep the active workbook object or use distinct full paths for lookup. An ambiguous lookup should warn before a write can reach the other file. I have not checked how Excel handles opening both files.

**Reproduction** — 2/2 fresh runs per language with new files and independent engines for both keys and each readback. The full paths selected the intended file in all four controls.
