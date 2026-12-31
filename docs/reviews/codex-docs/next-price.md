# January gets February's price and a quarterly quote rises from 800 to 1,250

**High for monthly statements.** Documentation gap in “A formula” in `docs/guide/libraries/python.md` and `javascript.md` at `727c33869171a7d238b0bc2cc313a6e38e618a57`. Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`.

1. In an empty folder install the Python wheel following the guide. Run [months.py](cases/months23/months.py) with Python 3. The workbook starts with the year's prices on Sheet1, followed in order by Jan, Feb and Mar. The name units points to Sheet1!D1, which holds 10.
2. On each month's tab B1 uses `=units*INDEX(Sheet1!$B$2:$B$13,SHEET()-1)`. Jan is sheet 2, so it should take the first price, 15. The next three prices are 25, 40 and 60.
3. Preview the same formula with the guide's named argument `units=10`. Supply the price list and month cells in workbook order. Call `place` with Jan!B1, Feb!B1 and Mar!B1 in turn. Check the reported sheet numbers, cells read and prices. Save the quotes in D1 on each tab.
4. Repeat with the same cells, this time defining units with `preview.name("units", "=Sheet1!$D$1")`. Save these quotes in E1. Compare the three quarterly sums in Sheet1!D4:F4 after reopening.
5. For JavaScript install the released npm archive as in the guide and run [months.mjs](cases/months23/months.mjs) with Node beside [months.xlsx](cases/months23/months.xlsx). This independently calculates both previews and writes node.xlsx. Check each file with `dnacalc text` and `dnacalc diff` using linux-v0.3.0.

| Month | Sheet number in workbook | Sheet number with argument | Workbook charge | With argument | With explicit definition |
|---|---:|---:|---:|---:|---:|
| Jan | 2 | 3 | 150 | **250** | 150 |
| Feb | 3 | 4 | 250 | **400** | 250 |
| Mar | 4 | 5 | 400 | **600** | 400 |
| Quarter | | | 800 | **1,250** | 800 |

**Observed** — With the named argument, SHEETS counts five sheets. January reads Names!A1 and Sheet1!B3. With the explicit name definition it counts four sheets and reads Sheet1!D1 and Sheet1!B2. All problem lists are empty. All nine formulas match on disk, including the sum of the three inflated quotes.

**Expected** — A reader supplying the same quantity, inputs and destination expects the same month. The packages put named arguments on an extra sheet called Names before the monthly sheets. The guides should explain that this changes SHEET and SHEETS even with an explicit destination and no user sheet called Names. Defining the name against an existing cell kept the tab order here. This differs from [a value overwritten on a user sheet called Names](names-fee.md). The quantity stays 10 throughout.

**Reproduction** — 2/2 fresh installations and processes in each language. All four workbooks were byte-identical.
