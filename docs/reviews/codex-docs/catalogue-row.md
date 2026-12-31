# Writing the product before its price leaves 400 off the invoice

**High for scripts that add products.** This is a gap in the library instructions. The two files have different table boundaries, and the lookup correctly follows each boundary. Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, guides at `fbcf6639f927f8a23733b1e7fdf0ba98ccb45597`.

1. In a fresh folder install the released wheel as in `docs/guide/libraries/python.md`. Run `python3 listing.py` with [listing.py](cases/catalog68/listing.py). It makes [order.xlsx](cases/catalog68/order.xlsx) with two products in A1:B3. The order is for ten teas. Unlisted items cost 25 each.
2. Compare the two runs that add Tea just under the table. The first sets `book["A4"] = "Tea"` then `book["B4"] = "=E8+5"`. The second starts again and reverses these two lines. E8 holds the cost of 60.
3. With the released CLI on PATH, run `dnacalc get py-product.xlsx A4 B4 E4 E5 E6 E7`, `dnacalc diff py-product.xlsx` and `dnacalc print py-product.xlsx --out product.pdf`. Repeat with py-price.xlsx and price.pdf. Compare the new price at left with Unit price on the right.
4. As in section 2 of `docs/guide/LINUX.md`, run `dnacalc set order.xlsx A4 Tea B4 '=E8+5' --out cli.xlsx`. Check the same cells. Then run `dnacalc set py-product.xlsx E8 '=NA()' --out hold.xlsx` and check the invoice again.

| How the new row was written | Products | Printed Tea price | Invoice E5 | Check E6 |
|---|---|---:|---:|---:|
| [Product first](cases/catalog68/py-product.xlsx) | A1:B3 | 65 | **250** | 650 |
| [Price formula first](cases/catalog68/py-price.xlsx) | A1:B4 | 65 | 650 | 650 |
| One block of values, Tea and 65 | A1:B3 | 65 | **250** | 650 |
| Enter both, or use CLI set | A1:B4 | 65 | 650 | 650 |
| [Product first, then cost pending](cases/catalog68/hold-product.xlsx) | A1:B3 | #N/A | **250** | #N/A |

![Tea at 65 appears just outside the table, next to an invoice for 250](cases/catalog68/py-product.png)

[Writing the price first puts Tea inside the blue border and prints 650](cases/catalog68/py-price.png).

**Observed** — The formula in E4 looks up Tea in Products. E6 uses the same XLOOKUP with A2:A9 and B2:B9 and multiplies by ten. Both original files have the same inputs and formulas. All five formulas pass diff in each. Even re-entering Tea through CLI set leaves the short table unchanged. Raising the cost to 90 changes Check to 950 while Invoice stays at 250.

**Expected** — A reader adding a product needs to know how to get ten times 65 in either order. The shared library README explains setting and entering in terms of how values and formulas are read. It should also explain that the first write below a table can determine whether the row joins it. A plain value through the workbook setter left the row out. A formula through the same setter expanded the table. In Python, adding a row with ListRows.Add or resizing the table before writing kept the product in the list. Check ROWS before billing.

## Other languages and repeatability

1. In a fresh folder with order.xlsx install the local npm archive as in javascript.md and run `node listing.mjs` using [listing.mjs](cases/catalog68/listing.mjs).
2. In a new .NET 10 console project follow csharp.md with the two local packages. Put order.xlsx beside [Listing.cs](cases/catalog68/Listing.cs), use it as Program.cs and run `dotnet run`.
3. Follow c.md through the exports in the unpacked folder. Put order.xlsx and [listing.c](cases/catalog68/listing.c) there and run `cc listing.c $(pkg-config --cflags --libs dnacalc) -o listing && ./listing`. C uses dna_set for the name and dna_enter for the formula.

**Reproduction** — 2/2 fresh installs or extractions per language. Verified table ranges, cell values and 54 PDFs. All 264 formula checks passed. All 27 output workbooks were byte-identical to their counterparts in the second run.
