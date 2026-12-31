# The explanation lists all three sales when none reached the bill

**Confusion when tracing a zero bill.** Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Guides at `9a3bc227c8e9d69f7c3c988f301192ff02447fb4`.

1. In an empty folder install the published wheel or npm archive following `docs/guide/libraries/python.md` or `javascript.md`. Run [orders.py](cases/blocked30/orders.py) with `python3 orders.py` or [orders.mjs](cases/blocked30/orders.mjs) with `node orders.mjs`.
2. In the guides' workbook example use sales of 150, 200 and 65 in A2:A4. Before entering `=SORT(A2:A4)` in B2, set B3 to the empty string. Calculate the bill in C2 with `=IFERROR(SUM(B2#),0)`.
3. Compare the steps of B2 with the steps of C2, especially the value shown for B2. Read B2:B4. Repeat after saving and reopening. The scripts also try a visible label in B3 and a genuinely empty cell.
4. Run `dnacalc get py-empty-text.xlsx B2 B3 B4 C2 --json`, `dnacalc diff py-empty-text.xlsx` and `dnacalc print py-empty-text.xlsx --out bill.pdf`. For [Node](cases/blocked30/js-empty-text.xlsx) use the js prefix. Run `dnacalc set py-empty-text.xlsx B3 '' --out updated.xlsx` and check the updated file the same way.

| B3 before sorting | Last step for B2 | B2 in the bill's steps | Printed bill |
|---|---|---|---:|
| [Empty string](cases/blocked30/py-empty-text.xlsx) | 65, 150, 200 | #SPILL! | 0 |
| Hold | 65, 150, 200 | #SPILL! | 0 |
| [Empty cell](cases/blocked30/py-clear.xlsx) | 65, 150, 200 | 65 | 415 |

**Observed** — The entire explanation of B2 is identical in all three files. The first indication of the obstruction in the two traces comes from asking about C2. The first file prints a blank space at B3. The CLI identifies it as literal text of length zero. Clearing just B3 restores the sorted list and 415. Both formulas pass diff throughout.

**Expected** — The shared guide recommends using a cell's steps to explain its number. The wheel describes this as “How the formula in a cell came to its value, part by part.” Here the steps stop before the check that the result can occupy three cells. The sum and fallback work as written. Readers need to know that a successful final step can accompany a failed placement. Read the actual starting cell as well, and use None in Python or null in JavaScript for an empty destination.

**Reproduction** — 2/2 fresh folders and installations per language with new engines on reopen. All 14 workbook and PDF checks agreed between runs.
