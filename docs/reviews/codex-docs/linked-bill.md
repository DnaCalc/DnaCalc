# Paste Link uses the old price list after inserting a column and misses the next price rise

**High for recurring invoices.** Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Guides at `8329dced3bab40bb999957d547e3484aab89471e`. One terminal, one workbook, two existing sheets.

1. Put the released CLI on PATH. In a fresh folder copy [prices.xlsx](cases/links33/prices.xlsx) to bill.xlsx. Run `dnacalc tui bill.xlsx --locale en-US` at 110×24. On Q2 Data, B holds Old and C holds Current. The Bill sheet needs three unit prices.
2. Press Right twice, Down and Shift+Down twice. Copy C2:C4 with Ctrl+C. These current prices are 150, 200 and 65.
3. Make room for a column beside Item. Press Left to B2, then `/`, type `Insert Sheet Columns` and press Enter. Old now occupies C and Current occupies D.
4. Press Ctrl+PageDown, Right and Down to Bill!B2. Press `/`, type `Paste Link` and press Enter. Press Escape, Ctrl+S, wait for Saved and quit with Ctrl+Q.
5. Run `dnacalc text bill.xlsx` and `dnacalc diff bill.xlsx`. Raise the first current price with `dnacalc set bill.xlsx D2 175 --out revised.xlsx`. Run `dnacalc print revised.xlsx --out revised.pdf` and compare the prices on its two pages.
6. Repeat from a fresh copy with the insertion first. Press Right, insert the column, then Ctrl+Home and copy D2:D4. Alternatively link C2:C4 first. After Paste Link and Escape, press Ctrl+PageUp, Ctrl+Home and Right to insert the column before saving.

| When the column was inserted | Link in Bill!B2 | First bill | After changing 150 to 175 |
|---|---|---:|---:|
| [Between Copy and Paste Link](cases/links33/during.xlsx) | `='Q2 Data'!$C$2` | 1,060 | [1,060](cases/links33/during-new.xlsx) |
| [Before Copy](cases/links33/before.xlsx) | `='Q2 Data'!$D$2` | 1,380 | 1,455 |
| [After Paste Link](cases/links33/after.xlsx) | `='Q2 Data'!$D$2` | 1,380 | [1,455](cases/links33/after-new.xlsx) |

**Observed** — The three price sheets end up alike. In the first route Bill uses 120, 150 and 50, all from Old. All seven formulas pass diff. Undoing the insertion before pasting restores the correct bill. Redoing it restores the problem. Choosing Paste Values in step 4 preserves the three copied prices and gives a fixed 1,380.

**Expected** — `classic.paste-link` in `docs/guide/skinning/catalogue.json` and `dnacalc skin catalogue --json` says the formulas refer to the copied cells. The copied prices still exist. The links should follow them or give a warning to copy again. Tell terminal readers to finish inserting columns before copying, or finish linking first. Excel’s treatment of the pending copy is unverified.

**Reproduction** — 2/2 fresh directories per route. [link.py](cases/links33/link.py) builds the starting file and runs all six routes using Python 3, pexpect and libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Checked 24 saved bills, 48 PDF pages and 156 formula results.
