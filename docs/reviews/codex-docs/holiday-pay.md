# The payroll script pays six holiday hours at the ordinary rate even with a minute to wait

**High for payroll.** Linux x64 CLI linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, linux-addins-v0.1.0 packages, guide and C# example at `f892b84e054faeac5a4a4eb4696c398e02beb184`.

1. In a fresh folder put the released CLI on PATH. Build the guide's C# example from a copy of `docs/guide/linux/addins/csharp` following sections 1 and 2 of `docs/architecture/LINUX_ADDINS.md`. I used .NET 10 and only the two downloaded Linux packages as the restore source. Put the packed FirstAddIn.xll beside [book.xlsx](cases/wait50/book.xlsx). Only use this macro level with a trusted local add-in.
2. B1 pays 125 per hour. For six holiday hours in B3, ask the example to double the rate in B2. Keep the base rate if that fails. B4 multiplies hours by rate.

   ```sh
   dnacalc set book.xlsx B2 '=IFERROR(SLOW_TWICE(B1),B1)' --out fallback.xlsx --addin FirstAddIn.xll --macro-level unguarded --wait 5 --json
   dnacalc get fallback.xlsx B2 B4 --addin FirstAddIn.xll --macro-level unguarded --wait 60 --json
   dnacalc recalc fallback.xlsx --out again.xlsx --addin FirstAddIn.xll --macro-level unguarded --wait 5 --json
   dnacalc diff fallback.xlsx --addin FirstAddIn.xll --macro-level unguarded --wait 5 --json
   dnacalc print fallback.xlsx --out pay.pdf --addin FirstAddIn.xll --macro-level unguarded --wait 5 --json
   ```

3. Leave both formulas alone. Put the same call in B5, which neither formula reads.

   ```sh
   dnacalc set fallback.xlsx B5 '=SLOW_TWICE(B1)' --wait 5 --out extra.xlsx --addin FirstAddIn.xll --macro-level unguarded --json
   dnacalc get extra.xlsx B2 B4 B5 --wait 5 --addin FirstAddIn.xll --macro-level unguarded --json
   ```

**Observed** — [The first file](cases/wait50/fallback.xlsx) and its recalculated copy store 125 and **750**. Both formulas pass diff. The PDF says 750.00. No waiting count or refusal appears. The default wait and 60 seconds both give 750. [Adding B5](cases/wait50/extra.xlsx) changes B2 to 250 and B4 to **1,500**, also in print.

**Expected** — Section 3 says the calculation waits for functions that answer later. Section 4 lists `ExcelAsyncUtil.Run`, used by this example. The function returns double after one second. A successful call should pay 1,500 with or without B5. The CLI help qualifies the wait for live data with a visible #N/A or #GETTING_DATA. The guide should explain that even this one-time C# calculation can finish early when IFERROR hides the temporary #N/A. Put the call alone in B5 and use `=IFERROR(B5,B1)` in B2. That paid 1,500 in both runs.

**Reproduction** — 2/2 fresh folders, newly generated books and independent processes. Checked the saved worksheet XML and 18 PDF pages. With a five-second wait, IFNA also paid 750. Direct SLOW_TWICE and simple doubling both paid 1,500. A zero-second wait on the direct call produced #N/A and recalc reported one waiting. To reproduce the comparisons run [bill.py](cases/wait50/bill.py) with libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, then `bash test.sh` and `bash control.sh` using [test.sh](cases/wait50/test.sh) and [control.sh](cases/wait50/control.sh).
