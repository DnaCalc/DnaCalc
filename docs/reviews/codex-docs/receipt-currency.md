# A receipt copied with the local display format says USD for a EUR order

**High for invoicing.** Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Object model examples in `docs/guide/libraries` at `f892b84e054faeac5a4a4eb4696c398e02beb184`.

1. Put [rule.xlsx](cases/currency/rule.xlsx) and [direct.xlsx](cases/currency/direct.xlsx) in a fresh folder. An Export order for four items at 75 uses EUR. Local orders use USD. In the first file a conditional format selects EUR when column A says Export. In the second the EUR format is applied directly.
2. Install the release wheel as in the Python guide and run [invoice.py](cases/receipt50/invoice.py) with Python 3. Alternatively install the release npm package and run [invoice.mjs](cases/receipt50/invoice.mjs) in Node. For C# use a fresh .NET 10 console project with the two local packages, add DnaCalc.Excel and use [invoice.cs](cases/receipt50/invoice.cs) as Program.cs. Run `dotnet run`.
3. Each script recalculates in full and gets the DisplayFormat of C2. It copies the amount to D2 and E2 using Value2. D2 gets the display's NumberFormatLocal through its own NumberFormatLocal. E2 gets NumberFormat through NumberFormat. The script repeats this for the local order.
4. Run `dnacalc print py-rule-en-US.xlsx --out receipt.pdf` and `dnacalc diff py-rule-en-US.xlsx` with linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. For the other scripts use the js or cs prefix. Repeat for de-DE with `--locale de-DE` and compare the direct format.

| Export order | Source C2 | Local copy D2 | Standard copy E2 |
|---|---|---|---|
| [Rule, en-US](cases/receipt50/py-rule-en-US.xlsx) | EUR 300.00 | **USD 300.00** | EUR 300.00 |
| [Rule, de-DE](cases/receipt50/js-rule-de-DE.xlsx) | EUR 300,00 | **USD 300,00** | EUR 300,00 |
| [Direct, de-DE](cases/receipt50/cs-direct-de-DE.xlsx) | EUR 300,00 | EUR 300,00 | EUR 300,00 |

**Observed** — The two properties disagree before writing anything to the receipts. In de-DE the same DisplayFormat gives `"USD "0,00` and `"EUR "0.00`. All three amounts are numeric 300. The local order stays USD 150 throughout. Both worksheet formulas match in every diff. No terminal App is involved.

**Expected** — Local punctuation can change. The literal currency code in the displayed format should stay EUR. The object model guides should warn that the local property can return the underlying format even when the standard property includes the conditional rule. For these copies use DisplayFormat.NumberFormat with NumberFormat. In `crates/calc-host/src/automation/small_objects.rs` the DisplayFormat handler checks the rule for NumberFormat and passes NumberFormatLocal to the original range.

**Reproduction** — 2/2 fresh folders and processes per language across en-US, de-DE, en-ZA, fi-FI and fr-FR. All 30 conditional copies in D2 changed the code. All 30 direct copies kept it. Checked 60 PDFs and 120 formula matches.

## The same copy drops the refund label and changes a displayed premium

1. In a fresh folder with the release wheel installed and the CLI on PATH, run [credit.py](cases/receipt50/credit.py) with Python 3. It makes a six-line sheet with three conditional number formats and writes five regional PDFs.
2. Compare Order with Standard, Local and As text in en-US.pdf and inspect the [saved cells](cases/receipt50/en-US.xlsx). Standard and Local copy the number and use the two properties above. As text saves the source's Range.Text.

The order and standard copy say Refund 225.00, Waived and 27.5%. The local copy and text export say −225.00, 0.00 and 0.28. The underlying premium in the first three columns is still 0.275. Exporting the last column as the rate would lose half a percentage point. Reproduced in 2/2 fresh runs across the same five locales. All 60 standard copies matched the printed order.
