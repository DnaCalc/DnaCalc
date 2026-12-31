# A C# function turns four shipment IDs into one and assigns the first charge to the last shipment

**High — the saved lookup gives 85 instead of 375.** Documentation gap on Linux x64, .NET 10, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, guide at `0534775bedf796b5afb47e639b531693aaef93b3`.

1. In an empty folder create a .NET 10 console project. Add DnaCalc.Excel following `docs/guide/libraries/csharp.md`, using the two released 0.3.1 packages as the only package source. Put [Shipments.cs](cases/shipments/Shipments.cs) in Program.cs and run `dotnet run`.
2. The program puts four whole numbers in A1:A4 and charges 85, 140, 200 and 375 in D1:D4. Each ID goes through two functions that simply return their argument as a double. READ_ID takes an `int` and FULL_ID takes a `long`.
3. Look up the fourth shipment's charge using the converted keys in each column. Check both answers after the script saves and reopens with both functions registered. Run `dnacalc text shipments.xlsx` on the [saved workbook](cases/shipments/shipments.xlsx) to see the cached results separately.

| Original ID | READ_ID | FULL_ID |
|---:|---:|---:|
| 2147483647 | 2147483647 | 2147483647 |
| 2147483648 | 2147483647 | 2147483648 |
| 2200000000 | 2147483647 | 2200000000 |
| 2600000000 | 2147483647 | 2600000000 |

**Observed** — The conversion gives the function the largest signed 32-bit integer for each larger ID. Nothing throws. XLOOKUP sees four identical keys in B and returns 85. With column C it returns 375. The original worksheet numbers remain distinct.

**Expected** — Three values cannot fit in an int. The guide says parameter types convert inputs and exceptions give #VALUE!. Readers need to know that this conversion can silently substitute a valid ID before their code can check it. State the limit and advise accepting the original number and checking its range before narrowing it. A long preserves all four IDs here.

**Reproduction** — 2/2 fresh projects, separate installations, new engines for opening and full calculation in each. Both files kept both answers.
