# The preview counts all three days of receipts on day one

**High for scripts exporting running totals.** Documentation gap in “A formula” in `docs/guide/libraries/python.md` and `javascript.md`, and “For an agent or a script” in the common README at `727c33869171a7d238b0bc2cc313a6e38e618a57`. Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`.

1. In an empty directory install the release wheel or npm archive as in the corresponding guide. Run [running.py](cases/running23/running.py) with Python 3 or [running.mjs](cases/running23/running.mjs) with Node. The guide's total gives 60. Check the next line for the address returned by `=ADDRESS(ROW(),COLUMN())`.
2. The scripts give B2:B4 the three receipts 100, 200 and 300. For each of C2, C3 and C4, check `=SUM(TAKE(B$2:B$4,ROW()-1))` as a standalone formula with the same inputs. This takes the first receipt on row 2, the first two on row 3 and all three on row 4.
3. Compare the worksheet result in C with the standalone answer saved in D and the answer after calling `preview.place(cell)` in E. Reopen and calculate in full. For the [saved example](cases/running23/running.xlsx) also run `dnacalc text running.xlsx` and `dnacalc diff running.xlsx` with linux-v0.3.0.

| Day | Received | Worksheet | Preview | Preview placed at the intended cell |
|---|---:|---:|---:|---:|
| 1 | 100 | 100 | **600** | 100 |
| 2 | 200 | 300 | **600** | 300 |
| 3 | 300 | 600 | 600 | 600 |

**Observed** — Every problem list is empty and every preview reports Sheet1!B2:B4 as its input. The default address is **$XFD$1048576**. ROW therefore tells TAKE to include up to 1,048,575 receipts. All three worksheet formulas pass diff. The two inflated amounts are saved numbers.

**Expected** — The guide recommends checking a formula before putting it in a workbook. For formulas that depend on position, readers need to know that the preview starts in the last cell of the worksheet. Supply the intended address with `preview.place("C2")` before checking or reading the result, updating it for each row. The released C header and JavaScript declaration mention placement for ROW and @. The walkthroughs omit both this step and the default address. The worksheet calculates correctly.

**Reproduction** — 2/2 fresh directories with independent package installations and processes per language. All four saved files were byte-identical.
