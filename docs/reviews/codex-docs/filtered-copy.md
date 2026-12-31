# Copying visible sales leaves a filtered-out branch in the terminal's clipboard

**High — the wrong figures can go into another program.** Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Guides and catalogue at `0354694cb47f90a30077b521e7c3ef08512fc721`.

1. Put the released `dnacalc` on PATH. In a fresh directory copy [north.xlsx](cases/north.xlsx) to `book.xlsx`. Run `dnacalc tui book.xlsx`. This sheet is filtered to North. B2 and B4 show 150 and 65, B5 totals 215. South's 200 in B3 is filtered out.
2. From A1 press Right, Down, Shift+Down, Ctrl+C. This first copy spans B2:B4. The terminal receives all three amounts.
3. Press Escape and Ctrl+Home. Repeat Right, Down, Shift+Down. This time press **Alt+;** for Visible Cells Only before Ctrl+C.
4. Press Right four times and Down twice to reach F5. Paste with Ctrl+V, then press Escape, Ctrl+S and Ctrl+Q. Run `dnacalc get book.xlsx F5 F6 F7 --json`.
5. To compare the terminal output with that internal paste, run [north-copy.py](cases/north-copy.py) in another empty folder containing north.xlsx using `python3 north-copy.py` with pexpect installed. It makes its own book.xlsx and performs steps 1–4. It records only the clipboard writes sent by this program to its terminal. Run the same get command.

**Observed** — Internal paste gives 150, 65 and an empty cell. The first Ctrl+C sends the terminal a clipboard update containing 150, 200, 65. The second sends no update or warning. No later update comes before exit. A terminal that accepted the first copy still has **415 worth of sales**, including the hidden 200, even after this attempt to copy only 215.

**Expected** — `dnacalc skin catalogue` describes Alt+; as excluding hidden rows and columns. Section 7 of MAKE_A_VIEW links to TERMINAL_APP.md, whose section 2 says copied cells also go to the terminal's clipboard as text. The terminal should receive 150 and 65, or the user should be told that only internal paste has the new selection. The guide needs to distinguish the two destinations when filtering splits a selection.

**Reproduction** — 2/2 fresh 126×24 terminal sessions, each with both copies and an internal paste. Verified the emitted OSC 52 text and saved cells. No graphical clipboard was accessed. This copy succeeds in the workbook, with no request to select a single rectangle.
