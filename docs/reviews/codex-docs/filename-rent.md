# Opening Jan.xlsx as shown in the guides changes rent due from 1,000 to zero

**High.** Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, guides at `0534775bedf796b5afb47e639b531693aaef93b3`.

1. In a fresh folder put [Jan.xlsx](cases/rent-month/Jan.xlsx). D2 takes the first three letters of the workbook name from `CELL("filename",A1)`. E2 uses SUMIF to select the rent for that month. The saved values are Jan and 1000. Check with `dnacalc diff Jan.xlsx` using linux-v0.3.0.
2. Install the 0.3.1 wheel as in `docs/guide/libraries/python.md` and run [self.py](cases/rent-month/self.py) with `python3 self.py`. For Node use the npm archive as in `javascript.md` and run [self.mjs](cases/rent-month/self.mjs) with `node self.mjs`.
3. Each program opens the same file in separate engines, first with the bare filename used in the guide's loan example and then with its absolute path. Compare D2 and E2 on opening and after full calculation.
4. Compare `dnacalc get Jan-relative.xlsx D2 E2 --json` with `dnacalc get Jan-absolute.xlsx D2 E2 --json` after Python. The Node outputs are Jan-rel-node.xlsx and Jan-abs-node.xlsx.
5. For C put the original workbook and [month.c](cases/rent-month/month.c) together in the unpacked library folder. Set the two paths in `c.md` and run `cc month.c $(pkg-config --cflags --libs dnacalc) -o month && ./month`.

**Observed** — With just Jan.xlsx both programs give an empty month and 0 due, even after full calculation. The [saved copy](cases/rent-month/Jan-relative.xlsx) holds those results. The CLI reads Jan and 1000 when it recalculates that copy. With the absolute path both programs read and save Jan and 1000. C isolates the difference to two characters. Opening `Jan.xlsx` gives 0 and opening `./Jan.xlsx` gives 1000. Neither reports a refusal.

**Expected** — All three spellings identify one saved workbook. Its name and the amount due should agree. Readers of “A workbook” need to know that the name supplied on opening affects calculations. Supply a full path, including when passing bytes in Node. This happens with one workbook before any save or rename.

**Reproduction** — 2/2 fresh directories per language, with a new engine per spelling. Both initial files passed both CLI checks.
