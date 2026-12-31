# The terminal saves an old total without saying why two cells are blank

**High — a saved file can combine today's quantities with yesterday's total.** Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. User guide at `0354694cb47f90a30077b521e7c3ef08512fc721`.

1. Put the released `dnacalc` on PATH. In an empty folder copy [holdings.xlsx](cases/holdings.xlsx) to `book.xlsx`. This automatic workbook uses synthetic saved results. No live price lookup is needed. Run `dnacalc text book.xlsx` to see a price of 150, two units, value 300 and fee 10.
2. In a terminal run `dnacalc tui book.xlsx` as in `docs/user/README.md`. Press Down to inspect A2, then Right to select B2. Type 3 and press Enter.
3. Press Up and Right to see the formula in C2. Press F9 to calculate, Ctrl+S to save and Ctrl+Q to leave.
4. Run `dnacalc text book.xlsx` and `dnacalc get book.xlsx A2 B2 C2 D2 --json`.

**Observed** — A2 and C2 look empty even when selected. The formula line shows the formulas, including `=A2*B2` in C2. The status reads Ready and then Saved without any refusal or reason. The fee changes to 15. The saved row now contains 150, **3, 300**, 15. Only the separate get command explains that STOCKHISTORY and the dependent value could not be calculated. Both numbers are held over from the original file.

**Expected** — The introduction under “A formula that DNA Calc cannot calculate” says DNA Calc refuses it and says what is missing. The terminal should identify the two refused cells and warn that the old total will remain in the saved file. At the saved price three units would give 450. The program has no current price and should not guess one. Readers need to know to inspect refusals before passing a saved file to anything that reads cached results.

**Reproduction** — 2/2 fresh 100×24 terminal sessions on independent copies. Both exited normally after saving. The old result concerns a dependency whose formula was left intact.

**Terminal App check** — With the same release and guides at `ad16559e5643925bab657f9d831cab684c4ffb35`, use [cost.xlsx](cases/position/cost.xlsx) and [cost2.xlsx](cases/position/cost2.xlsx). They add the same bindings to this example. The first page uses [a sentence and table](cases/position/cost.json), the second [an individual result and table](cases/position/cost2.json).

1. Run `dnacalc tui cost.xlsx --app`, type 3 in Units, press Enter, check the result, press Ctrl+S and Ctrl+Q. Repeat with cost2.xlsx.
2. Alternatively run [refuseapp.py](cases/position/refuseapp.py) with Python 3 and pexpect in a new folder with both original workbooks and JSON files. It checks the bindings, runs the sessions on copies and shows the saved results.

In 2/2 fresh pairs both tables left Price and Value empty. The first page said “Position value .” and Ready. The individual result on the second page explicitly said “calculation refused”. All four files saved three units with 300 still in the result. An App author can expose the refusal by including a separate value part for the amount.

## The terminal clipboard carries those blanks into a bill

Same Linux release, guides at `c5ae92db9d107392081215c8ee7e35312d30ba49`. This time there are no previous answers for the two refused cells.

1. Put [prices.xlsx](cases/value26/prices.xlsx) in a fresh directory with the released CLI on PATH. Run `dnacalc get prices.xlsx A2 C2 E7 --json`. A2 and C2 are refused. The existing bill in row 7 totals 765. [build.py](cases/value26/build.py) makes the file with the Python wheel at `acc14436c7841b54be57c6c4e8afca6860dace9e`.
2. Copy prices.xlsx to refusal.xlsx. Run `dnacalc tui refusal.xlsx` at 126×25. From A1 press Down, Shift+Right three times and Ctrl+C. Press Escape, Ctrl+Home and Down six times to reach A7. Paste with the terminal's own text paste command. Save with Ctrl+S and exit with Ctrl+Q.
3. Check [the result](cases/value26/refusal.xlsx) with `dnacalc get refusal.xlsx A7 B7 C7 D7 E7 --json`. On fresh copies try rows 3, 4 and 5 instead. Then copy row 2 again and use the workbook's Paste Values command at A7, omitting Escape after Ctrl+C.
4. To try all six routes, including Paste Values from row 5, run `python3 quote.py` with [quote.py](cases/value26/quote.py), pexpect and the original prices.xlsx. It reads only the OSC 52 data emitted in its private terminal and returns those exact bytes as a paste.

**Observed** — Row 2 sends an empty field, 2, another empty field and 10, exactly like row 3 with actual blanks. Both clear the old price and amount. E7 now bills **10** for two units, just the fee. Row 4 transfers #N/A and the total shows #N/A. Row 5 gives 310. Paste Values refuses row 2 because there is no current calculated value, keeping 765. It accepts row 5 and gives 310.

**Expected** — The distinction between refused cells and blanks should survive the transfer, or the user should get a warning. The clipboard description in section 2 of `docs/design/front-end/TERMINAL_APP.md` should explain the loss. Within a workbook, Paste Values caught this refusal. The terminal's text paste could no longer tell what was missing.

**Reproduction** — 2/2 fresh folders, twelve independent terminal sessions in all. No desktop clipboard or online price service used.
