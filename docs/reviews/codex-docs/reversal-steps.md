# The steps for South’s receipts leave out the payment reversal

**Confusion when explaining a bill.** The worksheet total is correct. A script that repeats the calculation with the values shown in the steps can mark 300 as paid after the bank has returned it. Linux x64, guides at `b0bf095da98eb7e12151ec911259a33ff1259d26`, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`.

1. Install the released wheel in a fresh folder as in `docs/guide/libraries/python.md`. Run [audit.py](cases/reversal62/audit.py) with Python 3. It follows “How a value came about” for an invoice of 300. South paid 300 in B3. B5 records a full reversal, a partial reversal or no reversal. North’s receipts in B2 and B4 are unrelated.
2. Compare the steps of D3, `=SUMIF(A2:A5,D1,B2:B3)`, with D4, which ends in B2:B5. Column E calls SUMIF again with the three argument values from the steps. Column F calls WorksheetFunction.SumIf with the corresponding Range objects. Rows 5 and 6 repeat the check for AVERAGEIF. Row 8 subtracts the receipts in row 3 from 300.
3. Run `dnacalc diff returned.xlsx` and `dnacalc print returned.xlsx --out returned.pdf` as in the Linux guide. Repeat for partial.xlsx and kept.xlsx. Compare the three amounts due on each printout.
4. For JavaScript install the local npm archive as in javascript.md and run [audit.mjs](cases/reversal62/audit.mjs) with Node beside the three originals. For C# add DnaCalc.Excel from the two local packages to a new .NET 10 console project as in csharp.md. Copy the originals there, use [Audit.cs](cases/reversal62/Audit.cs) as Program.cs and run `dotnet run`. Both checks read the steps again and replace column E with their own results.
5. In a fresh folder follow c.md through the loan example. Copy [audit.c](cases/reversal62/audit.c) and the three original workbooks into the unpacked directory. Run `cc audit.c $(pkg-config --cflags --libs dnacalc) -o audit && ./audit`. For each file compare the last row of the steps with a call using the first three rows.

| Reversal in B5 | D3 receipts | E3 from step values | D8 due | E8 due | F8 due using ranges |
|---|---:|---:|---:|---:|---:|
| [−300](cases/reversal62/returned.xlsx) | 0 | 300 | 300 | **0** | 300 |
| [−100](cases/reversal62/partial.xlsx) | 200 | 300 | 100 | **0** | 100 |
| [0](cases/reversal62/kept.xlsx) | 300 | 300 | 0 | 0 | 0 |

**Observed** — The three input steps for D3 are identical in all three files. The only amounts shown are 950 and 300. The final step changes from 0 to 200 to 300 with no sign of the entry responsible. The formula example’s `reads` includes B2:B5. With the full address written out, the reversal appears in the steps and all three routes agree. All seven formulas pass diff in each file. The amount in E3 is a literal.

**Expected** — The shared guide recommends reading a cell’s steps to explain a number. Explain that steps show the references as written. Here SUMIF and AVERAGEIF start at B2 and use as many rows as the four account labels. The returned values for B2:B3 alone cannot explain the total. This distinction between a reference and a list of values may be intentional. To check this payment, inspect the full range reported by `reads` or use matching range sizes in the formula.

**Reproduction** — 4/4 fresh folders and processes each for Python, Node and C#, including two with fresh local package installations. Checked 36 PDFs and 252 formula comparisons. The three languages saved byte-identical files for each reversal. In 2/2 fresh C archive extractions and runs, dna_workbook_steps returned just two amounts for D3 and D5. Calling dna_call on the step values gave 300 each time.
