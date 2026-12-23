Label, value and Top 10 filters of a PivotTable, saved by Excel 16.0.20625 (region en-ZA) on 23 December 2026 (dc-2y7n7).

`plain.xlsx` has the PivotTable without a filter: Region and Product on the rows, Quarter on the columns, the sums of
Units and Amount. `excel.tsv` has a line for each filter that Excel set on it: the shown cells, and the `filters`,
`rowItems` and `pivotFields` elements it saved.

`mixed-dates-rows.xlsx` and `mixed-dates-columns.xlsx`, saved by the same Excel on the same day, have the dates of one
source on the rows and on the columns. One source cell shows a time as well and one is empty, so the file states no
number format for the field: each label has the format of its own source cell.

`dates` holds further workbooks of that Excel and day: blank source cells under Does Not Equal and Not Between, two number
formats in one field, times without a date, the Whole Days choice of the Date Filter dialog, and a date outside another
field, whose subtotals repeat it.
