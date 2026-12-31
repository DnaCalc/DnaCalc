# A due-date report exports yesterday’s zero unless the script reads a heading first

**High — 750 due today is omitted in automatic calculation mode.** Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, guides at `0534775bedf796b5afb47e639b531693aaef93b3`.

1. Start in a fresh folder with the released wheel or npm package installed as in the Python or JavaScript library guide. Run [collect12.py](cases/collections/collect12.py) with `python3 collect12.py` or [collect12.mjs](cases/collections/collect12.mjs) with `node collect12.mjs`.
2. Following “Settings”, the scripts fix the date to 23 December 2026, create a [bill](cases/collections/bill.xlsx) with TODAY in B1, 24 December in B2 and `=IF(B1>=B2,750,0)` in B3, and save it. Zero is correct that day.
3. Open it in a new engine fixed to 24 December. Verify automatic calculation. Use the guide's Excel object model to read B1 as Text and B3 as Value2 and Text. Now read B3 through the ordinary workbook reader and check the same Range object again. Save the first amount to a separate summary.
4. Repeat from the same original in fresh engines, first reading only the label A1 before the Range calls, then explicitly calculating before them. Inspect the summaries with `dnacalc text py-direct.xlsx` and `dnacalc text py-heading.xlsx` or use the corresponding js- files.

| First action on 24 December | Range date | Amount exported | Workbook B3 | Same Range afterwards |
|---|---|---:|---:|---:|
| [Read through Range](cases/collections/py-direct.xlsx) | 23-Dec | **0** | 750 | 750 |
| [Read A1](cases/collections/py-heading.xlsx) | 24-Dec | 750 | 750 | 750 |
| Calculate | 24-Dec | 750 | 750 | 750 |

**Observed** — Both Range properties give the previous day's answer without a warning. No edit, macros or manual calculation setting is involved. Reading an unrelated label through the workbook changes the result. The first exported zero remains in the summary even after the bill shows 750.

**Expected** — The shared library guide says reading a cell calculates what it needs. A script using Range as its first reader should see today's payment too, or be told it is getting the file's saved answer. Tell readers to call the workbook's calculate method before using the object model on an existing file, even in automatic mode.

**Reproduction** — 2/2 fresh installations and processes per language for Python and JavaScript. Each run used three fresh reading engines. The six summary amounts per installation pair were verified with the Linux CLI.

**Another way to see the effect** — Put [auto.xlsx](cases/collections/auto.xlsx), [manual.xlsx](cases/collections/manual.xlsx) and [amounts.xlsx](cases/collections/amounts.xlsx) beside [flags12.py](cases/collections/flags12.py) or [flags12.mjs](cases/collections/flags12.mjs). Run with Python 3 or Node. Both formulas have correct saved results here. South has a margin of −200. Counting red branches through DisplayFormat first gives zero. Reading C3 through the workbook brings the count to one in automatic mode. Manual needs explicit calculation. With literal margins the count is one throughout. CLI print produced identical images for all three. Repeated in 2/2 fresh folders per language.

**C# cross-check** — In a fresh .NET 10 console project add DnaCalc.Excel as in the C# guide using both released packages. Put bill.xlsx in the project, use [Collections.cs](cases/collections/Collections.cs) as Program.cs and run `dotnet run`. The three rows agreed with the table in 2/2 separate installations. The CLI confirmed 0, 750 and 750 in the saved summaries each time.

## An unavailable price also reaches a quote as an ordinary number

Same 0.3.1 release, guides at `c9239e7d044048ac07627ba47474ea29cbfec377`.

1. In a fresh directory install the released library as above. Copy [holdings.xlsx](cases/holdings.xlsx) there. It has a synthetic saved price of 150 in A2, two units, a value of 300 in C2 and a fee of 10 in D2. The price formula uses STOCKHISTORY. No external data is needed.
2. Run [quote15.py](cases/quote15/quote15.py) with Python 3, [quote15.mjs](cases/quote15/quote15.mjs) with Node, or [Quote15.cs](cases/quote15/Quote15.cs) as Program.cs with `dotnet run`. Each asks Application.Evaluate for `=IF(ISNUMBER(C2),C2+D2,NA())` before reading any cells through the workbook. Then read A2 and C2 through the workbook.
3. Repeat with a new engine, first reading just the heading at A1. Repeat after a full workbook calculation. Check the saved quote with `dnacalc text py-quote.xlsx` or the corresponding js or cs file.

**Observed** — In automatic mode with calculation pending, ISNUMBER passes, Evaluate gives 310 and the export saves [310 as a literal](cases/quote15/py-quote.xlsx). Range shows 150 and 300. The workbook reader immediately returns Unsupported for both. With either preliminary action, Evaluate refuses and no amount is exported.

**Expected** — The user introduction says an uncalculable formula never appears as an ordinary number. Checking ISNUMBER through the object model is insufficient before the first calculation. Calculate the workbook and check the workbook reader's result before exporting.

**Reproduction** — 2/2 fresh installations in each of Python, Node and C#. All six saved amounts confirmed separately with the CLI.
