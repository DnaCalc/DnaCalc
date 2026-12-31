# Entering an ID on the Names sheet changes a fixed fee in Python and JavaScript

**High — wrong totals with no warning.** Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, guides at `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. In a fresh folder install the release wheel or Node package as in `docs/guide/libraries/python.md` or `javascript.md`. Copy [roster.py](cases/roster.py) or [roster.mjs](cases/roster.mjs) alongside it and run `python3 roster.py` or `node roster.mjs`.
2. Follow the two examples under “A formula” together. The script supplies `fee=25` to `=fee*COUNTA(Roster!A1:A3)`, fills the cells with IDs 10, 11 and 12, then changes the first ID to 19. Read the value after each write.
3. Compare the second pair of results. Only the sheet name in the formula and addresses changes, from Roster to Names.

**Observed** — Both libraries give 75 twice on Roster. On Names they give **30 then 57**. Every list of problems is empty. Each answer uses the first ID as the fee, even though the script never changes the fee.

**Expected** — All four answers should be 75. Changing an ID leaves three populated cells at 25 each. Both packages use `Names!A1` for the first named argument internally (Python `formulas.py` and JavaScript `classes.js`). Neither guide reserves this address. Readers combining the examples need to know that column A on Names can overwrite their parameters and that a different sheet name avoids this conflict.

**Reproduction** — 2/2 clean installations per language, independent interpreters and new formulas for each sheet. Both control pairs passed each time.
