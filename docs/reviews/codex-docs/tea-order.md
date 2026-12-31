# Saving a milk order makes the next three teas free

**High — an order worth 195 prints at zero.** Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, CLI v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, guides at `f892b84e054faeac5a4a4eb4696c398e02beb184`.

1. In an empty directory put the published CLI on PATH. Copy in [Sales.xlsx](cases/tea52/Sales.xlsx), [py-milk-save.xlsx](cases/tea52/py-milk-save.xlsx) and [py-milk-sum.xlsx](cases/tea52/py-milk-sum.xlsx). Run `dnacalc get Sales.xlsx A4 B4` to check Tea at 65. Run `dnacalc diff py-milk-save.xlsx`. Three milks at 150 cost 450.
2. As in section 2 of `docs/guide/LINUX.md`, run `dnacalc set py-milk-save.xlsx B1 Tea --out order.xlsx --json`. Run `dnacalc get order.xlsx B1 B3 B4`, `dnacalc diff order.xlsx` and `dnacalc print order.xlsx --out order.pdf`.
3. Repeat with the second milk file. It has one extra calculation in B5 summing the linked price column. Neither the lookup nor the total uses B5. Also try Bread at 200 and Cocoa, absent from the list.
4. For the terminal use fresh copies of the milk files. Run `dnacalc tui py-milk-save.xlsx`, press Right to B1, type Tea, press Enter and Ctrl+S, wait for Saved and leave with Ctrl+Q. Repeat the checks on the edited file.

| Replacement product | Saved milk file | With the extra sum |
|---|---:|---:|
| Tea | **0** | 195 |
| Bread | **0** | 600 |
| Cocoa | Hold | Hold |

**Observed** — XLOOKUP finds the product and returns numeric zero. The bill checks ISNUMBER before multiplying. The [saved tea order](cases/tea52/cli-Tea-save.xlsx) reports zero refusals and both formulas pass diff. In `xl/externalLinks/externalLink1.xml` the first milk file retains all three names but just the price of milk. The file with B5 retains all three prices.

## Even the open price list gives zero after Save

1. In another fresh directory install the published Python wheel following `docs/guide/libraries/python.md`. Run `python3 tea.py` using [tea.py](cases/tea52/tea.py). This creates the price list and both starting files. The order uses `=XLOOKUP(B1,'[Sales.xlsx]Sheet1'!A2:A4,'[Sales.xlsx]Sheet1'!B2:B4,"Hold")`.
2. Keep both books open in one engine. Change Milk to Tea before the first save, then repeat from scratch with a save of the milk bill immediately before the change. Compare direct reads, a full workbook calculation and a read of the order total through Range.Value2.
3. On the same Sales.xlsx run [tea.mjs](cases/tea52/tea.mjs) with Node and the local npm package. For C# use [Tea.cs](cases/tea52/Tea.cs) as Program.cs in a .NET 10 console project with DnaCalc.Excel 0.3.1 and run `dotnet run`.

**Observed** — Changing the product before saving gives 195. Saving the milk order first gives zero on the next order, even after full calculation. A Range.Value2 read of the bill before export restores 195. The price list stays open and still reads 65 throughout. No source price was changed or missing.

**Expected** — Three teas cost 195. Saving an earlier order should leave the other products available for the next lookup. The library guides should warn that a linked lookup can keep only the selected price on save. Check the price against the open source before export. For a reusable order without the source open, include the whole price table in the workbook. The Linux guide’s diff check alone cannot verify other product choices.

**Reproduction** — 2/2 fresh directories and processes per language and CLI route. Checked 66 files against PDF and saved link data with 150 formula matches. Another 12 terminal sessions gave the same six results per run. How Excel treats the incomplete saved list is [unverified](excel-questions.md).
