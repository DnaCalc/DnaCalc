# A script cannot read a growing list with the address its formula uses

**Dead end for a dynamic range read.** Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. C header from the release. Guides at `0354694cb47f90a30077b521e7c3ef08512fc721`.

1. In an empty folder unpack the published Linux C archive as in `docs/guide/libraries/c.md`. Enter its directory and run `export PKG_CONFIG_PATH=$PWD/lib/pkgconfig LD_LIBRARY_PATH=$PWD/lib`.
2. Put [list.c](cases/list.c) there and run `cc list.c $(pkg-config --cflags --libs dnacalc) -o list && ./list`.
3. The program uses the SORT example from the Python guide with three prices in B1:B3. D1 sorts the prices into three cells. E1 uses `=SUM(D1#)`, where # means the whole list starting at D1. Compare the rectangular read with the final read by that same list address.

**Observed** — D1:D3 contains 10, 20, 30 and E1 gives 60. The last call returns status 1 with `"D1#" names no cells of this workbook`. In Python, after the same assignments, `book["D1#"]` also raises ExcelError, but `book.application.get("Range", "D1#").Value2` returns all three prices.

**Expected** — The shared guide calls the C headers the contract. The Cells section of dnacalc.h says “An address is what a formula could say”. Here the formula already uses that address successfully. The guide should flag this limit on direct reads. A fixed D1:D3 works only when the length is known. The Range call above also works when the reader needs the address to cover the result automatically.

**Reproduction** — 2/2 fresh C extractions and builds. Python control repeated in both directories with fresh engines.
