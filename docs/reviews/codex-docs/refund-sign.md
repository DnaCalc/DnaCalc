# Flash Fill turns two refunds into charges and the terminal prints 795 due instead of 505

**High for anyone splitting receipts into columns.** Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c` and libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Guides at `09ef964092a49686e6350d52587d5b7d400c2697`.

1. In a fresh folder put the released CLI on PATH. Copy [receipts.xlsx](cases/credits54/receipts.xlsx) to trial.xlsx. Each receipt is the four characters `POS-` followed by the signed amount. B2 and B3 have the text examples 150 and 200. The bill in C8 says Hold until all six amounts are available. D removes exactly four characters and checks the total.
2. Run `dnacalc tui trial.xlsx` in a 128×24 terminal. Follow Flash Fill in section 5 of `docs/user/classic-grid.md`. Press Ctrl+G, type `B2:B7`, press Enter, then Ctrl+E. Try Escape to dismiss the proposed values. Press Ctrl+S, wait for Saved and quit with Ctrl+Q.
3. Run `dnacalc get trial.xlsx B4 B6 C8 D8`, `dnacalc diff trial.xlsx` and `dnacalc print trial.xlsx --out trial.pdf`. Repeat without Escape, then with Ctrl+Z in place of Escape.
4. Try [underscore.xlsx](cases/credits54/underscore.xlsx), which uses `POS_`, and [example.xlsx](cases/credits54/example.xlsx), which includes the first refund as a third example. For a replay install the wheel as in the Python guide and run [receipts.py](cases/credits54/receipts.py) with Python 3 and pexpect in an empty folder. It creates the three originals and operates the terminal.
5. Run [automated.py](cases/credits54/automated.py) beside the originals with the same wheel. This uses the Python guide's application object to call FlashFill on B2:B7.

| Action | First refund | Second refund | Printed due |
|---|---:|---:|---:|
| [Ctrl+E](cases/credits54/filled.xlsx), also with Escape | 65 | 80 | **795** |
| Ctrl+E then Undo | Blank | Blank | Hold |
| [Ctrl+E with underscore](cases/credits54/control.xlsx) | −65 | −80 | **505** |
| Include a negative example | −65 | Blank | Hold |

**Observed** — Ctrl+E immediately fills all four blanks. There is no preview to cancel. The last hyphen in `POS--65` is the minus sign. The split leaves just `65`. The same happens with `POS--80`. Both refunds are added instead of subtracted, a difference of 290. Python gives the same two totals. Both routes refuse the fill with a negative example.

**Expected** — The grid guide describes a preview of up to eight values before applying. Explain in the terminal introduction that the change is immediate, Escape leaves it in place and Ctrl+Z reverses it. Two positive examples cannot tell the reader which hyphen will be used. For a fixed four-character prefix, `=VALUE(RIGHT(A2,LEN(A2)-4))` keeps the sign and totals 505. This is a guidance gap about an ambiguous pattern and the missing review. I did not check Excel's inference or the graphical grid.

**Reproduction** — 2/2 fresh directories per route. The two sets of ten workbooks matched byte for byte. All 14 printed pages agreed with their saved totals. All 196 formula checks passed, including those on the inflated bills.
