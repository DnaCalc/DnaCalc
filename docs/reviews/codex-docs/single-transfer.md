# Copying amounts one row at a time turns a note into a charge of 500

**Wrong data — a gap in the Python and JavaScript guides.** Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, guides at `ad16559e5643925bab657f9d831cab684c4ffb35`.

1. In an empty folder install the release wheel or npm package as in `docs/guide/libraries/python.md` or `javascript.md`. Run [batch13.py](cases/transfers/batch13.py) with `python3 batch13.py` or [batch13.mjs](cases/transfers/batch13.mjs) with `node batch13.mjs`.
2. Put the draft calculation `=5*100` as text and an amount of 75 into A2:A3 using a list. Read A2:A2 and A3:A3 and put each result into the corresponding range in B, for example `book["B2:B2"] = book["A2:A2"]`.
3. Copy both rows at once into C. Repeat the individual transfers into D, enclosing each result in a list of one row with one value. Total each column with SUM, save, reopen and fully calculate.
4. Compare the four totals and inspect [the saved file](cases/transfers/py-batches.xlsx) with `dnacalc text py-batches.xlsx` and `dnacalc diff py-batches.xlsx`, or use js-batches.xlsx.

**Observed** — Source, two-row transfer and wrapped transfer each total 75. Column B totals **575**. Even with both ends of the range specified, A2:A2 returns a string. Assigning that result makes B2 a working formula. All five formulas pass diff, including the unintended one.

**Expected** — A script copying the same values in different batch sizes should know when it needs to preserve the list itself. The shared guide says text starting with an equals sign becomes a formula outside a list. This behavior follows that rule. The missing detail in the language walkthroughs is that a range read stops returning rows when a batch shrinks to one cell. Warn readers copying literal values to wrap that result as `[[data]]` before assigning it.

**Reproduction** — 2/2 fresh folders and processes per language, each with a new engine for readback. These are ordinary workbook reads and writes, with no object model or formatting involved.
