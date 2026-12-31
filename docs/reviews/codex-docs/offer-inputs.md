# The loan preview rejects a list of rates at an address the reader never supplied

**Dead end when comparing offers.** Documentation gap in “A formula” in the Python and JavaScript guides under `docs/guide/libraries` at `fbcf6639f927f8a23733b1e7fdf0ba98ccb45597`. Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`.

1. In a fresh folder install the released wheel and npm archive following python.md and javascript.md. Run both guides through the named payment formula. In each language it shows 2,289.67. From `crates/calc-hosting-ffi/examples` copy mortgage.py and mortgage.js. Run `python3 mortgage.py` and `node mortgage.js`. Both print the three payments at 8%, 9% and 10%.
2. Run [terms.py](cases/terms64/terms.py) with Python 3 or [terms.mjs](cases/terms64/terms.mjs) with Node. Give the guide’s formula `=PMT(rate/12, months, -amount)` the sample’s row of three annual rates as the rate argument. Keep 240 months and 250,000.
3. Keep one rate of 9% and give months the column of two terms, 120 and 240. Finally put the three annual rates in B1:D1 and the two terms in A2:A3. Use the formula’s name method to give those ranges the names rate and months. Leave amount as a named argument.

**Observed** — Step 2 stops with “Names!A1 has 1 rows of 1 cells, and 3 values were given”. The second attempt reports two values for Names!A2. Neither address appears in the caller’s formula or data. Both calls fail before the guide’s problems check can run. Giving names to the two ranges produces all six quotes, including 2,249.31 for 240 months at 9%. Direct PMT gives the same table. COUNTIF finds two payments within 2,300.

**Expected** — Explain beside the examples that each named argument to `engine.formula` supplies one cell. The JavaScript package’s formulas.d.ts specifies this with CellInput. The Python guide says names can be supplied as arguments, and the mortgage samples demonstrate arrays of rates. A reader combining the two needs the extra step of filling a range and naming it, for example with `offers.name("rate", "=Sheet1!$B$1:$D$1")`. This limit applies before PMT runs, even with several offers to compare.

**Reproduction** — 2/2 fresh installations and processes per language. All four original mortgage runs matched their expected standard output. Node 25 also printed a module detection warning for mortgage.js on standard error.
