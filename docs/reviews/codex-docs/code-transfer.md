# Transferring a price list with Value2 makes product 12 cost 85 instead of 260

**High — two text codes become the same number.** Documentation gap in `docs/guide/libraries/README.md`, `python.md` and `javascript.md` at `487f6c21b10b0bd94f058cc0533047cc2b9bef87`. Linux x64, Python 3.14.4 and Node 25.8.1, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`.

1. Install the wheel or npm package in a fresh folder as in the corresponding guide. Run [codes8.py](cases/codes/codes8.py) with Python 3 or [codes8.mjs](cases/codes/codes8.mjs) with Node.
2. The scripts combine the guides' array, object model and XLOOKUP examples. Set A1:B2 to two rows with text codes. Product `0012` costs 85 and product `12` costs 260. Read the range through Value2.
3. Assign that array to D1:E2 through Value2 and to G1:H2 through ordinary workbook assignment. In each list look up its second code against its own two rows.
4. Save, reopen and recalculate. Compare A3, D3 and G3. The saved results can also be checked with `dnacalc text py-codes.xlsx` or `dnacalc text js-codes.xlsx` on the [Python](cases/codes/py-codes.xlsx) and [Node](cases/codes/js-codes.xlsx) files.

**Observed** — The Value2 read preserves both strings. The Value2 write converts both to numeric 12, so D3 returns the first product's **85**. A3 and G3 return **260**. All three results survive reopening. No long numbers, cross-workbook objects or Copy calls are involved.

**Expected** — The common guide says setting stores the supplied values as they are. It should distinguish workbook assignment from the object model's Value2 setter on General cells. The latter can interpret strings as typed input, even inside a two-dimensional array. For these codes, passing the same array to the workbook setter preserves the distinction. Whether the Value2 conversion matches Excel is a separate question.

**Reproduction** — 2/2 fresh directories and separate processes per language, including full recalculation in new engines.

**C# cross-check** — In a fresh .NET 10 console project with DnaCalc.Excel 0.3.1, use [InvoiceCodes.cs](cases/InvoiceCodes.cs) as Program.cs. Its first test needs [Text.xlsx](cases/charge/Text.xlsx) and [General.xlsx](cases/charge/General.xlsx) in the project. Run `dotnet run` and check the Prices and Reopened lines. Both read 260, 85, 260 in 2/2 fresh projects.

## The benchmark’s label step also looks up a different product

Linux x64, `tools/model-drive/README.md` and driver at `2bba8acff03a48263a7ccfde45d34d29d8ed648e`, same released library.

1. Run `cargo build -p model-drive --locked` from the checkout and put the debug executable on PATH. Set `lib` to the absolute path of the C release's lib/libdnacalc.so. In a fresh folder put [prices.xlsx](cases/drive-label/prices.xlsx), [text.xlsx](cases/drive-label/text.xlsx) and cases [general](cases/drive-label/general.drive.json), [text](cases/drive-label/text.drive.json) and [sku](cases/drive-label/sku.drive.json). [labels17.py](cases/drive-label/labels17.py) makes these five files with the release wheel.
2. Run `model-drive run general.drive.json --route lib --out lib-general --library "$lib" --threads 1`. Repeat with `--route model --out model-general`. Both runs give the label step a prefix of 10E and ask for two repetitions. The worksheet looks up the resulting code in its price list.
3. Run `model-drive compare lib-general model-general`. Check the after lines for D2, F2 and G2 in the two price.answers.tsv files. Repeat with text.drive.json and sku.drive.json, using new output directories.

**Observed** — Both runs succeed. Compare correctly exits 1 with six differences. The lib route ends on text 10E2 and quotes **260**. The model route treats 10E2 as scientific notation, looks up number 1000 and quotes **900**. ISTEXT confirms the change. The controls both give 260 on both routes and compare matches all nine lines.

**Expected** — The driver README describes label as writing text ending in a number. Readers comparing results need to know the routes can supply different inputs. The model route writes through Value2. For product codes like 10E2, formatting the destination as Text first worked. The SKU prefix also stayed text in General.

**Reproduction** — 2/2 fresh folders, each with six independent driver runs, newly generated workbooks and empty output folders. No Excel or Windows route was tested.

## Empty text loses a fee waiver in a General cell

Same library and CLI releases, guides at `56909d80981e241045f79a959738f1271cc5b022`.

1. Install the local releases as above in a fresh folder. Run [waiver.py](cases/waiver40/waiver.py) with Python 3. Run [waiver.mjs](cases/waiver40/waiver.mjs) with Node beside [fees.xlsx](cases/waiver40/fees.xlsx) to clear the copies and repeat the transfers.
2. The four trips have a charge of 125, a waiver formula returning empty text, an unpriced trip and an explicit zero. Each column adds 75 for each unpriced trip using ISBLANK. Read B2:B5 with Value2. Check the empty string for Blue and the separate blank for Gold.
3. Compare General cells written through the workbook, General and Text cells written through Value2 and Paste Special Values. Run `dnacalc text fees.xlsx` and `dnacalc print fees.xlsx --out fees.pdf`. Repeat with copy.xlsx.

The Value2 write to General clears the empty string. SpecialCells(4) now picks both D3 and D4. **The bill prints 275.** Every other route picks only the unpriced trip and prints **200**. All four columns of copies look identical above the total. When text carries a waiver, use workbook assignment or Paste Special Values to keep it distinct from a missing fee. The Text destination also worked here.

Reproduced in 2/2 installations per language. Full recalculation and all four PDFs agreed with the saved totals. All 24 formula checks passed.

## A terminal transfer keeps 007 on the printed order but cuts the charge from 750 to 300

Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Guides at `e7eda5eba4ecb56d28e30247dbe3ae2ec85b1efe`.

1. In a fresh folder put the released CLI on PATH with [order.xlsx](cases/code41/order.xlsx). The catalogue prices text 007 at 250 and number 7 at 100. The order is for three units. A2 has the format `000`.
2. Try the agent guide’s apostrophe example with `dnacalc set order.xlsx A2 "'007" --out source.xlsx --json`. Run `dnacalc get source.xlsx A2 C2 D2`. The [source](cases/code41/source.xlsx) holds text 007, price 250 and charge 750.
3. Copy order.xlsx to padded-out.xlsx. In a 126×26 terminal with clipboard support run `dnacalc tui source.xlsx`. Press Down, Ctrl+C and Ctrl+Q. Run `dnacalc tui padded-out.xlsx`. Press Down and use the terminal’s paste command. Save with Ctrl+S, wait for Saved and quit with Ctrl+Q.
4. Run `dnacalc get padded-out.xlsx A2 C2 D2`, `dnacalc diff padded-out.xlsx` and `dnacalc print padded-out.xlsx --out order.pdf`. Compare with `dnacalc print source.xlsx --out source.pdf`.
5. Repeat with [text.xlsx](cases/code41/text.xlsx) or [general.xlsx](cases/code41/general.xlsx) as the destination. Also try typing `'007` directly in A2, and copying the text code from E2 to A2 with Ctrl+C and Ctrl+V inside a fresh copy of order.xlsx.

**Observed** — The [transferred order](cases/code41/padded-out.xlsx) prints **007** beside a unit price of **100** and a charge of **300**. The clipboard carries the three digits. The paste stores number 7 and the format restores both zeros in print. Both formulas match in diff. Undo removes the entry and Redo restores 300. General also gives 300 but displays 7. [Text](cases/code41/text-out.xlsx), typing and internal paste all give 750. Pasting the four characters `'007` instead keeps the apostrophe as part of the code and gives Unknown.

**Expected** — A reader moving the order needs to know how to preserve the product code. Section 2 of `docs/design/front-end/TERMINAL_APP.md` explains that the terminal clipboard carries text. It should also explain that receiving cells can interpret those digits as a number even while the display stays identical. For these codes, use a Text destination or type the apostrophe as part of the edit.

**Reproduction** — 2/2 independent directories. [makecodes.py](cases/code41/makecodes.py) creates the templates with the 0.3.1 Python wheel. After step 2 run [codes.py](cases/code41/codes.py) with Python 3 and pexpect. It passes the exact text emitted by one private terminal to another using bracketed paste. Verified 26 terminal sessions, 18 PDFs and 36 matching formulas. No desktop clipboard was used.
