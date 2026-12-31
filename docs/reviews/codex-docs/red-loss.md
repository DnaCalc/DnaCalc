# Copying a red loss through the terminal clipboard turns a break-even ledger into a gain of 800

**High for transfers between programs.** Documentation gap in the terminal instructions at `0534775bedf796b5afb47e639b531693aaef93b3`. Linux x64, CLI linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`.

1. In a fresh folder put the released CLI on PATH and copy [ledger.xlsx](cases/ledger/ledger.xlsx) there. Run `dnacalc text ledger.xlsx`. B2 holds −400 and B3 holds 400. The format `0.00;[Red]0.00` marks losses in red. [ledger10.py](cases/ledger/ledger10.py) makes the file with the published 0.3.1 wheel.
2. Follow the terminal introduction in `docs/user/README.md`. On a colour terminal with clipboard support run `dnacalc tui ledger.xlsx`. From A1 press Right, Down, Shift+Down and Ctrl+C. January is red and February is in the normal colour.
3. Press Right and Ctrl+V to copy the cells into C2:C3. Press Escape, Ctrl+Home, Right three times and Down. At D2 use the terminal's own paste command to insert the clipboard text. Press Ctrl+S and Ctrl+Q. Inspect the three totals with `dnacalc text ledger.xlsx`.
4. For a repeatable test without a desktop clipboard, in a fresh directory with the original ledger.xlsx and pexpect installed run [copy10.py](cases/ledger/copy10.py) with `python3 copy10.py`. It feeds this program's exact clipboard output back as a terminal paste. Run `dnacalc text default.xlsx` and `dnacalc diff default.xlsx`. The script also repeats the steps with `--colors workbook`.

**Observed** — The text sent to the terminal consists of two lines of `400.00`. [The saved copy](cases/ledger/default.xlsx) shows the effect.

| Entries | January | February | Total |
|---|---:|---:|---:|
| Original | −400 | 400 | 0 |
| Internal paste | −400 | 400 | 0 |
| Terminal paste | 400 | 400 | 800 |

All three formulas pass diff. The loss of sign happens when copying the displayed text. The original cells are intact.

**Expected** — Section 2 of `docs/design/front-end/TERMINAL_APP.md`, linked by MAKE_A_VIEW, distinguishes copying whole cells from copying text. Readers need to know that colour can carry the only indication of a loss, and the text loses it. To transfer figures this way, use a format with an explicit minus sign. With `0.00;[Red]-0.00` all three totals were zero.

**Reproduction** — 2/2 fresh colour terminal sessions per colour mode, using independent workbooks and 110×24 private terminals. Confirmed the red output and the clipboard bytes. No system clipboard was read. The same text also went out with colour disabled.
