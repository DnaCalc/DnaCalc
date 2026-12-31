# Pressing Save in an untouched terminal window erases a payment already saved in another

**Data loss.** Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Guides at `8c25b1dd741f06bb030307e07819aa06b5cf5530`.

1. Put the released CLI on PATH. In an empty folder copy [invoice.xlsx](cases/receipts27/invoice.xlsx) to idle.xlsx. Run `dnacalc tui idle.xlsx` in two terminals in that folder. Wait for Ready in both. Leave the first untouched.
2. In the second press Right twice, Down, type `150` at C2 and press Enter. Press Ctrl+S, wait for Saved and press Ctrl+Q.
3. Run `dnacalc get idle.xlsx C2 C4 D4` to verify [the saved receipt](cases/older27/idle-paid.xlsx). Paid is 150 and the balance is 450. The second terminal session is over.
4. In the first terminal press **Ctrl+S** without making a single edit. Wait for Saved. Press Ctrl+Q. Repeat the get command, then run `dnacalc diff idle.xlsx` and `dnacalc print idle.xlsx --out idle.pdf`.
5. Repeat from scratch, once quitting the first window without saving and once entering 450 at C3 in the first window before saving. Compare with reopening before entering 450. [older.py](cases/older27/older.py) tries these paths with Python 3 and pexpect beside invoice.xlsx.

| Action in the older window | First receipt C2 | Second C3 | Total paid | Balance |
|---|---:|---:|---:|---:|
| Quit without saving | 150 | empty | 150 | 450 |
| [Save without editing](cases/older27/idle.xlsx) | **empty** | empty | 0 | 600 |
| Enter the other receipt and save | **empty** | 450 | 450 | 150 |
| Quit, reopen, enter the other receipt and save | 150 | 450 | 600 | 0 |

**Observed** — Both windows say Saved. The older one gives no warning that the file changed. The printed invoice again asks for money already received. All seven formulas pass diff. The same loss occurs if a script saves C2 with `dnacalc set idle.xlsx C2 150 --out idle.xlsx` in place of step 2.

**Expected** — Saving an unchanged workbook should leave a newer payment intact. A window about to replace a changed file should warn first. The release command catalogue describes saving to the source file. The terminal introduction in `docs/user/README.md` and the file versus open workbook distinction in `docs/user/agents.md` leave out the risk of using both together. Readers should close an old window without saving and reopen before further entry. If it has edits of its own, use Save As under a different name and compare the two copies.

**Reproduction** — 2/2 fresh folders, five runs in each with ten new 126×26 terminal sessions per folder. The saved workbooks matched byte for byte between runs. The writes were sequential.

## The same loss in the loan App

1. Copy [planner.xlsx](cases/last-field/planner.xlsx) to save.xlsx in a new folder and run `dnacalc tui save.xlsx --app`. Do not type anything.
2. In another terminal run `dnacalc set save.xlsx B1 300000 B2 0.08 --out save.xlsx` then `dnacalc get save.xlsx B1 B2 B4`. Check the monthly payment of 2,201.29.
3. In the untouched App press Ctrl+S, wait for Saved and press Ctrl+Q. Repeat the get command. Compare with simply quitting a fresh run of the App after step 2.

Ctrl+S restores 200,000 at 5% and the old payment of **1,073.64**. Quitting alone preserves 300,000 at 8%. There is no draft input in the App. All 35 formulas pass diff before and after. [idle.py](cases/older27/idle.py) reproduced both results in 2/2 more fresh folders, using planner.xlsx and pexpect.
