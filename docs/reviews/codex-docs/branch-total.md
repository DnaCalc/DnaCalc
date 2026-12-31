# The App lists 415 in sales beside a total of 215

**Confusion when presenting filtered results.** Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, guides at `0534775bedf796b5afb47e639b531693aaef93b3`. This may be intentional for a range binding. The gap is in the guidance for App authors.

1. In a fresh folder with the released CLI on PATH put [summary.xlsx](cases/branches/summary.xlsx) and [branches.json](cases/branches/branches.json). The workbook has a filter on Branch set to North. The embedded App contains one table bound to Sheet1!A1:B5, including the total.
2. Run `dnacalc skin validate branches.json --workbook summary.xlsx`. The binding passes. Run `dnacalc tui summary.xlsx`, note the sales rows and total, then press Ctrl+Q.
3. Run `dnacalc tui summary.xlsx --app`. Compare the rows with the total and press Ctrl+Q. To capture both lists in private terminals use [compare.py](cases/branches/compare.py) with `python3 compare.py` and pexpect installed.
4. Run `dnacalc get summary.xlsx B5 --json` to check the formula and its saved and calculated results.

| View | Rows shown | Total shown |
|---|---|---:|
| Grid | North 150, North 65 | 215 |
| App | North 150, South 200, North 65 | 215 |

**Observed** — The App gives no indication that South is excluded from the total. B5 is `SUBTOTAL(9,B2:B4)`. Both saved and calculated values are correctly 215. Printing with `dnacalc print summary.xlsx --out summary.png` also shows just the two North rows and 215 in both runs. No edits or clipboard steps are involved.

**Expected** — The Apps section of `docs/user/README.md` presents Apps as suitable for people who need the results without seeing the sheet. The skinning guide describes a data-frame as a table over a set of rows. Authors need to know that a bound rectangle includes filtered-out rows in the terminal App. They should supply a range containing only the records intended for display, or label the subtotal with its actual scope. Showing which rows are excluded would also make the figures understandable without opening the grid.

**Reproduction** — 2/2 fresh folders, two grid sessions and two App sessions at 110×24. All four exited normally. Desktop and browser displays were not checked.
