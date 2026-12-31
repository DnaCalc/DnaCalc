# The price list starts printing costs and margins without a change in the recommended comparison

**High for reviewing a customer PDF.** Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Instructions linked from `docs/user/agents.md` in `deploy/agent-skill/dnacalc/SKILL.md` at `073564bf387cde6b0e2d772daeb3bdb480598a6e`.

1. In a fresh folder start Bash with the released CLI on PATH. Put [old.xlsx](cases/prices48/old.xlsx) and [book.xlsx](cases/prices48/book.xlsx) there. Both have prices in B, costs in C and margins in D. The only change inside the XLSX is removal of `hidden="1"` from the definition of columns C and D.
2. Follow “Workbook files” and “Workbooks in Git”. Run `dnacalc text book.xlsx`, then `diff <(dnacalc text old.xlsx) <(dnacalc text book.xlsx)` and `echo $?`.
3. Run `dnacalc print old.xlsx --out old.pdf` and `dnacalc print book.xlsx --out book.pdf`. Compare the headings and the figures on the single page in each. Run `dnacalc diff book.xlsx`.
4. Repeat the comparison and print with [price.xlsx](cases/prices48/price.xlsx) and [area.xlsx](cases/prices48/area.xlsx) in place of book.xlsx. The former changes Blue’s price. The latter leaves all columns visible and limits printing to A1:B3.

| Compared with old.xlsx | Text comparison | What prints for Blue |
|---|---|---|
| Columns C and D revealed | **No change**, exit 0 | Price 750, **cost 250, margin 500** |
| Price changed, costs still hidden | Price and margin changed, exit 1 | Price 775 |
| Print area set | Print area added, exit 1 | Price 750 |

**Observed** — Both original listings include the costs and margins, with no indication of which columns will print. Even the JSON lines match. Both formulas pass the separate recalculation check. The new PDF also gives away Red's cost of 175 and margin of 25.

**Expected** — The guide describes the listing as showing “everything a file holds, one line a cell”. A reader checking a price list needs to know that the comparison omits row and column visibility and filters. Review the actual PDF before sending it. A print area restricted to the two customer columns kept the costs off paper here and showed up in the comparison. Both workbook files still contain the costs.

## An unchanged total can hide a switch of branch

1. In the same setup run `diff <(dnacalc text North.xlsx) <(dnacalc text South.xlsx)` with [North.xlsx](cases/prices48/North.xlsx) and [South.xlsx](cases/prices48/South.xlsx).
2. Run `dnacalc print North.xlsx --out North.pdf` and repeat for South. Compare both products and the subtotal.

The comparison exits 0. Filtering the same four rows for North prints 750 and 200. South prints 700 and 250. Even the saved SUBTOTAL of 950 and its recalculation agree in both files. Neither comparison identifies the two prices the customer will actually see.

**Reproduction** — 2/2 fresh directories with independent wheel installations and new CLI processes. [prices.py](cases/prices48/prices.py) generates all six files with libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Verified the XML change, both comparisons, 20 formula matches and all 24 PDF pages including prints after recalculation. No Git settings changed.
