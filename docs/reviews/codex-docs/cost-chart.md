# The C++ price report prints purchasing costs from outside the print area

**High for price lists shared with customers.** The sheet still shows Coffee at 4.00. Beside it the chart reveals that it costs 2.00. A different saved selection is enough to change the chart. All amounts are invented. Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, guides and objects.cpp at `9dfabff335557760d2d969c2a675be985edb9504`.

1. In a clean checkout follow “Excel's objects in C++” in section 2 of `docs/architecture/LINUX_ADDINS.md`. Run the listed cargo xtask, cc and clang++ commands. Place the locally compiled objects.xll in a new folder with [costs.xlsx](cases/prices90/costs.xlsx) and [prices.xlsx](cases/prices90/prices.xlsx). Put the released CLI on PATH.
2. Compare the files in Bash with `diff <(dnacalc text costs.xlsx) <(dnacalc text prices.xlsx)`. Both contain the same unit costs in K1:L4. The print area ends at J. The first opens with K2 selected and the second with A1:B4 selected. Both have empty space for the sample report.
3. Run the example’s command on each copy using only the trusted local build. Check the return values and print the saved reports.

   ```sh
   for book in costs prices; do
       dnacalc run "$book.xlsx" --macro FILL_REPORT --addin "$PWD/objects.xll" --macro-level unguarded --out "$book-report.xlsx" B5 D1 --json
       dnacalc diff "$book-report.xlsx" --json
       dnacalc print "$book-report.xlsx" --out "$book.pdf"
   done
   diff <(dnacalc text costs-report.xlsx) <(dnacalc text prices-report.xlsx)
   ```

4. Look at the chart title and bars in each PDF. For the exact series compare `unzip -p costs-report.xlsx xl/charts/dnaChart.xml` with the same part of prices-report.xlsx.

| [K2 selected](cases/prices90/costs-report.xlsx) | [A1:B4 selected](cases/prices90/prices-report.xlsx) |
|---|---|
| ![Unit cost chart shows Tea 1, Coffee 2 and Milk 0.50](cases/prices90/costs-crop.png) | ![Price chart shows Coffee 4, Tea 2.50 and Milk 1.25](cases/prices90/prices-crop.png) |

**Observed** — Both text comparisons exit 0 without a difference. Both formula checks pass, B5 gives 7.75 and D1 lists the three correct selling prices. With K2 selected, the chart uses L2:L4 and labels from K2:K4. The separate cost list stays outside the printed page but the chart reveals all three costs. Selecting A1:B4 produces a Price chart with just the three selling prices. Selecting A1 alone adds the 7.75 total as a fourth bar. Selecting empty G6 produces a chart with no series.

**Expected** — The guide describes filling, sorting and charting a price table. A reader should know that the sample calls AddChart2 without specifying the table and that the saved selection determines what gets plotted. This may be normal selection behaviour. The missing instruction matters when reusing a sheet that already contains figures. Start with A1:B4 selected and check the series or the actual printed page before sharing. The sample’s readback checks the table alone.

**Reproduction** — 2/2 fresh directories with independent builds of objects.xll. To make all four inputs, run [lists.py](cases/prices90/lists.py) with the libraries-v0.3.1 Python wheel at `acc14436c7841b54be57c6c4e8afca6860dace9e`, then `bash lists.sh` with [lists.sh](cases/prices90/lists.sh). Verified that only the selection differs among the input workbook parts. Checked eight saved charts, eight PDFs and eight PNGs. Corresponding workbook parts and image crops matched across runs.
