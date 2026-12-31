# Paying just the delivery fee marks a bill for 1,575 as paid

**High for scripts using the formula preview to decide what to collect.** Documentation gap in “A formula” in the Python and JavaScript guides under `docs/guide/libraries` at `07b9703acaef2f5a61e5b13712400e78ba8aad81`. Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`.

1. Install the local release wheel and npm archive in an empty folder as in python.md and javascript.md. Run the examples through the payment formula with named arguments. Both print 2,289.67.
2. Run [invoice.py](cases/freight81/invoice.py) with Python 3 and [invoice.mjs](cases/freight81/invoice.mjs) with Node. Each makes an invoice where Goods is defined as `=TEXT(1500,"#,##0.00")` and Delivery as `=75`. B1 and B2 show these values. Only 75 has been paid.
3. Compare the sheet’s `=SUM(Goods,Delivery)` with a direct SUM on the two values read back. Give the same two values to the guide’s standalone formula as named arguments. Check its problems, reads and steps. Record this preview in B6 and mark the invoice PAID in B7 if the payment covers it.
4. Change only Goods in the preview with its `name` method, giving it the original TEXT formula. Compare the steps again. Then repeat the named argument call with VALUE applied to the goods amount.
5. Using linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, run `dnacalc diff python.xlsx` and `dnacalc print python.xlsx --out bill.pdf` on [the saved invoice](cases/freight81/python.xlsx). Compare Balance and Collection. Repeat for node.xlsx with another output name.

| Route | Goods | Delivery | Bill |
|---|---|---:|---:|
| Sheet or direct SUM | Text “1,500.00” | 75 | 1,575 |
| Preview with named arguments | Text “1,500.00” | 75 | **75** |
| Same preview after defining Goods with TEXT | Text “1,500.00” | 75 | 1,575 |
| Preview after VALUE | Number 1500 | 75 | 1,575 |

**Observed** — Both lists of problems are empty. The two sets of preview steps show identical input values and different totals. The first reads Names!A1 and Names!A2. The second reads only Names!A2. The invoice reopens and prints with a balance of 1,500 and a collection instruction of PAID. All five formulas pass diff. B6 is a saved number.

**Expected** — The reader needs to know how to preserve the 1,575 bill when moving the same formula and values into a preview. Python’s formulas.py and JavaScript’s classes.js put each named argument in a cell. Even for a single amount, `ISREF(Goods)` gives TRUE. SUM skips text in that cell but counts the same numeric text supplied directly or returned by the named TEXT formula. This appears intentional. Explain the distinction beside the payment example and convert imported amounts with VALUE before supplying them as arguments.

**Reproduction** — 2/2 fresh installations and processes per language. The four files were byte-identical. In each of two [additional Python runs](cases/freight81/regional.py) across eight regions, all 64 nonzero amounts disappeared from the preview as named text arguments. The direct calls, named text constants and VALUE kept all 64, including the credits. All eight zero controls agreed.
