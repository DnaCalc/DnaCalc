# Freezing payment dates switches March and April and cuts late receipts from 1,275 to 325

**High for reconciliation.** Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Guides at `09ef964092a49686e6350d52587d5b7d400c2697`. This is a gap in the library instructions. [Excel behaviour](excel-questions.md) is unchecked.

1. In a fresh directory install the Linux wheel as in `docs/guide/libraries/python.md`. Run [freeze.py](cases/freeze55/freeze.py) with Python 3. It makes [bank.xlsx](cases/freeze55/bank.xlsx). C2:C4 extract the last ten characters of each bank reference with RIGHT. Column E uses DATEVALUE for text and compares each payment date with 31 March 2028. It counts only money received after that day.
2. Follow the script’s first transfer. It opens bank.xlsx in a fresh en-GB engine, calculates in full and gets `r = b.application.get("Range","C2:C4")`. To keep just the results, it runs `r.Value2 = r.Value2`, calculates again and saves self.xlsx. A separate run uses Copy and PasteSpecial with the Values option.
3. Run `dnacalc get self.xlsx C2 C3 C4 E5 --locale en-GB --json`, `dnacalc diff self.xlsx --locale en-GB` and `dnacalc print self.xlsx --locale en-GB --out late.pdf`. Repeat for bank.xlsx and paste.xlsx.
4. With the released package from `javascript.md` beside bank.xlsx, run [freeze.mjs](cases/freeze55/freeze.mjs) with Node. For C# put bank.xlsx in a new .NET 10 console project using both local packages as in `csharp.md`. Use [Freeze.cs](cases/freeze55/Freeze.cs) as Program.cs and run `dotnet run`.

| Date text read | Amount | [Value2 written back](cases/freeze55/self.xlsx) | Counted late | [Paste Values](cases/freeze55/paste.xlsx) counted late |
|---|---:|---|---:|---:|
| 03/04/2028 | 1,200 | 4 March | 0 | 1,200 |
| 04/03/2028 | 250 | 3 April | 250 | 0 |
| 15/04/2028 | 75 | Still text | 75 | 75 |
| **Total** | | | **325** | **1,275** |

**Observed** — The read gives three strings. The write reads the first two as month/day/year. The one beginning with 15 stays text. DATEVALUE still reads it as day/month/year. The PDF now counts the wrong payment as late. All seven remaining formulas pass diff. Python's Value property gave the same result as Value2. All three source formulas return text.

**Expected** — The shared README says the locale governs entered dates and setting stores values as supplied. Freezing three results should keep the same three dates. Explain that the object model can convert just part of a text column using a different date order. In Python, assigning the whole array through the workbook, setting the destination to Text first or using Paste Special Values kept all three strings. Using `book.enter` for each date produced three correct numbers. The terminal's Paste Values also kept 1,275.

**Reproduction** — 2/2 fresh directories and installations per language. Python, Node and C# saved byte-identical affected files. Verified 18 PDFs and 132 formula matches including controls. In two additional runs of [year.py](cases/freeze55/year.py) across all 366 dates of 2028, en-GB and en-AU each changed 132 dates and kept 222 as text. At the March cutoff, 27 payments moved each way. Under en-US all 366 US dates retained the correct day and month.

**Import check** — In a separate test I used the CLI’s `set` with an explicit locale and the Python and Node workbook `enter` methods. With day/month/year input and en-GB or en-AU, each method kept all 366 dates through save and print. The same checks passed with local date order in en-US, en-ZA, de-DE and fr-FR. For example, `dnacalc set bank.xlsx C2 03/04/2028 C3 04/03/2028 C4 15/04/2028 --locale en-GB --out entered.xlsx` kept 1,275 late.
