# A blank final argument prices a missing product at 1,000 in Python and JavaScript

**Wrong data when translating a worksheet or C call.** Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, guides at `487f6c21b10b0bd94f058cc0533047cc2b9bef87`.

1. In a fresh directory install the release wheel or npm archive following `docs/guide/libraries/python.md` or `javascript.md`. Run [price-row.py](cases/price-row.py) with `python3 price-row.py` or [price-row.mjs](cases/price-row.mjs) with `node price-row.mjs`.
2. The first row lists product codes 100, 200 and 300. Their prices on the second row are 500, 1000 and 1500. Look up code **250**. Compare a direct function result stored in A5 with `=HLOOKUP(250,A1:C2,2,)` in B5 after saving and reopening. The direct call supplies `dnacalc.Missing` or `undefined` as its fourth argument.
3. As a cross-check unpack the C package and set both environment variables as in `c.md`. Put [price-row.c](cases/price-row.c) in the unpacked directory. Run `cc price-row.c $(pkg-config --cflags --libs dnacalc_functions) -o prices && ./prices`. This sends the same four cases to the C function. Error 2042 means #N/A.

| Fourth argument | C | Worksheet | Python and JavaScript direct |
|---|---:|---:|---:|
| Only three arguments supplied | 1000 | 1000 | 1000 |
| Explicit missing argument | #N/A | #N/A | **1000** |
| FALSE | #N/A | #N/A | #N/A |
| TRUE | 1000 | 1000 | 1000 |

**Observed** — A5 is the price of code 200. Both wrappers remove the final missing argument before calling the library. The worksheet still has the final comma. The two answers survive in the same file.

**Expected** — The common guide calls the headers the contract. The JavaScript guide, Python functions module and C header all describe a marker for an argument left out. Readers need to know that at the end of the list the wrappers treat that marker as a shorter call, while C distinguishes the two. For product codes, pass false explicitly to require an exact match. This concerns direct library calls, with no editing dialog or changes to the formula.

**Reproduction** — 2/2 fresh installs and processes per language. The Linux CLI also showed 1000 beside #N/A in all four saved files.
