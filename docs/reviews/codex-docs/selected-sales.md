# The guide’s explanation loop stops on a total of two separate sales

**Dead end for a script explaining a bill.** Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Guides at `487f6c21b10b0bd94f058cc0533047cc2b9bef87`.

1. Install the released wheel or npm package in a fresh folder as in `docs/guide/libraries/python.md` or `javascript.md`. Run [selected.py](cases/selected.py) with `python3 selected.py` or [selected.mjs](cases/selected.mjs) with `node selected.mjs`.
2. Put sales of 100, 900 and 200 in A1:A3. Include the first and third in B1 with `=SUM((A1,A3))`. The inner parentheses give SUM one reference covering two separate cells.
3. Read B1 and follow the guide's loop over `book.steps("B1")`. Repeat with `=SUM(A1,A3)` and `=A1+A3`.

**Observed** — The three totals all read 300. Only the first steps call raises “this answer has no value” before returning a single step. Both controls show A1 with 100, A3 with 200 and the total of 300.

**Expected** — The common guide recommends reading the steps to explain a number. The C header mentions limitations for VBA and custom functions. Here SUM is built in. A reader needs to know that a reference to separate areas can stop the entire explanation even when the result is available. Handle refusal separately from reading the total. In this case passing the cells as two arguments makes the steps available.

**Reproduction** — 2/2 fresh folders and processes per language, including the two controls. The bill itself calculates correctly.

**C and C# cross-check** — The final two cases give 300 both times. C reports DNA_NOT_MODELLED (3) for the first trace and returns three rows for the second. C# gives the same refusal message as Python. Repeated in 2/2 fresh directories per language. With the C guide’s environment variables set, put [explain-sales.c](cases/explain-sales.c) in the unpacked folder and run `cc explain-sales.c $(pkg-config --cflags --libs dnacalc) -o sales && ./sales`. For C# use [ExplainSales.cs](cases/ExplainSales.cs) as Program.cs in a new .NET 10 console project, add the released DnaCalc.Excel package following the C# guide, and run `dotnet run`.

## The same refusal with three consecutive sales

Guides at `8329dced3bab40bb999957d547e3484aab89471e`, same library release. Reproduced in 2/2 fresh folders per language.

1. Install the published wheel and npm archive. Run [sales.py](cases/explain33/sales.py) with Python 3, then [sales.mjs](cases/explain33/sales.mjs) with Node. Both reopen [sales.xlsx](cases/explain33/sales.xlsx) and calculate in full.
2. The filter leaves North’s 150 and 65 visible in B2 and B4. South’s 200 in B3 is hidden. Compare the steps of B6:B8 with B9:B11.

| Formula | Result | Last step |
|---|---:|---|
| `=SUM(SUBTOTAL(109,OFFSET(B2,{0;1;2},0)))` | 215 | Refused |
| `=SUM(OFFSET(B2,{0;1;2},0))` | 415 | Refused |
| `=SUM(INDIRECT({"B2";"B3";"B4"}))` | 415 | Refused |
| `=SUBTOTAL(109,B2:B4)` | 215 | 215 |
| `=SUM(OFFSET(B2,0,0,3,1))` | 415 | 415 |
| `=SUM(B2:B4)` | 415 | 415 |

All six results pass `dnacalc diff sales.xlsx` in linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. The first three calls to steps give “this answer has no value” even though the references are consecutive. A reader using OFFSET needs to distinguish a list of three references from one three-cell range when choosing how to explain the sales.
