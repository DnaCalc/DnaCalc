# The payment explanation mixes two loan offers and overstates the new instalment by 533.21

**High for quotes made from the calculation steps.** Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Common README and language guides under `docs/guide/libraries` at `09ef964092a49686e6350d52587d5b7d400c2697`.

1. In a fresh folder install the released wheel following the Python guide. Run [deposit.py](cases/deposit54/deposit.py) with Python 3. It creates the guide’s 240-month loan in [manual](cases/deposit54/manual.xlsx) and [automatic](cases/deposit54/auto.xlsx) calculation. B1 takes the deposit of 50,000 off a price of 300,000. The rate is 9.25%. The original instalment is 2,289.67.
2. Start with manual.xlsx in a new engine. Change the deposit to 100,000 **first**, then the rate to 11.5%. Read B4. Follow “How a value came about” for B1 and then B4 without editing anything between them. Compare the last step for B1 with the B1 line in the payment steps.
3. Record the final PMT step to cents as Quoted in B7. Save the book. It is set to calculate on save. Compare with doing an explicit calculation before reading the steps, then with using auto.xlsx from the start.
4. Repeat with [deposit.mjs](cases/deposit54/deposit.mjs) using Node and the published npm archive. In a fresh .NET 10 console project with the two local packages and DnaCalc.Excel added, put [Deposit.cs](cases/deposit54/Deposit.cs) in Program.cs, copy the two starting files alongside and run `dotnet run`.
5. In the C package folder with the paths from `c.md`, put manual.xlsx beside [deposit.c](cases/deposit54/deposit.c). Run `cc deposit.c $(pkg-config --cflags --libs dnacalc) -o deposit && ./deposit`. Compare the payment and the two sets of steps before and after calculation.
6. With linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, run `dnacalc diff python-manual.xlsx` and `dnacalc print python-manual.xlsx --out quote.pdf`. Repeat for python-calculate.xlsx with another output name.

| Reading after both edits | [Manual](cases/deposit54/python-manual.xlsx) | [Calculate first](cases/deposit54/python-calculate.xlsx) or automatic |
|---|---:|---:|
| B4 before saving | 2,289.67 | 2,132.86 |
| B1 at the end of its own steps | 200,000 | 200,000 |
| B1 in the steps for B4 | **250,000** | 200,000 |
| Rate in the steps for B4 | 11.5% | 11.5% |
| Final payment step, copied to Quoted | **2,666.07** | 2,132.86 |
| Payment in the saved file and PDF | 2,132.86 | 2,132.86 |

**Observed** — The steps produce a third amount. The customer never requested 250,000 at 11.5%. The explanation combines the old calculated principal with the new rate. C marks the ordinary B4 read as out of date (state 3). The steps return successfully with no such indication. Saving recalculates the payment but leaves the recorded quote 533.21 higher.

**Expected** — The common guide says to read the steps to explain a cell. The [old payment on an ordinary read](manual-payment.md) is understandable in manual mode. Its explanation here describes neither the old payment nor the updated loan. Explain that each formula is evaluated separately against the values currently available. Calculate the whole loan before using steps to explain or quote the revised payment.

**Reproduction** — 2/2 fresh folders and processes per language. Python, Node and C# saved identical manual quotes. All 18 saved quotes matched their PDFs, with all 54 formula comparisons passing. C reproduced the two conflicting principals in both runs and the two agreed after calculation.
