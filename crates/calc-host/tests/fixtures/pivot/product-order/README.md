# Two-axis Product order

The synthetic workbooks and answer tables are DNA Calc test fixtures under the workspace MIT licence.

Six synthetic PivotTables workbooks captured by ww12 on Excel 16.0.20625.20108, Windows x64, AMD
Ryzen 7 4800H, 2026-11-24. Source and refresh observations are in `ww12/product/pivot.json`,
transferred in ww25's `pivot-product.zip` (SHA-256
`0ec43bb42c533c792aec63d943ce529f0b70882e980708104cdfa5a99bb10532`). Each workbook contains the
same factors arranged under different source row orders and labels. Each corresponding TSV holds
all refreshed TableRange2 cells for Product alone, Product with Sum of another field, and Product
with StDev of the same field. Numeric readings are captured binary64 words.

`ww10-precision.xlsx` is the original ww10 precision workbook from the same transfer, authored in
Excel 16.0 build 20625 on the same CPU on 2026-11-23. `ww10-precision.tsv` holds the 1,014 cells from the live
refresh observations in `ww10/pt1/precision-fixed/result.json`.
G6Forward and G6Reverse vary source order around large cancellations, missing and text-only groups,
and overflow. The replay counts nine extreme Product pivots as DNA Calc refusals under dc-8wp.10.

`ww35-product-steps.tsv` and `ww35-product-scan.tsv` (lane ww35, 2026-12-05, Excel 16.0.20625, Windows x64, AMD Ryzen 7 4800H)
hold the Product flush readings for dc-beviu: a single-field pivot, one row per source set, Product of one field, each group's
value as binary64 bits (columns: group id, the factors in source order, bits, value). The jobs that wrote them are
`ww35-product-steps-job.ps1` (exponent steps 1e-11 to 1e-48, each pair in both orders, with and without a trailing 1e30
and a leading 1e30) and `ww35-product-scan-job.ps1` (a 0.1-decade scan of -13..-16 and -27..-31 for equal factors `mm`,
unequal pairs `ab`/`ba`, and `mm` followed by 1.0 or 1e30). Findings: a running product is flushed to 0 when the pair's product
is below about 1e-15 and a further factor follows (`mm-1` from 10^-14.8, `mm-30` from 10^-15.0); a final product of two factors
is flushed from `mm` = 10^-14.95 (product ~1.1e-30), but `ab` (first factor 10^-14.85, second 10^-15.85) is still live and
`ba` (small factor first) is flushed from the first factor 10^-14.95. A big factor first keeps tiny later factors live
(`e-30-30-ab` = 1.0000000000000002). The flush is therefore not one threshold on the running magnitude, and
PRODUCT_LIVE_FLOOR / PRODUCT_DEAD_CEILING in crates/calc-engine/src/pivot/aggregate.rs are not replaced by these readings.
