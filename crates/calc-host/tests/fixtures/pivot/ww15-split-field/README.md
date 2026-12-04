# ww15 crossed split-field pivots (dc-8wp.6)

Excel 16.0.20625.20108 (AMD Ryzen 7 4800H, Windows), lane ww15, 2026-11-24. Four pivots named `Crossed`
(rows Region/Product split, columns Month, Values Sum Amount + Count Units on rows), tabular and outline,
plain (`*-split`) and with a #N/A in Units (`*-units_error`). The `.xlsx` is the Excel-refreshed save;
`.tsv` is every cell of the pivot range as Excel read it (`pivot<TAB>cell<TAB>kind<TAB>value`, numbers as
hex bits). `verified.tsv` summarises the stages. Count Units grand total is #N/A where the Units column has
an error. Source: pvt1 packet pivot-split-field.zip (SHA-256 34ead4aa...a448), trimmed of the *-initial
saves, pivot.json and replay output.
