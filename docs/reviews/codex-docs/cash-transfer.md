# Consolidate approves a transfer of 1,500 against 1,200 in cash

**High for payment approval.** A fund with an unavailable label becomes spendable cash. Reversing the order of the sources stops the operation. Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, guides at `9dfabff335557760d2d969c2a675be985edb9504`.

1. In a fresh folder put the released CLI on PATH. Follow `docs/guide/libraries/python.md` with the local wheel. Run [funds.py](cases/funds88/funds.py) with Python 3. On Funds a blank band means cash. A2 is blank beside 1,200. A6 classifies 800 as either Growth or Income using the guide’s unsupported STOCKHISTORY. Both choices exclude it from cash.
2. Run `dnacalc get pending.xlsx 'Funds!A2' 'Funds!A6' --json` on [the input](cases/funds88/pending.xlsx). A6 gives a refusal. No online price is needed for this test.
3. Run [payment.py](cases/funds88/payment.py). After full calculation it uses Range.Consolidate at Payment!A1 with Sum and both label options. It combines Funds!A1:B3 and Funds!A5:B7. It also tries the reverse order in a fresh engine.
4. Run `dnacalc get py-pending.xlsx 'Funds!A6' 'Payment!B7' 'Payment!B9' --json` and `dnacalc print py-pending.xlsx --sheet Payment --out payment.pdf`. Repeat the print on py-high.xlsx with a different output name.
5. Try `dnacalc diff py-pending.xlsx --json` and `dnacalc print py-pending.xlsx --out all.pdf`. The comparison matches all four Payment formulas and reports one missing result on Funds. Printing the entire workbook correctly stops at Funds.

| [Unavailable price](cases/funds88/py-pending.xlsx) | [Test price of 500](cases/funds88/py-high.xlsx) |
|---|---|
| ![2,000 in cash and PAY](cases/funds88/py-pending-crop.png) | ![1,200 in cash and HOLD](cases/funds88/py-high-crop.png) |

**Observed** — Consolidate succeeds. B2 stores 2,000 beside a blank. The sheet prints exactly as it does with [an actual blank](cases/funds88/blank.xlsx). The input and output totals agree at 2,500. Reversed, the call fails with “The source ranges are still being calculated.” Both [250](cases/funds88/low.xlsx) and [500](cases/funds88/high.xlsx) as test prices keep 800 separate. Even [#N/A](cases/funds88/error.xlsx) leaves cash at 1,200 and the decision at HOLD.

**Expected** — The shared library README promises a distinct Unsupported result and no guess. The catalogue describes combining by labels. An unavailable label cannot establish a match with cash. Either source order should flag the missing classification. The object model instructions should advise checking the row and column labels for Unsupported before consolidating. Matching the total alone misses this error.

**Reproduction** — 2/2 fresh installs per language. The four libraries wrote byte-identical outputs for each input. Checked 50 Payment PDFs and 230 formula matches with ten missing source results. The [additional Python checks](cases/funds88/matrix.py) repeated the problem for labels across the top as well as down the left, including when the earlier label came from a formula returning empty text.

**Other languages** — Copy the five inputs from steps 1 and 2 into each fresh folder. Install the local npm archive as in javascript.md and run [payment.mjs](cases/funds88/payment.mjs) with Node. In a .NET 10 console project add DnaCalc.Excel from the two local packages as in csharp.md, put [Payment.cs](cases/funds88/Payment.cs) in Program.cs and run `dotnet run`. For C follow c.md through the directory and export commands. Put the inputs and [payment.c](cases/funds88/payment.c) there and run `cc payment.c $(pkg-config --cflags --libs dnacalc) -o payment && ./payment`. The reversed call returns status 2 in C.
