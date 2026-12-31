# Copying a price row can stop a script even when it handles worksheet errors

**Dead end during a batch transfer.** Linux x64, Node 25.8.1 and Python 3.14.4 with libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Guides at `2bba8acff03a48263a7ccfde45d34d29d8ed648e`.

1. In an empty folder install the released npm package as in `docs/guide/libraries/javascript.md`. Run [transfer17.mjs](cases/price-row/transfer17.mjs) with `node transfer17.mjs`.
2. The script uses the guide's two error examples for a price in A2, first `=1/0`, then `=STOCKHISTORY("MSFT", 46000)`. B2 has a fee of 10. It reads A2:B2 and passes the resulting row directly to `book.set("A3:B3", row)`. A3:B3 start at 90 and 5. Repeat with a price of 150.
3. In the installed package follow Workbook.get and Workbook.set in index.d.ts to Answer, CellValue and Input in formulas.d.ts.
4. With the released wheel installed as in `python.md`, run [transfer17.py](cases/price-row/transfer17.py) with `python3 transfer17.py`. It catches the guide's ExcelError separately from TypeError.

**Observed** — Both scripts copy #DIV/0! and 10 successfully. Both copy 150 and 10. On STOCKHISTORY the read succeeds and the first element is Unsupported. The transfer stops before either destination changes.

- JavaScript throws DnaCalcError with “a cell cannot hold [object Object]”. The declaration says get returns a cell value or rows of cell values, both accepted by set. The list of possible cell values omits Unsupported, even though the comment on get mentions it.
- Python raises `TypeError: '_Unsupported' object is not iterable`. An `except dnacalc.ExcelError` handler alone misses it.

**Expected** — Refusing to store a missing calculation as a price makes sense. Readers need to know that a successful range read can contain something they cannot write back. The JavaScript return type should account for this case. The guides should explain how to check each element for Unsupported before copying a row and use `why` on its address. Checking only for CellError misses it.

**Reproduction** — 2/2 fresh installations and processes per language. Checked the TypeScript declarations by inspection. TypeScript compilation not checked: needs a download.
