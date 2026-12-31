# The mortgage examples stop printing quotes when only one interest rate remains

**Dead end in a batch of quotes.** The payment itself is correct. Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, guides and mortgage examples at `b0bf095da98eb7e12151ec911259a33ff1259d26`.

1. In a fresh folder install the published wheel and local npm archive as in `docs/guide/libraries/python.md` and `javascript.md`. From `crates/calc-hosting-ffi/examples` copy mortgage.py and mortgage.js. Run `python3 mortgage.py` and `node mortgage.js`. Check the three payments against the files in `examples/expected`.
2. Run [quotes.py](cases/batch63/quotes.py) with Python 3 and [quotes.mjs](cases/batch63/quotes.mjs) with Node. Keep 250,000 and 240 months. Offer 8%, 9% and 10%, then 9% and 10%, then 10% alone. The last input is still a row, `[[0.10 / 12]]`. Use the samples’ array handling to print the payments. Count payments above 2,300 with the samples’ COUNTIF.
3. For C# start a fresh .NET 10 console project and add DnaCalc.Excel from the two local packages as in csharp.md. Run `dotnet run` with Program.cs from `crates/calc-hosting-ffi/dotnet/examples/Mortgage`, then with [Quotes.cs](cases/batch63/Quotes.cs) as Program.cs. This uses the example’s double array of rates and cast to `object[,]`.
4. For C follow c.md through the loan command in a fresh folder. In the unpacked directory use `cc examples/mortgage.c $(pkg-config --cflags --libs dnacalc_functions) -o mortgage && ./mortgage`. Repeat with [quotes.c](cases/batch63/quotes.c) as the input file. It passes the PMT table to COUNTIF as cells.

| One rate left | Reading the first payment as in the sample | COUNTIF on the answer |
|---|---|---|
| Python | A float cannot be indexed | #VALUE! |
| JavaScript | The number cannot be unpacked as a row | #VALUE! |
| C# | InvalidCastException from Double to Object[,] | ExcelErrorValue |
| C | 1 × 1 table, 2,412.55 | 1 |

**Observed** — The original programs print the expected results. Two rates also give a row and a count of one. With only 10% left, the three wrappers return the number 2,412.55 to two decimals. The examples fail before printing it. The test scripts catch the exceptions so the count can run. Putting the number into a one-cell row gives the payment and a count of one in each language.

**Expected** — The mortgage samples say “An array of rates gives an array of payments”. The shared guide points readers to those examples. Explain the one-rate exception there. Check whether the result is an array before indexing it and keep a single payment in a row when passing it on to a function that requires cells. The C guide’s table rule worked even with one rate.

**Reproduction** — 2/2 fresh installations or archive extractions per language. All eight original runs matched the expected standard output. Node 25 also warned on standard error about detecting ES modules for mortgage.js in a fresh npm folder. Both sets of shorter lists gave the same results.
