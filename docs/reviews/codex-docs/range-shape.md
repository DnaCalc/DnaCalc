# A sales import can pair quantities with the wrong prices without warning

**Wrong data when the range and array have different dimensions.** Linux x86-64, libraries-v0.3.1 (`acc14436`), guide at `588c3093`. Confirmed in Python, JavaScript and C#.

1. In an empty folder install the release wheel or Node package as in `docs/guide/libraries/python.md` or `javascript.md`. Copy [shape.py](cases/shape.py) or [shape.mjs](cases/shape.mjs) there and run `python3 shape.py` or `node shape.mjs`.
2. The script starts with quantities and unit prices in **rows**, `[[10,20,30],[2,3,4]]`. Check ROWS and COLUMNS. Both report 2 by 3.
3. Write that array into **columns** A1:B3 by mistake, as might happen with a transposed export. Read the range and `=SUMPRODUCT(A1:A3,B1:B3)` in D1. Save and reopen.
4. Compare with supplying the three pairs explicitly as `[[10,2],[20,3],[30,4]]`.

**Observed** — Both libraries accept the mismatched shape. A1:B3 becomes `[[10,20],[30,2],[3,4]]`, so 10 is paired with 20, another quantity. D1 reads **272**, including after reopening. With the intended three pairs it reads **200**. A wrong total count of values *is* refused.

**Expected** — The common guide says arrays have rows and columns, and the language guides describe the inner arrays as rows. I expected an incompatible range to be refused before changing cells. The C interface takes a count, so flattening may be deliberate. At minimum readers need to know that range writes discard the original row boundaries and that they must check both dimensions themselves. No automatic transpose is implied.

**Reproduction** — 2/2 fresh folders and processes each in Python and JavaScript, including save and reopen each time.

**C# cross-check** — In a new .NET 10 console project with the release DnaCalc.Excel 0.3.1 package, use [Import.cs](cases/Import.cs) as Program.cs and run `dotnet run`. The first section uses a two-dimensional double array. It prints 272, 272 on reopen and 200 with explicit pairs. Same results in 2/2 independent projects.
