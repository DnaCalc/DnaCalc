# PivotTables in every form (dc-2y7n7)

Made by Excel 16.0.20625 on 23 December 2026, region en-ZA, through its object model; one PivotTable on each sheet, named
`P_` and the sheet's name, over the eight records on `Src`.

- `forms.xlsx`: an empty PivotTable, rows, columns, values and report filters alone and together, each report layout with
  its subtotals, blank rows and repeated labels, and the four grand totals.
- `forms2.xlsx`: Values between other fields, two and three fields on an axis, report filters without room above the
  table, chosen items that move to another area, items with no data, styles, Value Field Settings, Change Data Source and
  every "Show values as".

`tests/pivot_forms.rs` refreshes each one and compares every cell, its number format and what the file says of the table.
- `forms3.xlsx`: "Show values as" over zero, missing and equal totals, formats after a calculation is taken away, and one of
  two PivotTables of the same data after Change Data Source. The totals of South are zero, and those of Q3 and Q4 too.
- `subtotals.xlsx` (Excel 16.0.20625.20232, 24 December 2026, en-ZA): chosen subtotals of an outer, an innermost, a single
  and a column field in every layout, with two value fields, as a share of the grand total and with a collapsed item, and a
  field with a name of its own, alone in tabular form too. Its sheet `Answers` names the cases.
- `options.xlsx` (Excel 16.0.20625.20232, 24 December 2026, en-ZA): PivotTable Options, one PivotTable with a cache of its
  own on each sheet: texts for empty cells and errors, the indent, merged labels and the classic layout. One record is an
  error.
