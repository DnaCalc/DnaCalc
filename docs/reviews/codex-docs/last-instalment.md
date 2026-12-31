# The loan example’s 240 printed payments fall 0.98 short of its own total

**Confusion when explaining a quote.** Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. The shared guide in `docs/guide/libraries/README.md` at `fbcf6639f927f8a23733b1e7fdf0ba98ccb45597` recommends reading the steps to explain a number and links to the loan samples. The calculation itself checks out.

1. In a fresh folder follow the unpack, directory, export and compile commands at the top of c.md, ending with `cc examples/loan.c $(pkg-config --cflags --libs dnacalc) -o loan && ./loan`. Compare the five lines starting with B4 against `crates/calc-hosting-ffi/examples/expected/loan.c.txt`.
2. For score 640 multiply the printed B4 of 2,666.07 by the printed B2 of 240. Compare with the very next line, `B4*B2 = 639857.78`. With linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, run `dnacalc text loan.xlsx` to see the saved payment without recalculating the custom function.
3. In another fresh folder install the wheel and npm archive as in python.md and javascript.md. Copy loan.py and loan.js from the examples folder above and run `python3 loan.py` and `node loan.js`. For C# add DnaCalc.Excel in a fresh .NET 10 console project with both local packages as in csharp.md. Use Program.cs from `crates/calc-hosting-ffi/dotnet/examples/Loan` and run `dotnet run`. Compare the same five lines.
4. Run [check.py](cases/settle64/check.py) with Python 3 in the wheel folder. It uses the samples’ rates, checks FV against 240 monthly balance updates with decimal arithmetic and saves [payments.xlsx](cases/settle64/payments.xlsx). Run `dnacalc diff payments.xlsx` and `dnacalc print payments.xlsx --out check.pdf`.

| Score | Monthly quote | 240 × quote | 240 × full PMT, displayed | Balance after 240 quoted payments | Last payment to settle after 239 |
|---|---:|---:|---:|---:|---:|
| 640 | 2,666.07 | 639,856.80 | 639,857.78 | 3.77 due | 2,669.84 |
| 712 | 2,289.67 | 549,520.80 | 549,520.10 | 2.01 overpaid | 2,287.66 |

**Observed** — All four explanations print 2,666.07 then use the saved 2,666.074078782148 for the multiplication. The difference between the displayed totals is 0.98. The larger balance in the table includes interest on each short payment. This check applies the sample's annual rate divided by twelve, payments at month end and no intermediate rounding of interest. The same calculation with the full PMT leaves zero to cents. A control with 240 payments of exactly 1,000 also balances.

**Expected** — A reader should be able to reconcile the figures in the explanation. Say that each line is independently rounded for display and show the payment with enough digits to reproduce the total. A reader building a schedule in cents needs to carry the balance forward and check the last payment separately. All four languages agree on how to round these two quotes.

**Reproduction** — 2/2 fresh folders and processes per language. All eight original programs matched their published standard output. All eight saved B4 and B5 values agreed. The two independent check workbooks were byte-identical. Both PDFs showed the amounts above and all 48 formula checks passed.
