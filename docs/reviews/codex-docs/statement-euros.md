# A Canadian statement prints in euros and leaves a payment out

**High for billing.** Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Guides at `8c25b1dd741f06bb030307e07819aa06b5cf5530`.

1. In a fresh folder put the released CLI on PATH and copy [bill.xlsx](cases/currency29/bill.xlsx) there. B1 holds 1,200. B3 subtracts the payments with `=B1-SUM(B2)`. B4 displays the balance with `=DOLLAR(B3,2)`. B5 counts the payments.
2. Follow the set and get example in `docs/user/agents.md` for a French Canadian statement. Run `dnacalc set bill.xlsx B2 '150 $' --locale fr-CA --out paid.xlsx --json` and `dnacalc get paid.xlsx B2 B3 B4 B5 --locale fr-CA --json`.
3. Run `dnacalc print paid.xlsx --locale fr-CA --out paid.pdf` and `dnacalc diff paid.xlsx --locale fr-CA`. Repeat from bill.xlsx with just `150` in B2 and new output names. Keep the same locale for all commands in each trial.
4. Compare with `en-CA` and `'$150'`. Try `'CHF 150'` under three Swiss locales. To repeat with the published libraries, run [region.py](cases/currency29/region.py) with Python or [verify.mjs](cases/currency29/verify.mjs) with Node beside the original bill. The latter also tests [receipt transfers](receipt-text.md).

| Region | Payment entered | Count | Saved and printed statement |
|---|---|---:|---:|
| [fr-CA](cases/currency29/fr-CA-cli.xlsx) | 150 $ | 0 | **1 200,00 €** |
| [fr-CA](cases/currency29/fr-CA-num.xlsx) | 150 | 1 | **1 050,00 €** |
| en-CA | $150 | 1 | $1,050.00 |
| [fr-CH](cases/currency29/fr-CH-cli.xlsx) | CHF 150 | 0 | **1 200,00 €** |
| it-CH | CHF 150 | 0 | **1.200,00 €** |
| de-CH | CHF 150 | 1 | CHF 1’050.00 |

**Observed** — All locale settings succeed. The CLI identifies the missed payments as text. All three formulas pass diff. Even with a numeric payment the French Canadian balance carries a euro sign. No formula specifies a currency or an exchange rate.

**Expected** — The CLI describes `--locale` as the workbook's regional settings. The shared library guide says the locale governs number entry. A reader selecting Canada or Switzerland should get a balance of 1,050 in dollars or francs, or learn that those settings are unavailable. The guide needs to distinguish supported regions from accepted tags. In `crates/calc-func/src/locale.rs`, every French tag maps to France and every Italian tag to Italy. Tell readers to enter numeric payments and label the statement currency explicitly where regional support is missing.

**Reproduction** — 2/2 fresh folders per route, with [new bills](cases/currency29/bill.py) and separate processes. Checked 40 saved copies and the text of their 40 PDFs, including the numeric controls in all five locales. This is a regional fallback and documentation gap. Exact Excel entry syntax for each region remains unverified.
