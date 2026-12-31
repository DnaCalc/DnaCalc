# The C# example for calling a function by name counts a pending 300 as paid

**High for cash reports.** Documentation gap in “Functions” in `docs/guide/libraries/csharp.md` at `727c33869171a7d238b0bc2cc313a6e38e618a57`. Linux x64, .NET 10, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`.

1. In an empty folder create a .NET 10 console project. Following the guide, add DnaCalc.Excel with both released packages in the local package folder. Use [Receipts.cs](cases/receipts22/Receipts.cs) as Program.cs and run `dotnet run`. The guide's STDEV.S example prints 1.2583057392117916.
2. The program uses an `object[]` to hold two confirmed amounts, 150 and 250, with a pending amount stored as text "300" between them. Compare `excel.Call("SUM", receipts)`, `excel.Call("SUM", (object)receipts)` and `excel.SUM(receipts)`. Put the same array into B2:B4 and sum the range.
3. For an all-numeric check, call SUMPRODUCT with the guide's four numbers, once as a `double[]` and once as an `object[]` containing the same doubles. Check the saved results after reopening in a fresh engine. To inspect [receipts.xlsx](cases/receipts22/receipts.xlsx) independently run `dnacalc text receipts.xlsx` and `dnacalc diff receipts.xlsx` with linux-v0.3.0.

| Input and function | Call with object[] | Call with cast | Sheet |
|---|---:|---:|---:|
| Receipts, SUM | **700** | 400 | 400 |
| Receipts, COUNT | **3** | 2 | 2 |
| Receipts, STDEV.S | 76.3763 | 70.7107 | 70.7107 |
| 2, 4, 4, 5, SUMPRODUCT | **160** | 15 | 15 |

**Observed** — The SUM method gives 400. SUMIF on the Paid rows also gives 400. With a double array SUMPRODUCT gives 15. With an object array the four numbers get multiplied together. All five formulas pass diff. The amounts exported from Call are literals and remain wrong on reopening.

**Expected** — The guide says a one-dimensional array is one column. In this example the C# argument type decides whether Call receives a column or separate arguments. Its `params ReadOnlySpan<object?>` takes the object array as the argument list. That makes the text a separate argument that SUM converts to 300. This is a C# calling convention the example needs to explain. Cast the array to `object` when passing it as one argument to Call.

**Reproduction** — 2/2 fresh console projects, local package installations and processes. The saved workbooks were byte-identical.
