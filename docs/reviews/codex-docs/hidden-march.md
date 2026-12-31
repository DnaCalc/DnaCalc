# After a receipt disappears from the April list, the next edit still changes March

**High risk of overwriting the wrong receipt.** Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Terminal and catalogue guidance at `09ef964092a49686e6350d52587d5b7d400c2697`. This is a missing warning. Whether Excel also leaves the hidden cell active is [unchecked](excel-questions.md).

1. In a fresh directory put the released CLI on PATH and copy [receipts.xlsx](cases/april56/receipts.xlsx) to april.xlsx. Run `dnacalc tui april.xlsx --locale en-GB` in a 126×26 terminal. The list shows receipts from 1 April 2028 onwards. R15 and R16 each show 250. R17 shows 100.
2. Correct R15’s date. From A1 press Down, type `30/03/2028` and press Tab. The active address is B3. Press `/`, type `Reapply Filter` and press Enter. R15 disappears. R16 now heads the visible list.
3. To correct the first visible amount from 250 to 350, check the input line, type `350` and press Enter. Save with Ctrl+S, wait for Saved and quit with Ctrl+Q.
4. Run `dnacalc get april.xlsx B3 B4 B6 B7 B8 --locale en-GB`, `dnacalc diff april.xlsx --locale en-GB` and `dnacalc print april.xlsx --locale en-GB --out april.pdf`.
5. Repeat from a fresh copy with **Down** after Reapply and before typing 350. Check B4 on the input line. Also try [the table version](cases/april56/table.xlsx).

| After the date correction | R15 hidden | R16 visible | March | April |
|---|---:|---:|---:|---:|
| Reapply only | 250 | 250 | 375 | 350 |
| [Type 350](cases/april56/receipts-edit.xlsx) | **350** | 250 | **475** | **350** |
| [Down, then 350](cases/april56/receipts-down.xlsx) | 250 | **350** | 375 | **450** |

**Observed** — The grid jumps from row 1 to row 4. The input line still says B3 and 250. During typing it says B3 and 350. The terminal accepts the change without warning and moves to A4. The PDF shows R16 at 250 and the extra 100 in March. All three formulas pass diff. Undo restores the two amounts to 250 and Redo changes March again.

**Expected** — A user editing a filtered list needs a visible target or a warning before changing an excluded receipt. The catalogue describes applying the filter again to the current data. It leaves out that the active address can stay on a row that just disappeared. Tell terminal users to check the row number after Reapply and move to a visible row before typing. Here Alt+; for Visible Cells Only reports “No cells were found” immediately after Reapply. No multi-cell selection or Find was used.

**Reproduction** — 2/2 fresh folders. [receipts.py](cases/april56/receipts.py) makes both inputs with the published Python wheel from libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Run [adjust.py](cases/april56/adjust.py) with Python 3 and pexpect alongside them. Checked 24 saved files, 24 PDFs and 72 matching formulas. The filter compares numeric dates with 46844 throughout.

## Correcting both receipts by address

1. Start again with receipts.xlsx. Use the two-cell form of the command in `docs/user/agents.md`. Run `dnacalc set receipts.xlsx A3 30/03/2028 B4 350 --locale en-GB --out updated.xlsx`, then `dnacalc recalc updated.xlsx --locale en-GB --out checked.xlsx`.
2. Run `dnacalc print checked.xlsx --locale en-GB --out before.pdf`. Open `dnacalc tui checked.xlsx --locale en-GB`. Press Ctrl+Home to reach A1, choose Reapply Filter from the palette, save and quit. Print again as after.pdf.

Both corrections went to the intended addresses. Recalculation gave March 375 and April 450. The first PDF still listed R15, dated 30 March, alongside the two April receipts and showed **700 visible**. Reapplying from the heading removed R15 and brought the visible subtotal to **450**. The guide should distinguish calculating the new amounts from refreshing which rows are shown. This check agreed in 2/2 fresh folders for both the range and the table.
