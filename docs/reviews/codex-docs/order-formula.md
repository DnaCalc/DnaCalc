# The recommended comparison misses a change that takes tea and bread off the bill

**High for reviewing order forms.** The two copies start with identical inputs, results and printed pages. Only one still charges for the next item. Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, guides at `9dfabff335557760d2d969c2a675be985edb9504`.

1. Put the CLI on PATH in a fresh directory. Copy [old.xlsx](cases/compare89/old.xlsx) and [book.xlsx](cases/compare89/book.xlsx) there. Both initially sell two units of milk at 150. Only D2 has a formula.
2. In Bash follow “Workbooks in Git” in `deploy/agent-skill/dnacalc/SKILL.md`, linked from `docs/user/agents.md`. Compare the two existing files and inspect the total.

   ```sh
   dnacalc text book.xlsx
   diff <(dnacalc text old.xlsx) <(dnacalc text book.xlsx)
   echo $?
   dnacalc get old.xlsx D2 --json
   dnacalc get book.xlsx D2 --json
   ```

3. Add ten units of tea at 75 to each copy. Run `dnacalc set old.xlsx B3 10 --out old-tea.xlsx --json`, `dnacalc diff old-tea.xlsx` and `dnacalc print old-tea.xlsx --out old-tea.pdf`. Repeat with book in place of old throughout. Compare the D2 lines again.

| [Original plus tea](cases/compare89/old-tea.xlsx) | [Revision plus tea](cases/compare89/book-tea.xlsx) |
|---|---|
| ![Order total 1050](cases/compare89/old-tea-crop.png) | ![Same quantities and prices, order total 300](cases/compare89/book-tea-crop.png) |

**Observed** — The first comparison prints nothing and exits 0. Both D2 lines give `=SUM(B2:B4*C2:C4)` and 300. Even get reports the same formula. After the edit, the comparison shows the different totals but still gives the same formula. Both pass diff. Adding five breads instead gives 625 and 300. Changing the milk quantity to seven gives 1,050 in both.

**What changed** — To regenerate the pair, install the wheel as in python.md and run [orders.py](cases/compare89/orders.py), then `bash compare.sh` with [compare.sh](cases/compare89/compare.sh). The script assigns D2’s Range.Formula back to itself in the revision. The original stores an array formula in D2 alone. The revision stores an ordinary formula. The library’s `book.formula("D2")` now shows `=SUM(@B2:B4*@C2:C4)`. The two @ signs restrict the multiplication to row 2. No results spill into other cells in either workbook.

**Expected** — The guide describes a cell-by-cell comparison of changes. A reader reviewing this one formula needs to see that it no longer takes all three rows. The guide should warn that the listing omits the distinction between these formula types. Compare the library’s displayed formulas and test a second line item. Writing the original Formula2 back kept all three rows in the bill. Entering the listed formula with set on the revision also restored them, again without a change in the initial listing.

**Reproduction** — 2/2 fresh installations and independently generated pairs. Verified the XML for D2, full recalculation, 32 PDF pages, 32 formula matches and identical JSON listing lines before the orders changed. No Git settings changed.
