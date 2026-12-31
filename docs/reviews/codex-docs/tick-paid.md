# The terminal can insert Paid checkboxes but cannot find the command to tick them

**Dead end for marking a group of orders paid.** Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Guides at `c5ae92db9d107392081215c8ee7e35312d30ba49`.

1. Start in an empty directory with the release CLI on PATH and [bills.xlsx](cases/paid25/bills.xlsx). Run `dnacalc skin catalogue --json`. Find `grid.insert-checkboxes` and `grid.toggle-checkboxes`. Both list the condition `block:grid && mode:ready && writable`.
2. Copy bills.xlsx to group.xlsx. Run `dnacalc tui group.xlsx` at 126×26. Move Right twice and Down once to C2. Press Shift+Down twice to select C2:C4 under Paid. Press `/`, type `Insert Checkbox` and press Enter. The three empty cells become unchecked boxes. D5 still shows 415 due.
3. Press `/` and type `Tick or Clear Checkbox`. Read the search result. Press Escape. Repeat with `tick` and then `checkbox`. Press Escape after each search. Save with Ctrl+S and quit with Ctrl+Q. Check `dnacalc get group.xlsx C2 C3 C4 D5`.
4. Repeat on a fresh copy with just C2 selected for the searches. On a third copy after inserting the boxes, press Ctrl+Home, Right twice and Down. Type `TRUE` then Enter three times, once per order. Save and check the same cells. Alternatively run `python3 paid.py` with [paid.py](cases/paid25/paid.py), bills.xlsx and pexpect to try all three paths.

**Observed** — The full command name and `tick` both give “No command has these words.” Searching for `checkbox` offers only Insert Checkbox. The orders remain unpaid. Typing TRUE checks the boxes and reduces the amount due from 415 to zero. All five formulas pass diff in all three files.

**Expected** — Section 2 of `docs/design/front-end/TERMINAL_APP.md`, linked by MAKE_A_VIEW §7, says the command palette opens every command by name. Both the release catalogue and `docs/guide/skinning/catalogue.json` describe setting the selection's boxes to the opposite of the active one. Tell terminal readers which commands they can actually reach and how to mark individual orders with TRUE or FALSE. These are checkboxes in cells, with no linked objects or macros.

**Reproduction** — 2/2 fresh folders with independently generated workbooks. Six new terminal sessions exited normally. Desktop and browser unchecked.
