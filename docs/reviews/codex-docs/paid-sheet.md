# Go To shows a 600 charge while the invoice still prints at 400

**High risk of changing a paid bill.** The terminal lets someone edit a hidden sheet without displaying its name. The only tab still says Invoice. Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, guides at `8c5e88cbc7b4ae23379049e4aad89fad3f7c1188`.

1. Put the Linux CLI on PATH. In a fresh directory copy [old.xlsx](cases/invoice76/old.xlsx) to book.xlsx. It has an invoice for four units of milk at 100 each, a hidden rate sheet and a hidden paid bill. The current invoice reads its price from Rates.
2. Run `dnacalc tui book.xlsx --colors terminal` in a 126×18 terminal. Press Ctrl+G, type `UnitPrice` and press Enter. Check the address B3 and value 100. Type `150` and press Enter. The [screen text](cases/invoice76/terminal-old.txt) shows Charge 600. Press Ctrl+S, wait for Saved and quit with Ctrl+Q.
3. Run `dnacalc get book.xlsx 'Invoice!B4' 'Rates!B4' 'Paid!B4'`, `dnacalc diff book.xlsx` and `dnacalc print book.xlsx --out bill.pdf`. Compare with `dnacalc text old.xlsx`, particularly the first line and the two hidden sheets.
4. Repeat from [new.xlsx](cases/invoice76/new.xlsx). Only the definition of UnitPrice differs. Then repeat from old.xlsx with `Rates!B3` in Go To.

| Destination of Go To | Charge on screen | Printed Invoice | Hidden Paid |
|---|---:|---:|---:|
| [UnitPrice in old.xlsx](cases/invoice76/terminal-old.xlsx) | 600 | **400** | **600** |
| [UnitPrice in new.xlsx](cases/invoice76/terminal-new.xlsx) | 600 | 600 | 400 |
| Rates!B3 in old.xlsx | 600 | 600 | 400 |

**Observed** — The old name points to Paid!B3, the new one to Rates!B3. Go To follows each definition exactly. Invoice dims and neither destination appears in the tab bar, address or status. Both edits give the same screen text. Saving preserves the hidden state. All four formulas pass diff and only Invoice prints. Ctrl+Z before saving restores all three charges to 400.

**Expected** — Section 9 of `docs/user/classic-grid.md` mentions names scoped to hidden sheets. Here the name belongs to the whole workbook. The terminal introduction in `docs/user/README.md` should warn that Go To can leave the visible tabs altogether. The terminal should identify the active sheet before accepting an edit, for example by showing Paid!B3. Check the name with `dnacalc text` or supply the intended sheet and cell explicitly. This checks the terminal only.

**Reproduction** — 2/2 fresh folders, both terminal and workbook colours in each. [VeryHidden](cases/invoice76/deep.xlsx) gave the same result. [With both tabs visible](cases/invoice76/shown.xlsx), Paid appeared in the tab bar. The two hidden destinations gave identical screen text in all four pairs. Raw terminal output through the edit was byte-identical in three of the four. Verified 24 saved files, 32 printed pages and 96 formula matches.

**Repeat the checks** — Run [edit.py](cases/invoice76/edit.py) with Python 3 and pexpect beside old.xlsx, new.xlsx, deep.xlsx and shown.xlsx in an empty working directory. It uses a fresh terminal per copy. To make the originals, install the local wheel as in python.md and run [rates.py](cases/invoice76/rates.py) using libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`.

**Checking the explicit address** — Across all six tab orders, quoted sheet names with a space or an apostrophe, and visible, Hidden and VeryHidden rates, 18 further Go To sessions all updated the invoice to 600 and left Paid at 400. Another 270 checks using CLI set, the Python workbook and Application.Range also kept those two figures. Each check included a fresh read and a print of Invoice.
