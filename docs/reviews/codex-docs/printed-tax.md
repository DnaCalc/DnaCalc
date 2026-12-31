# Printing the guide’s add-in price leaves 90 in tax off a six-unit order

**High for invoicing.** Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Guides and First add-in at `073564bf387cde6b0e2d772daeb3bdb480598a6e`.

1. Put the released CLI on PATH. In a fresh folder put [book.xlsx](cases/gross49/book.xlsx) and the five files from `docs/guide/linux/first-addin/` together. B1 is the price before tax, 100. B3 is six units. B4 multiplies the gross price in B2 by the quantity and rounds to cents.
2. Follow sections 2 and 4 of `docs/guide/LINUX.md`. Use the guide’s example, then an order that falls back to the net price if the tax function fails.

   ```sh
   dnacalc set book.xlsx B2 '=FIRST.GROSS(100)' --out price.xlsx --addin manifest.xml --macro-level guarded --json
   dnacalc set book.xlsx B2 '=IFERROR(FIRST.GROSS(B1),B1)' --out fallback.xlsx --addin manifest.xml --macro-level guarded --json
   dnacalc set book.xlsx B2 '=B1*1.15' --out plain.xlsx --json
   ```

3. Check and print the order with the same add-in. Repeat for price.xlsx and plain.xlsx, using fresh output names.

   ```sh
   dnacalc get fallback.xlsx B2 B4 --addin manifest.xml --macro-level guarded --json
   dnacalc diff fallback.xlsx --addin manifest.xml --macro-level guarded --json
   dnacalc print fallback.xlsx --out fallback.pdf --addin manifest.xml --macro-level guarded --json
   dnacalc print fallback.xlsx --out fallback.png --addin manifest.xml --macro-level guarded --json
   ```

4. Run `dnacalc recalc fallback.xlsx --out again.xlsx --addin manifest.xml --macro-level guarded` and repeat step 3 on again.xlsx. Compare the Gross each and Total rows on paper with the saved and calculated values.

| Formula in B2 | Saved and recalculated total | Printed gross each | Printed total |
|---|---:|---:|---:|
| [Guide example](cases/gross49/price.xlsx) | 690.00 | #NAME? | #NAME? |
| [Fallback to net](cases/gross49/fallback.xlsx) | 690.00 | 100.00 | **600.00** |
| [Ordinary multiplication](cases/gross49/plain.xlsx) | 690.00 | 115.00 | 690.00 |

**Observed** — Both formula checks pass in all three workbooks. Print exits 0 and reports one page. With the fallback, nothing on that page signals an error. The files on disk still contain 690 after printing. An absolute path to the manifest also gave 600. A missing manifest stopped print with exit 2. Omitting the add-in from print gave the same pages as loading it alone. Neither waiting five seconds nor changing the macro level alone helped.

**Expected** — The CLI help lists print among the commands that load an add-in. The Linux guide says the example shows 115. The same workbook, manifest and macro level should give the same total in print and get. The guide should warn readers to check the actual printed page. For this fixed rate the ordinary multiplication printed correctly. Saving a recalculated copy first did not help.

**Why the difference matters** — The print path opens a session through `open_with_native` in `apps/dnacalc/src/session.rs`. It installs the user functions there only when a native add-in is present. As a separate diagnostic, loading the unrelated C example from section 2 of `docs/architecture/LINUX_ADDINS.md` alongside the Office manifest made both add-in orders print 690. That test required Unguarded. The Office example alone should work in Guarded.

**Reproduction** — 2/2 independent folders and fresh processes. [order.py](cases/gross49/order.py) makes book.xlsx with libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Run `bash test.sh` with [test.sh](cases/gross49/test.sh) for the main comparison. Checked 38 PDF pages including controls, 12 PNG outputs, 24 formula matches and unchanged workbook checksums. No graphical app or web server used.
