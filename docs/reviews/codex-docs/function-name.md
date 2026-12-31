# Defining a price change function succeeds, but the sheet silently uses another function

**Wrong data risk in scripts.** Python 3.14.4 and Node 25.8.1 on Linux x64. Published libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Python and JavaScript guides at `0354694cb47f90a30077b521e7c3ef08512fc721`.

1. Install the wheel or npm archive in a fresh folder as in `docs/guide/libraries/python.md` or `javascript.md`.
2. Follow “A function of your own” with [prices.py](cases/prices.py) or [prices.mjs](cases/prices.mjs). Run `python3 prices.py` or `node prices.mjs`. Both register DELTA and PRICE_DELTA to subtract the old price of 100 from the new price of 115.
3. Compare the direct call, standalone formula and sheet. Check the DELTA call counter and the description from the engine's list. To see the saved totals, use `dnacalc text prices-py.xlsx` or `dnacalc text prices-js.xlsx`.

**Observed** — Registration succeeds. The direct call gives 15. The formula and C1 give 0, D1 with PRICE_DELTA gives 15, and E1 saves 0 for the change on 1,000 units. The registered DELTA was called zero times. The catalogue explains why. Excel's DELTA compares for equality, returning 1 for equal numbers and 0 otherwise.

**Expected** — The guides should say that a built-in name takes precedence even when registration succeeds. Check the function list first and choose a distinct name such as PRICE_DELTA. A reader following the guide can otherwise take a plausible zero as the result of their own calculation, losing the 15,000 change. This is a gap in the registration guidance. The built-in equality result is correct. No VBA or imported formula is involved.

**Reproduction** — 2/2 fresh installations in each language, including the saved results in all four files.
