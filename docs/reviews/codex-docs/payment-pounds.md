# Putting back the payment’s own format changes a dollar loan to pounds

**High for loan quotes shared across regions.** The new symbol stays in the saved file. Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Guides at `9a3bc227c8e9d69f7c3c988f301192ff02447fb4`.

1. In a fresh folder install the released wheel following `docs/guide/libraries/python.md`. Run [currency.py](cases/money30/currency.py) with `python3 currency.py`. It makes [base.xlsx](cases/money30/base.xlsx) in en-US with the guide's 250,000 loan at 9.25% over 240 months. B4 gets its currency format from PMT. B5 and B6 both contain `=B4`, formatted as `$#,##0.00` and `"$"#,##0.00` respectively.
2. Open the file with an en-GB engine. In the guide's object model get B4 with `cell = book.application.get("Range", "B4")`. Read Text and NumberFormat. Do just `cell.NumberFormat = cell.NumberFormat`. Check both properties again. Save and reopen.
3. Compare a fresh copy saved without the assignment. On a third copy do the same assignment on B5 and B6 only. For JavaScript, install the npm archive following `javascript.md` and run [currency.mjs](cases/money30/currency.mjs) with `node currency.mjs` alongside base.xlsx. It uses `cell.set("NumberFormat", cell.get("NumberFormat"))`.
4. Print back in the original region with `dnacalc print py-en-GB-payment.xlsx --locale en-US --out bill.png --dpi 96`. Run `dnacalc diff py-en-GB-payment.xlsx` and `dnacalc text py-en-GB-payment.xlsx`. Repeat for the other two copies below.

| Formats put back in en-GB | Printed back in en-US |
|---|---|
| [None](cases/money30/py-en-GB-untouched.xlsx) | ![All three rows show dollars](cases/money30/untouched.png) |
| [Payment alone](cases/money30/py-en-GB-payment.xlsx) | ![Only Payment has changed to pounds](cases/money30/payment.png) |
| [Both copies](cases/money30/js-en-GB-copies.xlsx) | ![Only the unquoted dollar sign in Copy has changed to pounds](cases/money30/copies.png) |

**Observed** — B4 changes from $2,289.67 to £2,289.67 immediately. NumberFormat returns the same code before and after, beginning with `$#,##0.00_)` both times. The saved style now contains a literal pound sign. All three formulas pass diff and the text listings are identical. Repeating under ja-JP gives ¥2,289.67 and en-ZA gives R2 289,67. Under en-US the dollars stay. B6 keeps its quoted dollar sign in every case.

**Expected** — Assigning the value just read from a formatting property should preserve what the borrower sees. The language guides demonstrate changing NumberFormat and reading Text. They need to warn readers that writing an unquoted dollar sign can substitute the working region's currency, even on a file that opened in dollars. For a fixed dollar quote, leaving the existing format alone or quoting the symbol worked. No exchange rate or currency conversion was requested.

**Reproduction** — 2/2 fresh installations and processes per language. Verified 50 workbooks, 100 PDF prints and 12 PNG prints. For the UK payment case only the pixels of the currency symbol changed. Excel behaviour is unverified.

## C# and the local format property

1. In a fresh .NET 10 console project add DnaCalc.Excel from the two 0.3.1 packages following `docs/guide/libraries/csharp.md`. Place base.xlsx next to the project file. Use [Currency.cs](cases/money30/Currency.cs) as Program.cs and run `dotnet run`.
2. Compare the Text readings before assignment and after reopening. Print both `cs-en-GB-payment.xlsx` and `cs-en-GB-local.xlsx` using the command in step 4 above.

C# gave the same currency changes in **2/2 fresh projects**. Assigning NumberFormatLocal to itself on all three cells kept the dollars in all four regions. All 32 saved files passed diff and the printed pages matched the corresponding Python results, including the unchanged copies for the local format check.
