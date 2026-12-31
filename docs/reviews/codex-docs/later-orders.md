# Sort after Visible Cells Only brings two later orders into today's bill

**Data loss risk.** Confirming raises the printed bill from 1,030 to 2,600. Cancelling leaves all six orders selected for the next Delete. Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Catalogue at `c5ae92db9d107392081215c8ee7e35312d30ba49`.

1. In a fresh directory put the release CLI on PATH and copy [orders.xlsx](cases/sort26/orders.xlsx) to visible.xlsx. Run `dnacalc tui visible.xlsx` at 126×26. There is no heading row. Each order is for two units. Rows 1–4 are today's batch, with row 2 on hold and hidden. Rows 5–6 are for later. G1 totals visible charges in D1:D4. G2 independently sums the rows marked Now.
2. From A1 press Shift+Down twice and Shift+Right three times to select A1:D4. Check Count 16. Press `Alt+;` for Visible Cells Only. Count becomes 12.
3. Press `/`, type `Sort Ascending` and press Enter. Check the count again. At “Does the first row hold headings?” press Down to No and Enter. Press Ctrl+S, wait for Saved and press Ctrl+Q.
4. Run `dnacalc get visible.xlsx A1 A2 A3 A4 A5 A6 G1 G2 G3`, `dnacalc diff visible.xlsx` and `dnacalc print visible.xlsx --out visible.pdf`.
5. Repeat from fresh copies, first omitting just `Alt+;` and then starting the sort from A1 alone. Alternatively run [sort.py](cases/sort26/sort.py) with Python 3 and pexpect beside orders.xlsx to try all three.

| Selection before sorting | Order IDs in rows 1–6 | Due now G1 | By label G2 | Later G3 |
|---|---|---:|---:|---:|
| [Visible cells of A1:D4](cases/sort26/visible.xlsx) | 5, 10, 15, 20, 30, 40 | **2,600** | 1,030 | 430 |
| [A1:D4](cases/sort26/range.xlsx) | 20, 10, 30, 40, 5, 15 | 1,030 | 1,030 | 2,000 |
| A1 alone | 5, 10, 15, 20, 30, 40 | 2,600 | 1,030 | 430 |

**Observed** — At the headings question Count jumps from 12 to 24. There is no question about extending the selection. The hidden order stays put. Both unselected Later orders move up. The print shows 2,600 due now. All nine formulas match in diff.

**Expected** — Both `dnacalc skin catalogue --json` and `docs/guide/skinning/catalogue.json` say that `grid.select-visible` narrows the selection and `classic.sort-ascending` sorts the selected rows. They describe expanding to the surrounding region from one cell. Here twelve cells were selected. Leave rows 5 and 6 alone or refuse the split selection. Terminal guidance should warn readers to check the count before confirming. Sorting the original rectangle skipped the hidden row and kept later orders out of the bill here.

**Reproduction** — 2/2 fresh folders with three new terminal sessions each. Both sets of saved workbooks matched byte for byte. [make.py](cases/sort26/make.py) creates the starting workbook with libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`.

## Cancelling leaves six whole orders selected for deletion

1. Copy orders.xlsx to cancel.xlsx and run `dnacalc tui cancel.xlsx`. Press Right, Shift+Down twice, then `Alt+;` to select only B1, B3 and B4. The status shows Count 3 and Sum 515.
2. Choose Sort Ascending as before. At the question about headings press Escape. Check the status again. Press Delete, save and exit.
3. Run `dnacalc text cancel.xlsx` and `dnacalc diff cancel.xlsx` on [the saved copy](cases/sort26/cancel.xlsx). Compare with a fresh run pressing Delete immediately after `Alt+;`. In another, press Ctrl+Z after Delete before saving. [cancel.py](cases/sort26/cancel.py) repeats these checks and three controls with pexpect.

**Observed** — Escape cancels the sort. Count stays at 24. Delete now clears all of A1:D6, including the hidden 200, both later orders and all six charge formulas. The three remaining totals are zero and pass diff. Deleting directly clears only the three selected amounts. Ctrl+Z after deletion restores all orders. Completing the sort and undoing it also restores the orders but leaves 24 cells selected for the next Delete.

**Expected** — Cancelling should return to the three-cell selection. The guide should tell readers to reselect the intended cells after leaving Sort, even with Escape. The change in count is visible before any data is lost.

**Reproduction** — 2/2 fresh folders, six additional terminal sessions in each. Without `Alt+;` the cancelled sort kept the original four-cell rectangle.

**Hidden column check** — [column.xlsx](cases/sort26/column.xlsx) also hides column C. In a fresh copy select A1:D4 with Shift+Down twice and Shift+Right twice. Press `Alt+;` and repeat the sort. The labels in C are hidden. G1 still rises to 2,600 and G2 stays at 1,030. On another copy cancel at the headings prompt and press Delete. The hidden labels and all six orders disappear. Delete straight after `Alt+;` preserves those labels, row 2 and rows 5–6. All three results repeated in 2/2 fresh folders.
