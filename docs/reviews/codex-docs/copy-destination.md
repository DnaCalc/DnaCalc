# Copying sales to a summary overwrites a different column in the sales workbook

**High — silent loss of the original figures.** Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, guides at `0354694cb47f90a30077b521e7c3ef08512fc721`.

1. In an empty folder install the release wheel or npm archive as in `docs/guide/libraries/python.md` or `javascript.md`. Run [transfer.py](cases/transfer.py) with `python3 transfer.py` or [transfer.mjs](cases/transfer.mjs) with `node transfer.mjs`.
2. In one engine create Sales and Summary. In Sales put actuals 50 and 200 in A1:A2 and budgets 80 and 120 in B1:B2. Put 10 and 30 in Summary C1:C2.
3. Following “Excel's object model”, get three Range objects in this order. Get the budgets first, then the actuals from Sales, then C1:C2 from Summary. Check their Value2 readings.
4. Call Copy on the actuals with the Summary range as its destination. Save both workbooks and reopen in a fresh engine. Repeat from scratch assigning the actuals’ Value2 directly to the destination’s Value2.

| After reopening | Sales A | Sales B | Summary C |
|---|---|---|---|
| Copy | 50, 200 | **50, 200** | **10, 30** |
| Value2 | 50, 200 | 80, 120 | 50, 200 |

**Observed** — All three initial readings are correct. Copy returns without an error. It destroys the budgets, even though the script only read that range. Summary keeps its old figures. There is no file lookup, external formula or clipboard step.

**Expected** — The destination supplied to Copy should receive 50 and 200. If copying between workbooks is unsupported, refuse the call and leave both intact. The shared library guide recommends one engine for the open workbooks. Readers using the two language guides need a warning about passing a Range from a different workbook to a method. For these numbers, transferring Value2 works.

**Reproduction** — 2/2 clean installations in each of Python and Node, with new engines and new workbooks for each method. Both controls passed twice in each language.

**C#** — Reproduced in 2/2 fresh .NET 10 console projects. Install the released DnaCalc.Excel package with both packages available locally as in `docs/guide/libraries/csharp.md`. Use [Transfer.cs](cases/Transfer.cs) as Program.cs and run `dotnet run`. The three addresses print as `$B$1:$B$2`, `$A$1:$A$2` and `$C$1:$C$2`. Copy and Value2 give the two rows above.
