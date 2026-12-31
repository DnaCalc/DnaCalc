# An unrelated price stops the explanation of a correct milk bill

**Dead end for a script explaining a quote.** Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Guides at `9a3bc227c8e9d69f7c3c988f301192ff02447fb4`. The saved amounts are correct.

1. Install the released wheel or npm archive in an empty folder as in `docs/guide/libraries/python.md` or `javascript.md`. Run [milk.py](cases/milk30/milk.py) with `python3 milk.py` or [milk.mjs](cases/milk30/milk.mjs) with `node milk.mjs`.
2. Put the guides' bread and milk prices of 18.50 and 21.99 in A1:B2 with their labels. Add a third product in A3. In B3 try 20, then `=1/0`, then the guides' example of a refused formula, `=STOCKHISTORY("MSFT", 46000)`.
3. Read `=XLOOKUP("milk",A1:A3,B1:B3)` in C1. In C2 use the same lookup inside `ROUND` to price six units. Ask for `book.steps("C1")` and `book.steps("C2")`. Repeat after saving and reopening.
4. Compare C3, which stops both ranges at row 2, and C4, which multiplies C1 by six. With linux-v0.3.0 at `f1f21a8a`, run `dnacalc get py-pending.xlsx B3 C1 C2 C3 C4 --json` or use [js-pending.xlsx](cases/milk30/js-pending.xlsx).

| Other product's price | Milk | Six units | Asking for the steps of C1 and C2 |
|---|---:|---:|---|
| 20 | 21.99 | 131.94 | Both succeed |
| [#DIV/0!](cases/milk30/py-error.xlsx) | 21.99 | 131.94 | Both succeed |
| [Unsupported](cases/milk30/py-pending.xlsx) | 21.99 | 131.94 | Both throw “this answer has no value” |

**Observed** — The exception comes from requesting the steps, before the example's loop can print anything. Only B3 has a refusal reason. Both controls produce 131.94 with working explanations even when B3 is unavailable. The CLI confirms the four stored and calculated answers.

**Expected** — The shared guide recommends reading a cell's steps to explain its number. A reader can reasonably expect to see the selected milk price, or at least which other cell prevented the explanation. Explain that the steps may need every value in the lookup range even when the calculation needs just one. Handle failure of the steps call separately from reading the amount. Refusal of STOCKHISTORY itself is documented.

**Reproduction** — 2/2 fresh installations and processes per language, each with a new engine on reopening. The same results held across all 12 workbooks.
