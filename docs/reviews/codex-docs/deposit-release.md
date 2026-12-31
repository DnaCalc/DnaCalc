# Entering half the invoice amount releases an order with 1,000 still due

**High for dispatch.** Linux x64 CLI linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Skinning guide and Omarchy README at `07b9703acaef2f5a61e5b13712400e78ba8aad81`.

1. In a fresh folder put the released CLI on PATH with [amount-live.xlsx](cases/pay80/amount-live.xlsx), [cell-live.xlsx](cases/pay80/cell-live.xlsx) and [amount-live.json](cases/pay80/amount-live.json). Both workbooks use the same App. Received is bound to Deposit. In the first workbook that name holds the number zero. In the second it points to D2, which holds zero.
2. Run `dnacalc skin validate amount-live.json --workbook amount-live.xlsx` and repeat on cell-live.xlsx. All four bindings pass in both. Run `cp amount-live.xlsx order.xlsx` and `dnacalc tui order.xlsx --app` in a 126×26 terminal. Leave the default en-US region.
3. Received already has focus. Type `1,000` including the comma and press Enter. Check Dispatch and Balance, press Ctrl+S, wait for Saved and quit with Ctrl+Q. Reopen the App and check the same fields.
4. Quit with Ctrl+Q. Run `dnacalc text order.xlsx`, `dnacalc get order.xlsx B2 B3 B4 B5 B6`, `dnacalc diff order.xlsx` and `dnacalc print order.xlsx --out order.pdf`. Repeat on a fresh copy of cell-live.xlsx. Then try `1000` without the comma on both originals.
5. For the batched version use [amount-batched.xlsx](cases/pay80/amount-batched.xlsx) and [cell-batched.xlsx](cases/pay80/cell-batched.xlsx) with [amount-batched.json](cases/pay80/amount-batched.json). After Enter check for a star, then press End, Shift+Tab and Enter to Apply before saving.

| Entry against 2,000 | Saved Deposit | Dispatch | Still due |
|---|---|---|---:|
| [1,000 into the named constant](cases/pay80/amount-live-comma.xlsx) | Text `"1,000"` | **RELEASE** | 1,000 |
| [1,000 into the named cell](cases/pay80/cell-live-comma.xlsx) | Number 1000 in D2 | HOLD | 1,000 |
| 1000 into either | Number 1000 | HOLD | 1,000 |
| 2,000 into either | Text or number | RELEASE | 0 |

**Observed** — The reopened Apps both show 1,000 received. The first prints RELEASE beside 1,000 still due. The test `=IF(Deposit>=B1,"RELEASE","HOLD")` compares text with a number. The subtraction `=B1-Deposit` uses the numeric amount. All five formulas pass diff. With `1,000.50` in en-US or `1000,50` in de-DE the first App releases the order with 999.50 due. The second holds it.

**Expected** — Both should hold the order until 2,000 is received. “Bind cells” in `docs/guide/skinning/index.html` accepts defined names and explains when a field writes its input. Tell authors that a numeric name can become text on entry even when an identical field backed by a cell accepts the number. A name referring to a numeric cell worked in both modes. Checking ISNUMBER before release also distinguishes the two cases. Converting with VALUE worked for all the amounts above.

**Reproduction** — 2/2 fresh folders with independently generated files. For all 40 entries and PDFs, run [payment.py](cases/pay80/payment.py) then [enter.py](cases/pay80/enter.py) in each folder with Python 3, pexpect and libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Each run gave six premature releases with the named constant and zero with the named cell. All 200 formula checks passed.

**Clearing the field** — In eight further fresh sessions, type 0 and press Backspace before Enter. The constant became empty text and released the order four times. The balance and VALUE test both gave #VALUE! on paper. Clearing the named cell kept HOLD and 2,000 due all four times.
