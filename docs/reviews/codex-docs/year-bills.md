# Two accounts each get the entire bill when the year changes

**High for billing by account code.** This is a gap in the guide to repeatable calculations. [Excel behaviour](excel-questions.md) is unverified. Linux x64, guides at `fbcf6639f927f8a23733b1e7fdf0ba98ccb45597`, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`.

1. In an empty folder install the local wheel as in `docs/guide/libraries/python.md`. Run [invoices.py](cases/year66/invoices.py) with Python 3. It sets A2:A3 to Text and writes the strings `12-24` and `12-24-27`. The charges are 750 and 250. C2 uses `=SUMIF(A$2:A$3,A2,B$2:B$3)`. C3 uses the second code. D checks the same charges with FILTER and equality.
2. Compare the first three runs. Each opens the same input in a new engine and calculates fully. Only the guide's fixed clock changes. Run `dnacalc text batch2026.xlsx` and `dnacalc text batch2027.xlsx` to see the amounts as saved. Compare C4 with B4 and D4.
3. For JavaScript install the local archive as in javascript.md. Run [invoices.mjs](cases/year66/invoices.mjs) with Node beside [batch2026.xlsx](cases/year66/batch2026.xlsx), [prior2026.xlsx](cases/year66/prior2026.xlsx) and [tag2026.xlsx](cases/year66/tag2026.xlsx). For C# add DnaCalc.Excel from both local packages in a fresh .NET 10 console project. Copy in the same three files, use [Invoices.cs](cases/year66/Invoices.cs) as Program.cs and run `dotnet run`.
4. For C follow c.md through the directory and export steps. Put the three files and [invoices.c](cases/year66/invoices.c) in the unpacked directory. Run `cc invoices.c $(pkg-config --cflags --libs dnacalc) -o invoices && ./invoices`. Each language prints the totals for B, C and D followed by both direct SUMIF and both XLOOKUP results.

| Clock, at noon | Bill for 12-24 | Bill for 12-24-27 | Total billed | Check |
|---|---:|---:|---:|---:|
| 31 Dec 2026 | 750 | 250 | 1,000 | 1,000 |
| [1 Jan 2027](cases/year66/batch2027.xlsx) | 1,000 | 1,000 | **2,000** | 1,000 |
| 1 Jan 2028 | 750 | 250 | 1,000 | 1,000 |

**Observed** — Both ISTEXT checks stay TRUE and A2=A3 stays FALSE. No worksheet formula uses a date or time function. In 2027 COUNTIF finds two entries for each account. SUMIF includes both charges twice. The SUMIFS preview reports no problems. Testing DATEVALUE separately gives 46745 for both codes that year. XLOOKUP keeps them apart throughout.

**Printing** — The CLI uses its own year. During 2026, `dnacalc text prior2027.xlsx` showed 1,000 in [the saved file](cases/year66/prior2027.xlsx) with codes ending in 24 and 24-26. Running `dnacalc print prior2027.xlsx --out bill.pdf` [printed 2,000](cases/year66/prior-crop.png). Running `dnacalc diff prior2027.xlsx` caught five changes. During 2027 use batch2026.xlsx for that direction of change. With [prefixed codes](cases/year66/tag2027.xlsx) the [printout](cases/year66/tag-crop.png) kept 1,000. The fixed library runs work in any year.

**Expected** — “The same answers every time” in the shared guide and the release's settings descriptions mention NOW and TODAY for the clock. Tell readers it also matters for conditions on text that looks like a date. A year can be supplied even when the cell is formatted as Text. For account totals, `=SUM(FILTER(B$2:B$3,A$2:A$3=A2))` kept the codes separate here. Adding a non-date prefix to both codes also worked. Whether Excel makes the same implicit conversion is a separate question.

**Reproduction** — 2/2 fresh directories, local package installations and processes per language. The C, Python, Node and C# results agreed. Python, Node and C# saved identical files for each case. Checked 18 PDFs. In both runs of [all_codes.py](cases/year66/all_codes.py), all 365 pairs of MM-DD and MM-DD-27 codes doubled in 2027. None doubled in 2026 or 2028, or with an R- prefix.
