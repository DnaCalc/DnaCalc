# The explanation shows a charge of 60 for a cell that saves and prints zero

**High for checking invoices.** Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Guides at `8c25b1dd741f06bb030307e07819aa06b5cf5530`.

1. Install the released wheel or npm archive in a fresh folder as in `docs/guide/libraries/python.md` or `javascript.md`. Run [total.py](cases/self29/total.py) with `python3 total.py` or [total.mjs](cases/self29/total.mjs) with `node total.mjs`.
2. In the guides' SUM example use the same three quantities 1, 2 and 3 in A1:A3 and unit price 10 in B1. Extend the sum by one row to `=SUM(A1:A4)*B1`. Place the preview at A4 with `place("A4")`. Check problems, value and reads.
3. Enter the formula at A4 in a new workbook with the same inputs. Keep the preview in C2 and use `=A4` for the bill in C3. Read A4, calculate in full, read it again and ask for `book.steps("A4")`. Compare the final step with A4. Save and reopen.
4. Run `dnacalc get py-inside.xlsx A4 C2 C3 --json`, `dnacalc diff py-inside.xlsx` and `dnacalc print py-inside.xlsx --out bill.pdf`. For [Node](cases/self29/js-inside.xlsx) use js-inside.xlsx. Check the two control files the scripts make.

| Quantity range and total cell | Preview problems | Preview | Last step for workbook cell | Saved and printed bill |
|---|---|---:|---:|---:|
| [A1:A4, total at A4](cases/self29/py-inside.xlsx) | Empty | 60 | **60** | **0** |
| [A1:A3, total at A4](cases/self29/py-shorter.xlsx) | Empty | 60 | 60 | 60 |
| [A1:A4, total at A5](cases/self29/py-below.xlsx) | Empty | 60 | 60 | 60 |

**Observed** — In the first case the total includes itself. The preview lists A1:A4 and B1 among its inputs. The workbook gives zero immediately, after full calculation and on reopening. Asking why returns no reason. The explanation ends with 60 for the whole expression. The CLI reports A4 as calculated and matches both saved formulas.

**Expected** — The shared library guide recommends checking problems before entering a formula and using steps to explain a number. The circular reference is a mistake in this example. The issue is that the suggested checks can approve it and then explain a different bill. A reader should be warned when the steps describe a fresh evaluation using zero for the total itself. Check that the destination is outside the range, then compare the final step with the actual cell. No particular Excel result for a circular formula is assumed.

**Reproduction** — 2/2 fresh folders and separate processes per language. All 12 saved files and 12 PDF pages agreed with their respective rows.
