# Supplying sales as Q1 and Q2 gives a half-year total of zero

**Wrong data from a gap in the guide.** Python 3.14.4 and Node 25.8.1 on Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Guides at `487f6c21b10b0bd94f058cc0533047cc2b9bef87`.

1. In a new directory install the published wheel or npm package following `docs/guide/libraries/python.md` or `javascript.md`. Run [quarters.py](cases/quarters.py) with Python 3 or [quarters.mjs](cases/quarters.mjs) with Node.
2. As in “A formula”, supply two named inputs to `=Q1+Q2`. Use 125 for Q1 and 375 for Q2. Print the result, the list of cells read and the list of problems.
3. Repeat with `sales_Q1` and `sales_Q2` in both the expression and the arguments. Then use the original expression and put the two amounts into Q1:Q2 using the guide's cell assignment example.

**Observed** — The first call accepts both amounts and gives **0** with no problems. The list of reads contains Sheet1!Q1 and Sheet1!Q2. Those cells are empty. The second call reads Names!A1 and Names!A2 and gives 500. The third reads the populated cells on Sheet1 and also gives 500.

**Expected** — The Python guide says names can be given as arguments. Both guides need to explain that a valid identifier in the reader's language can be an address in Excel. Q1 and Q2 mean the first two cells in column Q, even when supplied as argument names. The address interpretation makes sense. The risk is silently accepting inputs that cannot supply the two quarters. Use names like sales_Q1 or fill the cells directly. This needs no workbook, edits to the Names sheet or custom functions.

**Reproduction** — 2/2 fresh directories, processes and engines per language. Both controls passed every time.
