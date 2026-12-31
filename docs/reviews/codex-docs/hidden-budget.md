# Pasting North’s two visible budgets silently overwrites South’s hidden 200

**High — the hidden amount is lost on save and the last visible budget stays out of date.** Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, guides at `ad16559e5643925bab657f9d831cab684c4ffb35`.

1. Put the unpacked Linux CLI on PATH. In a fresh folder copy [budget.xlsx](cases/revisions/budget.xlsx) to book.xlsx. Run `dnacalc text book.xlsx`. North has 150 and 65 in B2 and B4. South has 200 in B3. A filter shows only North.
2. Run `dnacalc tui book.xlsx`. To update North from the Revised column, press Right twice, Down, Shift+Down. Press Alt+; for Visible Cells Only, then Ctrl+C. The selection contains 100 and 60, totaling 160.
3. Press Left to reach B2, then Ctrl+V. No overwrite question appears. Press Escape, Ctrl+S and Ctrl+Q. Run `dnacalc text book.xlsx` and `dnacalc diff book.xlsx`.
4. On a fresh copy try selecting just the two visible destination cells too. After Left, press Shift+Down and Alt+; before Ctrl+V. On another copy, copy C2 to B2 and C4 to B4 individually. To run all three cases in private terminals with pexpect installed, put [branch13.py](cases/revisions/branch13.py) beside budget.xlsx and run `python3 branch13.py`.

| Paste destination | North B2 | Hidden South B3 | North B4 | North subtotal |
|---|---:|---:|---:|---:|
| [Start at B2](cases/revisions/together.xlsx) | 100 | **60** | 65 | 165 |
| Visible cells only | 150 | 200 | 65 | 215 |
| [One at a time](cases/revisions/each.xlsx) | 100 | 200 | 60 | 160 |

**Observed** — The first paste puts North’s second revision in the next physical row, still hidden on reopening. Selecting visible cells at the destination instead stops with “Select one rectangular range of worksheet cells.” All saved totals agree with their inputs, so both formulas pass diff even in the damaged copy. This uses the workbook’s internal paste throughout. No system clipboard is involved in the transfer.

**Expected** — A person updating North needs warning before replacing South’s figures. The command catalogue says Visible Cells Only leaves out hidden rows and columns. It works on the source. The terminal instructions should explain that a paste starting at B2 can still overwrite hidden rows and that the overwrite review described in section 4 of `docs/user/classic-grid.md` did not appear here. Use individual destinations or check the unfiltered rows before saving. I have not verified how Excel handles this destination.

**Reproduction** — 2/2 fresh directories, three independent 126×24 terminal sessions in each, all exited 0. The worksheet XML still marks row 3 hidden in all six outputs.

**Recovery check** — With the original budget.xlsx, run [undo.py](cases/revisions/undo.py) with Python 3 and pexpect. Pressing Escape and Ctrl+Z after the paste restored all three budgets. Ctrl+Y repeated the hidden overwrite. Using the Paste Values command instead of Ctrl+V also put 60 in B3. Each check ran in 2/2 fresh folders and all six outputs passed diff.
