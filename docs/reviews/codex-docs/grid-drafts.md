# Looking at the worksheet discards all three starred loan entries

**High — lost work before Apply.** Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, guides at `c9239e7d044048ac07627ba47474ea29cbfec377`. Tested the terminal App only.

1. In a fresh folder put the released CLI on PATH. Copy [planner.xlsx](cases/grid-drafts/planner.xlsx) to peek.xlsx. This is the skinning guide's loan planner with batched inputs. Run `dnacalc tui peek.xlsx --app` in a 120×30 terminal.
2. Press Tab for Loan. Type `240000`, Tab, `0.08`, Tab, `16`, Enter. Check that all three entries have stars.
3. Press `/`, type `Show Grid` and press Enter. Make no changes. Press `/`, type `Show App` and press Enter.
4. Look at the three fields. Press End, Shift+Tab and Enter to Apply. Save with Ctrl+S and quit with Ctrl+Q. Run `dnacalc get peek.xlsx B1 B2 B3 B4 --json` and `dnacalc diff peek.xlsx`.
5. Repeat on two fresh copies, once skipping step 3 and once pressing F9 in its place. Or run `python3 peek15.py` with [the script](cases/grid-drafts/peek15.py), planner.xlsx and pexpect.

**Observed** — No prompt on leaving the App. All three stars are gone on return and the fields have reverted. The [saved loan](cases/grid-drafts/peek.xlsx) is still 200,000 at 5% over 30 years, payment 1,073.64. In both controls, Apply saves [240,000 at 8% over 16 years](cases/grid-drafts/stay.xlsx), payment 2,219.82. All 35 formulas match in every file.

**Expected** — The skinning guide's section on page inputs describes Apply and Discard as separate actions. The terminal guide describes switching between the App and sheet in the same workbook. Looking at a schedule before committing should preserve the starred inputs or warn before discarding them. Tell readers to check the worksheet before drafting and to Apply before switching views. This affects completed fields even when the user never presses Escape, closes the book or edits the grid.

**Reproduction** — 4/4 fresh folders running the three routes, with a new terminal and file per route. Both controls passed every time. The final two runs also tested the terminal guide's other way to switch views. Start with `dnacalc tui peek.xlsx`, use `/` and Show App, enter all three drafts, then press Esc to see the sheet and return via Show App. This fourth route in the script lost all three entries in 2/2 trials. In a separate trial, undoing a previous applied change also left the three drafts available.
