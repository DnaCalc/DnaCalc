# The terminal has no Go To Special command to pick out missing fees

**Dead end for filling only genuinely empty cells.** Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Guides at `1f58442364ba29018e67f290ee02708e8a335cf1`.

1. In a fresh folder put the released CLI on PATH beside [fees.xlsx](cases/fees38/fees.xlsx). The standard charge is 75. Red and Gold still need charges, Blue has a waiver formula returning empty text and Green already has a fee of 25. Run `dnacalc skin catalogue --json` and find `classic.go-to-special`.
2. Run `dnacalc tui fees.xlsx --locale en-US` in a 126×28 terminal. Press Ctrl+G, type `B2:B5` and press Enter. Three of the four cells look empty. Press `/` and type `Go To Special`. Check the list and press Escape. Repeat with `Select Blanks`, `Blanks` and `Special`.
3. From the same range try `Select Constants` and press Enter. Reselect the range and repeat with `Select Formulas`. Check the addresses. Quit with Ctrl+Q. [search.py](cases/fees38/search.py) repeats the searches with Python 3 and pexpect.
4. Run `dnacalc text fees.xlsx`. Check B3 before filling the two missing fees with `dnacalc set fees.xlsx B2 75 B5 75 --out keyed.xlsx`. Run `dnacalc print keyed.xlsx --out keyed.pdf`. For a comparison, run [missing.py](cases/fees38/missing.py) in a fresh directory with the Python wheel from libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. It creates the original and uses Range.SpecialCells(4) on B2:B5.

**Observed** — The full command and both searches for blanks give “No command has these words.” Special offers only Paste Special. Select Constants picks B4 and Select Formulas picks B3. Neither gives the needed pair. Python selects B2 and B5, leaving the waiver in B3. [Its result](cases/fees38/filled.xlsx) and the explicit CLI edit both print a total of 175.

**Expected** — Section 2 of `docs/design/front-end/TERMINAL_APP.md`, linked from MAKE_A_VIEW, says the palette opens every command by name. Both the release catalogue and `docs/guide/skinning/catalogue.json` list Go To Special for a ready grid. Section 9 of `docs/user/classic-grid.md` describes Blanks as excluding formulas that return empty text. The terminal instructions should say which selections are available here and tell readers to check for formulas before filling apparently blank fees.

**Reproduction** — 2/2 fresh folders, seven terminal sessions in each. All 14 sessions exited normally. Both library runs and the two explicit CLI edits kept the waiver. Graphical views unchecked.
