# Removing a completed order puts SHIP over 30 units with only six in stock

**High for dispatch.** The table says WAIT. On the same printout Gold’s bar carries Blue’s instruction. Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Guides and catalogue at `8c5e88cbc7b4ae23379049e4aad89fad3f7c1188`. [Excel behaviour is unverified](excel-questions.md).

1. In a fresh folder put the released CLI on PATH and save [queue.xlsx](cases/queue74/queue.xlsx) there. Copy it to removed.xlsx. Run `dnacalc print queue.xlsx --out before.pdf` as in section 2 of `docs/guide/LINUX.md`. Each chart label gets SHIP or WAIT from that order’s formula in D. Red and Blue can ship. Gold must wait.
2. Run `dnacalc tui removed.xlsx --locale en-US` at 126 columns by 26 rows. Press Down to A2, then `/`, type `Delete Sheet Rows` and press Enter. This is `classic.delete-rows` in `dnacalc skin catalogue --json`. Press Escape, Ctrl+S, wait for Saved and exit with Ctrl+Q.
3. Run `dnacalc get removed.xlsx D2 D3 B5`, `dnacalc diff removed.xlsx` and `dnacalc print removed.xlsx --out after.pdf`. Compare the labels above the two bars with the Dispatch column.
4. Run `dnacalc set removed.xlsx C2 1 --out fewer.xlsx`. This reduces **Blue’s** stock from 20 to one. Print fewer.xlsx to a fresh PDF. Gold’s bar now says WAIT. Neither Gold’s quantity nor its stock changed.
5. Compare [aligned.xlsx](cases/queue74/aligned.xlsx), made by plotting only the two remaining orders. In Bash run `diff <(dnacalc text removed.xlsx) <(dnacalc text aligned.xlsx)` as in the agent guide’s “Workbooks in Git”. The listings match. Print aligned.xlsx.

| [After deleting Red](cases/queue74/removed.xlsx) | Chart made for the two remaining orders |
|---|---|
| ![Blue has no label. Gold says SHIP above a bar for 30, despite WAIT in D3.](cases/queue74/removed.png) | ![The same rows and amounts with SHIP on Blue and WAIT on Gold.](cases/queue74/aligned.png) |

**Observed** — All three formulas pass diff. The chart still plots the correct 12 and 30. The saved chart XML keeps three label links for two orders. The first link is now `Sheet1!#REF!`. The second, on Gold, points to D2, Blue’s decision. The link to Gold’s D3 has no bar. Recalculation leaves the wrong label in place. Undo before saving restores the original chart. Redo reproduces the wrong one.

**Expected** — The label should stay with the order whose quantity it describes. If removing a row breaks that association, warn the reader before the chart is used. The Linux printing and terminal instructions should tell readers to check linked labels against their rows after a deletion. Neither the text comparison nor a matching formula count catches this. Building the chart for just the remaining orders or hiding Red instead kept the labels on the right orders. Hiding leaves Red in the SUMIF total.

**Reproduction** — 2/2 fresh folders, six independent terminal sessions. Verified the references, reopened values, 24 PDFs and 82 formula matches. To repeat the full set with Python 3, install the wheel as in python.md and run [queue_chart.py](cases/queue74/queue_chart.py), [terminal.py](cases/queue74/terminal.py) with pexpect and [compare.py](cases/queue74/compare.py). Run step 4, then [read.py](cases/queue74/read.py) to list each label’s formula and text. Deleting through EntireRow in Python gives the same printed result as the terminal.

**Inserting an order** — In both runs the same script inserted Rush before Blue. It requested 25 against five in stock. The [printed chart](cases/queue74/py-Insert.png) gave Rush Blue’s SHIP, Blue Gold’s WAIT and Gold the number 30. The sheet still gave the right three decisions.

**How often labels changed** — With queue.xlsx beside [check_orders.py](cases/queue74/check_orders.py), run `python3 check_orders.py` in a fresh folder. It tries all eight combinations of stock high or low, removing each order in turn. In each of two runs, 16 of 24 deletions left a blank label. Four of those 16 also reversed another order’s instruction, twice each way. Removing the last order kept both surviving labels correct in all eight trials. Hiding an order and deleting an empty row farther down each kept every visible label correct in 24 of 24 trials.
