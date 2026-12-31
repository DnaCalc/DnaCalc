# The guide’s steps explain the interest but stop at the monthly payment in the sample loan

**Dead end for readers explaining a quote.** Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Guides under `docs/guide/libraries` at `09ef964092a49686e6350d52587d5b7d400c2697`. The amounts are correct. The C header documents a limitation missing from the shared instructions and the three language walkthroughs.

1. In a fresh folder run the opening commands from `c.md` with the released Linux x64 archive. The last command, `cc examples/loan.c $(pkg-config --cflags --libs dnacalc) -o loan && ./loan`, prints payments for two scores, explains B5 and writes [loan.xlsx](cases/reason56/loan.xlsx).
2. Install the release wheel as in `python.md`. Run [rate.py](cases/reason56/rate.py) with Python 3 beside loan.xlsx. It registers the guide’s RATE_FOR before opening the file. B4 contains `=PMT(RATE_FOR(B3)/12, B2, -B1)`. B5 contains `=B4*B2-B1`. Follow “How a value came about” on the payment with `book.steps("B4")`, then on the interest with `book.steps("B5")`.
3. Compare with the same payment in D2 using the guide’s separate rate cell layout. D1 is `=RATE_FOR(B3)` and D2 is `=PMT(D1/12,B2,-B1)`. Try the steps for each. Repeat at score 712. The script also makes a standalone formula from B4 with the same inputs.
4. Repeat with [rate.mjs](cases/reason56/rate.mjs) under Node using the package from `javascript.md`. For C# use [Rate.cs](cases/reason56/Rate.cs) as Program.cs in a fresh .NET 10 console project with the two local packages from `csharp.md`. Put loan.xlsx beside it and run `dotnet run`.

| What the reader wants explained | Score 640 | Score 712 | Workbook steps |
|---|---:|---:|---|
| B4 payment with RATE_FOR inside PMT | 2,666.07 | 2,289.67 | Refused |
| B5 interest on that payment | 389,857.78 | 299,520.10 | Five steps |
| D1 rate alone | 11.5% | 9.25% | Refused |
| D2 payment using D1 | 2,666.07 | 2,289.67 | Six steps |

**Observed** — All three languages stop at B4 and D1 with “Not shown: it calls a function from VBA, an add-in or a live feed, which is not run again here.” The function belongs to the reader’s script. Neither an add-in nor a macro is involved. The standalone formula gives seven steps including the score and rate, and calls RATE_FOR once more.

**Expected** — The shared README tells readers to explain a number by reading the steps of its cell. State the exception from `include/dnacalc.h` alongside that advice. A workbook cell calling the program’s own function has no steps yet. A separate rate cell lets readers explain the instalment from the rate. Explaining how the rate was chosen takes a separate check. The standalone calculation runs the function again, which matters if the rate can change.

**Reproduction** — 2/2 fresh folders with independent package installations and builds. The two C runs produced identical workbooks. Each language gave the same results in both runs, with no extra calls during workbook steps.
