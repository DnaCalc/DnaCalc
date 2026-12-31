# AutoSum leaves 3,000 to collect after all three orders are paid

**High for collections.** The terminal enters totals for different sets of orders in one operation. This is a gap in the shortcut instructions. Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, guides at `83a144b5fc495421b2d542a5e0509e84bb842805`.

1. Put the released CLI on PATH in a fresh directory. Copy [blank.xlsx](cases/paid85/blank.xlsx) to bill.xlsx. Run `dnacalc tui bill.xlsx --locale en-US` at 126 columns by 26 rows. Milk and Bread are paid. Tea’s receipt for 2,250 is pending. Row 5 has two empty cells for totals. B6 subtracts Paid from Charge.
2. Press Ctrl+G, type `B5:C5` and press Enter. Press Alt+= once. Both totals appear immediately. Press Ctrl+S, wait for Saved and quit with Ctrl+Q. Check `dnacalc get bill.xlsx B5 C5 B6 E1`. E1 checks the full columns independently.
3. Post Tea’s payment with `dnacalc set bill.xlsx C3 2250 --out posted.xlsx`. Run `dnacalc get posted.xlsx B5 C5 B6 E1`, `dnacalc diff posted.xlsx` and `dnacalc print posted.xlsx --out posted.pdf`.
4. Repeat from [zero.xlsx](cases/paid85/zero.xlsx). C3 starts at zero with a format that shows zero as blank. The two original PNG prints are byte-identical. On another fresh blank.xlsx select B5:C5 as above, type `=SUM(B2:B4)` and press Ctrl+Enter instead of Alt+=. Save and post the receipt as before.

| [AutoSum with a gap](cases/paid85/blank-sum-posted.xlsx) | [Explicit range with the same gap](cases/paid85/blank-full-posted.xlsx) |
|---|---|
| ![All orders paid but only 1500 counted](cases/paid85/blank-sum-posted-crop.png) | ![All three payments counted and nothing due](cases/paid85/blank-full-posted-crop.png) |

**Observed** — In [the saved bill](cases/paid85/blank-sum.xlsx) AutoSum enters `SUM(B2:B4)` for charges and `SUM(C4:C4)` for payments. It drops the first 750 and leaves Tea out of the formula permanently. The balance says 3,000 both before and after the receipt. E1 falls from 2,250 to zero. All four formulas match in diff. Starting with a zero or entering the complete range gives 2,250 then zero.

**Expected** — The catalogue entry `grid.auto-sum` in `dnacalc skin catalogue --json` and `docs/guide/skinning/catalogue.json` describes looking for unbroken numbers when drafting one formula. It says selecting a line of blanks enters the totals. Explain that the terminal scans each column separately and commits both formulas without showing both ranges for review. Even a payment above a single gap can disappear from the total. For an account with pending receipts, specify the full rows with Ctrl+Enter or check every formula before using the balance. [Excel’s shortcut is unchecked](excel-questions.md).

**Reproduction** — 2/2 fresh directories. Run [balances.py](cases/paid85/balances.py) with Python 3 and the libraries-v0.3.1 wheel at `acc14436c7841b54be57c6c4e8afca6860dace9e` as in python.md. Then run [pay.py](cases/paid85/pay.py) with pexpect. A formula returning empty text and [a pending #N/A](cases/paid85/error.xlsx) also gave 3,000 after the receipt. Supplying 2,250 before AutoSum left nothing due. Verified 20 terminal sessions, 40 PDFs, 168 formula matches and all six inputs on each fully paid sheet.

## The same shortcut across three months gives 12,000 or 3,000 for a quarter worth 7,500

1. In a fresh directory open [running.xlsx](cases/paid85/running.xlsx) in the same terminal. B, C and E hold January to March. Hidden D holds the subtotal through February. H4 independently sums the six monthly sales. Select F2:F3 with Ctrl+G, press Alt+=, save and quit as above.
2. Run `dnacalc get running.xlsx F2 F3 F4 H4` and `dnacalc print running.xlsx --out quarter.pdf`. Repeat on [clear.xlsx](cases/paid85/clear.xlsx) with empty D2:D3. The original sheets print identically.
3. On fresh copies select F2:F3 and type `=SUBTOTAL(109,B2:E2)` followed by Ctrl+Enter. Save, quit and repeat the checks with fresh PDF names.

| [Hidden subtotal](cases/paid85/running-sum.xlsx) | [Hidden blanks](cases/paid85/clear-sum.xlsx) | [Explicit SUBTOTAL](cases/paid85/running-full.xlsx) |
|---|---|---|
| ![First two months counted twice](cases/paid85/running-sum-crop.png) | ![Only March counted](cases/paid85/clear-sum-crop.png) | ![All three months counted once](cases/paid85/running-full-crop.png) |

AutoSum enters `SUM(B2:E2)` with the subtotal and `SUM(E2:E2)` with the gap. Count Numbers counts four or one per order. Average for Tea gives 1,687.50 or 2,250 instead of 1,500. The search for adjacent numbers includes hidden cells. A single hidden blank stops it, while a subtotal extends it. Here the explicit SUBTOTAL skips the nested subtotal and spans the gap. The shortcut instructions should tell readers to inspect hidden columns before accepting totals across a row.

Reproduced in 2/2 fresh directories with [quarter.py](cases/paid85/quarter.py), including a control with D visible. Checked 24 more terminal sessions, 24 PDFs and 176 formula matches.
