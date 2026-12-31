# Copying the displayed 9.25% rate through Value2 raises the monthly payment to 1,927,083.33

**High for loan quotes.** Documentation gap in the shared library README and the Python, JavaScript and C# guides at `40ddd1ca17fc219d951dcbf101d683804d859e50`. Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`.

1. In a fresh folder install the release wheel as in `docs/guide/libraries/python.md`. Run [quote.py](cases/rates46/quote.py) with Python 3. It combines Settings, the loan example and Excel’s object model. The principal is 250,000 and the term is 240 months.
2. In [de-DE.xlsx](cases/rates46/de-DE.xlsx), B4 holds 0.0925 with NumberFormat `0.000%`. Read its Text, `9,250%`. The script assigns that string to C4 through Value2 and enters it into D4 with book.enter. It assigns the original numeric Value2 to E4. All four rates have the same format. Compare the payments in row 5 and the ISNUMBER checks in row 6.
3. Repeat with one fewer decimal place in row 7. Compare the same two tests in [en-US.xlsx](cases/rates46/en-US.xlsx), en-ZA.xlsx and fr-FR.xlsx. With linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c` run `dnacalc diff de-DE.xlsx --locale de-DE` and `dnacalc print de-DE.xlsx --locale de-DE --out loan.pdf`.
4. To repeat in another language, put the four Python outputs beside [quote.mjs](cases/rates46/quote.mjs) with the release Node package or [Quote.cs](cases/rates46/Quote.cs) as Program.cs in a fresh .NET 10 console project with DnaCalc.Excel 0.3.1. Run `node quote.mjs` or `dotnet run`. Both clear the three copies before repeating the transfers.

| German display copied | Value2 stores in C | Printed rate in C | Monthly payment in C | Monthly in B, D and E |
|---|---|---|---:|---:|
| `9,250%` | Number 92.5 | 9250,000% | **1,927,083.33** | 2,289.67 |
| `9,25%` | Text 9,25% | 9,25% | 2,289.67 | 2,289.67 |

**Observed** — The extra trailing zero changes how Value2 reads the comma. In the first row ISNUMBER is true and the saved rate is a thousand times the original. In the second, division by 12 reads the text correctly. French and South African settings give the same results. Both US transfers store the correct number. All 16 formulas in each file pass diff.

**Expected** — The guides say the locale determines how entered text is read. Readers should know that assigning the displayed text through Value2 can interpret the separator differently in the same engine, even with the percent sign present. Transfer the numeric Value2 directly, or use enter for these regional strings. Both preserved 9.25%. Whether Excel makes the same distinction is [unchecked](excel-questions.md).

**Reproduction** — 2/2 fresh folders per language. Verified all 24 saved files in the worksheet XML, after full recalculation and in PDFs. The three languages produced byte-identical workbooks for each locale. Node 22 ran the verified archive unpacked locally because npm was unavailable.
