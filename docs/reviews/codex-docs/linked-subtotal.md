# Moving the subtotal to an invoice doubles four charges from 405 to 810

**High for billing from a second workbook.** Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, guides at `531b8e983f5e5cd1b51f8c2d9ec3e008ffdf7bb3`. This is a missing warning about links. [Excel behaviour](excel-questions.md) is unverified.

1. In a fresh folder install the published wheel as in `docs/guide/libraries/python.md` and run [bills.py](cases/bill69/bills.py) with Python 3. The first [Orders.xlsx](cases/bill69/daily/Orders.xlsx) has four charges of 100, 150, 75 and 80. B4 and B7 subtotal the two days at 250 and 155. B9 uses `=SUBTOTAL(109,B2:B7)`. Check!A1 repeats it from another sheet.
2. Compare those two totals with B2 in [Invoice.xlsx](cases/bill69/daily/Invoice.xlsx). The script opens Orders.xlsx, calculates it fully and keeps it open in the same engine. In the new invoice it enters `=SUBTOTAL(109,'[Orders.xlsx]Sheet1'!B2:B7)`. B5 links directly to B9. The console shows the values before the script saves the invoice.
3. With the released CLI on PATH, run `dnacalc text daily/Orders.xlsx`, `dnacalc get daily/Invoice.xlsx B2 B3 B4 B5 B6` and `dnacalc diff daily/Invoice.xlsx`. Run `dnacalc print daily/Orders.xlsx --out orders.pdf` and `dnacalc print daily/Invoice.xlsx --out bill.pdf`. Compare [the four charges](cases/bill69/source.png) with [the invoice](cases/bill69/bill.png).
4. Repeat step 3 with the other folders generated in step 1, using distinct PDF names. For JavaScript install the local npm archive as in javascript.md and run [bills.mjs](cases/bill69/bills.mjs) with Node beside the five folders. For C# put the folders in a new .NET 10 console project, add DnaCalc.Excel from the two local packages, use [Bills.cs](cases/bill69/Bills.cs) as Program.cs and run `dotnet run`. Check node.xlsx and cs.xlsx in each folder.

| Source rows | B9 and Check!A1 | Invoice B2 | Link to B9 |
|---|---:|---:|---:|
| daily, two daily subtotals | 405 | **810** | 405 |
| lines, just the charges | 405 | 405 | 405 |
| amounts, 250 and 155 are separate charges | 810 | 810 | 810 |
| [north](cases/bill69/north/Orders.xlsx), four charges filtered to North | 175 | **[405](cases/bill69/north/Invoice.xlsx)** | 175 |
| hidden, South rows hidden by hand | 175 | **405** | 175 |

**Observed** — The linked range gives the same result for daily and amounts. It also includes both excluded charges for South. The invoice's AGGREGATE with function 9 and option 1 gives the same figures as B2. The saved external link holds the amounts at B4 and B7 with no indication they are subtotals. The discrepancy already exists before the first invoice save. All five invoice formulas match on recalculation.

**Expected** — Count the four charges once. The shared library guide describes keeping the workbooks in one engine. Section 10zl of `docs/architecture/OBJECT_MODEL.md` says a link holds whole sheets while the source is open. Readers need to know that even with the source open, a reference across files can lose the distinction between a subtotal and a charge, or between visible and excluded rows. Compute this subtotal inside Orders.xlsx and link to its result. The second worksheet and B5 demonstrate both steps. The comparison in §2 of the Linux guide checks whether the saved answer repeats, so it cannot settle which total to bill.

**Reproduction** — 2/2 fresh installations and processes per language. All three wrote identical invoices for each layout. Checked 50 PDF pages and 174 formula matches. In each of two runs of the [six-day check](cases/bill69/groups.py) using Python, 189 of 192 layouts included at least one intermediate total. Each linked calculation overcharged by exactly the sum of those totals. All three layouts without intermediate totals gave 990.

**C check** — Follow c.md through the directory and export commands. Put [bills.c](cases/bill69/bills.c) and daily/Orders.xlsx in the unpacked directory. Run `cc bills.c $(pkg-config --cflags --libs dnacalc) -o bills && ./bills`. The two source totals are 405. All three invoice calculations of the range give 810. Each reports state 1, `DNA_CALCULATED`, which dnacalc.h describes as calculated from the present cells. Repeated with all five sources in 2/2 separate archive extractions. The ten additional PDFs agree with the table and all 50 formula checks pass.
