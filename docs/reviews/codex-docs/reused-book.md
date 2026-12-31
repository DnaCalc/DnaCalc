# Closing a setup workbook gives two invoices the same full name and routes a draft change to the paid invoice

**High — an unrelated charge rises by 1,000.** Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Guides at `ad16559e5643925bab657f9d831cab684c4ffb35`.

1. In a fresh folder install the published wheel or npm package following `docs/guide/libraries/python.md` or `javascript.md`. Run [reuse14.py](cases/reused/reuse14.py) with `python3 reuse14.py` or [reuse14.mjs](cases/reused/reuse14.mjs) with `node reuse14.mjs`. For C# use [Reuse14.cs](cases/reused/Reuse14.cs) as Program.cs in a new .NET 10 console project with DnaCalc.Excel 0.3.1 and run `dotnet run`.
2. Each example creates a setup workbook and a paid invoice in one engine, closes just the setup workbook, then creates a draft invoice. The paid invoice has 150 units and the draft has 300. Both use `=B1*5` to calculate the charge.
3. Read each invoice’s ActiveWorkbook.FullName through its own application. Take the draft’s FullName and get that item from the draft application’s Workbooks collection. Read its label in A1 and correct B1 to 350. Save the two invoices under distinct filenames and reopen.
4. Repeat twice, first keeping the setup book open, then closing it but using the draft’s ActiveWorkbook object directly.

| Route | Full names in creation order | Selected label | Paid charge | Draft charge |
|---|---|---|---:|---:|
| Close setup, use FullName | Book2, Book2 | Paid | [1,750](cases/reused/close-Paid.xlsx) | [1,500](cases/reused/close-Draft.xlsx) |
| Keep setup, use FullName | Book2, Book3 | Draft | 750 | 1,750 |
| Close setup, keep object | Book2, Book2 | Draft | 750 | 1,750 |

**Observed** — DNA Calc itself issues the duplicate full names before any file is saved. Lookup accepts the ambiguous key and returns the older book. The overwritten amount survives reopening.

**Expected** — Closing an unused workbook should leave the paid invoice at 750. The library guides encourage one engine for multiple workbooks and show how to reach ActiveWorkbook. Readers need to know that even FullName can repeat for new workbooks. Keep the object returned for each invoice. Unique full paths worked for [two existing monthly files](monthly-files.md), but here the user has supplied no filenames at all.

**Reproduction** — 2/2 independent directories per language in Python, Node and C#, each with a fresh engine for each route and another for readback. The Linux CLI’s text listing also confirmed the stored charges in both Python and Node pairs.
