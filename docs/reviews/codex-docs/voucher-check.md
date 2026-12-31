# All four vouchers match, yet the reconciliation flags €1,650 as unknown

**High for reconciliation.** Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, guides at `416aede2009f95859df2640ae78ddcfd5d7de0b6`. This is a gap in the guidance on regional text. Whether Excel makes the same distinction is [open](excel-questions.md).

1. In a fresh directory install the wheel as in `docs/guide/libraries/python.md`. Run [voucher.py](cases/voucher58/voucher.py) with Python 3. It creates eight local versions of the same reconciliation. The only vouchers issued were for 50, 150, 250 and 1,200. Each was redeemed once. B holds numbers and C holds the text from DOLLAR for those amounts.
2. With the CLI from `docs/guide/LINUX.md` run `dnacalc get de-DE.xlsx B3 C3 D6 E6 F6 --locale de-DE --json`. In [the German file](cases/voucher58/de-DE.xlsx), D checks for issued amounts missing from the redemption list with `COUNTIFS(C2:C5,B3)` for the blue voucher. E checks the other direction with `COUNTIFS(B2:B5,C3)`. F repeats E with VALUE(C3).
3. Run `dnacalc diff de-DE.xlsx --locale de-DE` and `dnacalc print de-DE.xlsx --locale de-DE --out report.pdf`. Compare with [the British file](cases/voucher58/en-GB.xlsx) using en-GB and a new PDF name.
4. Re-enter just the blue voucher with `dnacalc set de-DE.xlsx C3 '150,00 €' --locale de-DE --out one.xlsx`. Run `dnacalc get one.xlsx C3 E6 --locale de-DE`.

| Check | Left to redeem | Redeemed but unknown | Unknown using VALUE |
|---|---:|---:|---:|
| German labels | 0 | **1,650** | 0 |
| Same text re-entered in C3 | 0 | **1,500** | 0 |
| All four re-entered | 0 | 0 | 0 |
| British labels | 0 | 0 | 0 |

**Observed** — Searching the labels for 150 finds one match. Searching the numbers for `150,00 €` finds none. The same happens on all four rows. The PDF flags every redemption and all 16 formulas pass diff. The CLI reads the same text as the number 150 on entry. Dutch labels with the euro sign first also fail, as do French, Italian and Spanish labels. US and South African labels work in both directions.

**Expected** — With one of each denomination on both lists, neither check should flag an exception. The shared library README explains that setting preserves text and the locale controls numeric entry and VALUE. Readers need a warning that even a label accepted by both can miss its own amount when used as a criterion. Convert these labels with VALUE before matching or compare amounts as numbers throughout.

**Reproduction** — 2/2 fresh folders per language. After the Python run install the npm archive as in javascript.md and run [voucher.mjs](cases/voucher58/voucher.mjs) with Node. In a fresh .NET 10 console project with the two local packages from csharp.md, add DnaCalc.Excel, copy in the eight original workbooks, put [Voucher.cs](cases/voucher58/Voucher.cs) in Program.cs and run `dotnet run`. All three programs agreed in direct calls and saved identical workbooks for each region. Checked 96 PDFs and 1,536 formulas including recalc and both re-entry controls.
