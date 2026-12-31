# After Cut refuses the visible refunds, Paste still moves a hidden 550 into the bank batch

**High for payment processing.** This is a gap in the terminal instructions. The refusal is visible. It does not say the earlier move is still pending. Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, guides at `b0bf095da98eb7e12151ec911259a33ff1259d26`.

1. In a fresh folder put the released CLI on PATH. Copy [refunds.xlsx](cases/retry63/refunds.xlsx) to again.xlsx. Run `dnacalc tui again.xlsx --locale en-US` in a 126×26 terminal. Desk shows three refunds marked Send, worth 340. Row 3 is filtered out. Its 550 is on hold.
2. From A1 press Down, Shift+Right twice and Shift+Down twice. Press Ctrl+X. The selection includes the hidden row. To narrow it to the three visible refunds, press Alt+; and then Ctrl+X again.
3. The terminal asks for one rectangular range. Press Ctrl+PageDown to Bank, Down to A2 and Ctrl+V. Press Escape, Ctrl+S, wait for Saved and quit with Ctrl+Q.
4. Run `dnacalc get again.xlsx 'Desk!B3' 'Bank!B3' 'Bank!B10'`, `dnacalc diff again.xlsx` and `dnacalc print again.xlsx --out again.pdf`. Inspect page two.
5. On fresh copies omit the first Ctrl+X, or press Escape just after the refusal. Also try Escape then Ctrl+C after the refusal, before switching sheets.

| Before switching sheets | Remaining on Desk | Held on Bank | Bank batch |
|---|---:|---:|---:|
| [Both cuts, same selection narrowed](cases/retry63/again.xlsx) | 0 | **550** | **890** |
| Only the second Cut | 890 | 0 | 0 |
| Escape after the refusal | 890 | 0 | 0 |
| [Escape then Copy after the refusal](cases/retry63/recover.xlsx) | 890 | 0 | 340 |

**Observed** — The second Cut gives the same message with or without the first. With the earlier Cut, Paste empties all four original rows. Bank now prints South’s 550 marked Hold among North’s three refunds. All six formulas pass diff. Undo after the paste restores the four entries. Redo moves them again. This is an internal paste in a single terminal. It needs no exchange with another program.

**Expected** — The command catalogue in `docs/guide/skinning/catalogue.json` and `dnacalc skin catalogue --json` says Visible Cells Only excludes hidden rows and Cut moves the selected range on Paste. Explain alongside the terminal instructions in `docs/user/README.md` that a selection split by a hidden row can be copied but cannot be cut as one. A rejected Cut can leave an earlier, larger Cut active. Warn which rows will move or cancel the earlier Cut. Press Escape before retrying. Copy transfers the visible items and keeps the originals, so check the batch before clearing anything. Retaining the first Cut may be intentional.

**Reproduction** — 2/2 fresh folders for each of seven routes, 14 terminal sessions, 28 PDF pages and 84 formula matches. Corresponding saved workbooks were byte-identical. With Python 3 and pexpect run [retry.py](cases/retry63/retry.py) beside refunds.xlsx. [make.py](cases/retry63/make.py) recreates the input with the libraries-v0.3.1 wheel at `acc14436c7841b54be57c6c4e8afca6860dace9e`.
