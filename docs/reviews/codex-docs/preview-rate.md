# Reusing a cell format in a loan preview quotes 0.09% for a 9.25% loan

**High — incorrect text in a quote.** Python 3.14.4 and Node 25.8.1 on Linux x64. Libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Library guides at `0354694cb47f90a30077b521e7c3ef08512fc721`.

1. Install the published wheel or npm archive in a fresh directory as in `docs/guide/libraries/python.md` or `javascript.md`. Run [quotes.py](cases/quotes/quotes.py) with `python3 quotes.py` or [quotes.mjs](cases/quotes/quotes.mjs) with `node quotes.mjs`.
2. The scripts combine “Settings”, “A formula” and “Excel's object model”. Compare the rate 0.0925 and the guide's payment on 250,000 over 240 months. Use `0.00%` and `#,##0.00` respectively for both the formula's `shown` and the range's `NumberFormat`.
3. In the en-ZA output compare the formula preview with the cell's Text. Repeat the preview with NumberFormatLocal. Python saves all three columns. To see the [workbook](cases/quotes/en-ZA.xlsx) as printed, run `dnacalc print en-ZA.xlsx --locale en-ZA --out za.png`.

![Cell, preview and local preview in the printed workbook](cases/quotes/za-crop.png)

**Observed** — The preview says `0.09%` instead of `9,25%`. The payment prints as `2289,667.08` instead of `2 289,67`. Copying the preview into text cells preserves both mistakes. The underlying numeric values remain correct. The same strings work in en-US and en-GB. With de-DE the rate preview is `009%`.

**Expected** — The C header describes `dna_formula_shown` as the value as cells show it. The guides use the same payment format in the formula and workbook examples without explaining that only the preview needs local punctuation. Readers using another region need to know that `shown` takes the local format, whereas NumberFormat uses the invariant one. In en-ZA, `0,00%` and `# ##0,00` from NumberFormatLocal made both previews agree with the cells.

**Reproduction** — 2/2 fresh folders and processes per language with the attached scripts. Both Python outputs printed identically with the Linux 0.3.0 runner.
