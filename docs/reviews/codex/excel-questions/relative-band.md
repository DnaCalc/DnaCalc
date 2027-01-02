# Does INDIRECT move a relative whole column with the caller?

Use Excel for Windows in Automatic with iteration off. Record the build, region, active cell when defining each name, the saved definitions in `xl/workbook.xml`, the formulas and calculated results before and after a full calculation and reopening. Please note whether Excel rewrites either definition to the other spelling.

1. With Sheet1!A1 active define two workbook names, `BirdBand` as `=Sheet1!H:H` and `BirdFull` as `=Sheet1!H$1:H$1048576`. Keep the column relative. Put 29, 11, 47, 29 in H1:K1. Enter `=SUM(BirdBand)` across A1:D1, `=SUM(INDIRECT("BirdBand"))` across A2:D2 and `=SUM(INDIRECT("BirdFull"))` across A3:D3. In E1:E3 total each row. Which results change when H1 becomes 41? What column numbers does `=MIN(COLUMN(INDIRECT("BirdBand")))` give across A4:D4?
2. Repeat with sheet-local names and then with a fixed `=Sheet1!$H:$H`. On a fresh sheet transpose the first example: use `=Sheet1!8:8` and `=Sheet1!$A8:$XFD8`, counts in A8:A11 and formulas down rows 1 through 4 of columns A, B and C. What does `MIN(ROW(...))` give?
3. In a new workbook define `BirdBand` from A1 as `=Sheet1!C:C`. Enter 11 in E1 and `=SUM(INDIRECT("BirdBand"))` in C1. Is there a circular reference warning? Change E1 to 47. Compare with `=SUM(BirdBand)` in C1 and with a separate name for `=Sheet1!C$1:C$1048576`.

[DNA Calc results](../relative-band.md)
