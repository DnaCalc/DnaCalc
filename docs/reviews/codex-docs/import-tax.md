# Two items worth 215 come to 2,015 when the tax example runs in Node

**High for invoices made from imported rates.** A gap between the two JavaScript examples, with ordinary JavaScript addition accounting for the difference. Linux x64, Node 25.8.1, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Guides and first add-in at `9dfabff335557760d2d969c2a675be985edb9504`.

1. In a fresh folder put the released npm archive and [tax.mjs](cases/sales90/tax.mjs). Follow `docs/guide/libraries/javascript.md` with `npm install ./dnacalc-*.tgz` and run `node tax.mjs`. The test uses “A function of your own” to register FIRST.GROSS with the exact price calculation from `docs/guide/linux/first-addin/functions.js`.
2. Check D7 against section 4 of `docs/guide/LINUX.md`. It gives 115 for 100. Now compare rows 2 and 3 with 4 and 5. Each pair has one tax-free item at 100 and one at 100 with 15% tax. The first pair has rates imported as the strings `"0"` and `"0.15"`. The second pair has numbers.
3. Put the released CLI on PATH. Check [rates.xlsx](cases/sales90/rates.xlsx) with `dnacalc text rates.xlsx`. The script reopens the workbook, calculates in full and copies the results as values to [invoice.xlsx](cases/sales90/invoice.xlsx). Run `dnacalc print invoice.xlsx --out invoice.pdf`.
4. Put the five files from `docs/guide/linux/first-addin/` in the same folder. Run `dnacalc diff rates.xlsx --addin manifest.xml --macro-level guarded --json` and then `dnacalc recalc rates.xlsx --addin manifest.xml --macro-level guarded --out addin.xlsx`. Inspect [the add-in result](cases/sales90/addin.xlsx) with `dnacalc text addin.xlsx`.

| Rate in C | Node FIRST.GROSS | Office FIRST.GROSS | FIRST.GROSS after VALUE | Sheet multiplication |
|---|---:|---:|---:|---:|
| Text 0 | 1,000 | #VALUE! | 100 | 100 |
| Text 0.15 | 1,015 | #VALUE! | 115 | 115 |
| Number 0 | 100 | 100 | 100 | 100 |
| Number 0.15 | 115 | 115 | 115 | 115 |

![Printed import total 2,015 against 215 with VALUE and on the sheet](cases/sales90/invoice-crop.png)

**Observed** — Both Node calculations give 2,015 for the import. The failure check returns undefined. The PDF retains the extra 1,800. With the Office add-in, diff flags exactly D2, D3 and D6. All other 13 formulas match.

**Expected** — The two items should total 215 or visibly fail the rate check. The Office sample’s functions.json declares the rate as a number. Reusing the calculation through engine.define leaves that declaration behind. With the text rate, adding 1 makes the string `"10.15"`, which multiplication by 100 converts to 1,015. No exception occurs. The guides should tell readers that the manifest’s parameter checks come from the Office host. Supply numeric rates or convert the imported decimal text in the sheet first. Here `=FIRST.GROSS(B3,VALUE(C3))` gave 115 in both hosts.

**Reproduction** — 2/2 fresh folders, local npm installations and Node processes. Each run used two engines. Both PDFs showed 2,015 and both control totals of 215. The original and reopened workbooks were byte-identical across both runs. All 16 formulas in each add-in output passed diff with the manifest.
