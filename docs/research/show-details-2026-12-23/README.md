# Show Details of a PivotTable (dc-b4k8c)

Excel 16.0.20625, region en-ZA, 23 December 2026. The answers and two of the workbooks are test fixtures in
`crates/calc-host/tests/fixtures/pivot/show-details`: `double-click.json`, `macro.json`, `double-click.xlsx` and
`saved-without-data.xlsx`. Here are pictures of the dialogs and a PivotTable with a numeric report filter.

## Double-click and macro differ

| | Double-click | `Range.ShowDetail = True` |
|---|---|---|
| Sheet | `Detail1`, the lowest free number | `Sheet1`, the lowest free number |
| Heading | bold in A1: `Details for Sum of Units - Region: East, Quarter: Q1` | none |
| Table | from A3 | from A1 |
| Undo | one entry, `Show/Hide Detail` | nothing to undo |

Both put the sheet directly left of the PivotTable's sheet, make it active and select the whole table. The table has the
style TableStyleMedium2 and a filter. It holds every column of the source. Number formats are not copied; a column with
dates has format 14. A value with no source rows gives a table with one empty row.

## Column widths

In pixels at 96 DPI with a Normal digit of 7: with rows, the largest of 65, the header's fitted width plus 17, and the
longest text's fitted width; without rows, the larger of 64 and the header's fitted width plus 16. Seen: Region 67,
Quarter 71, Units 65, Amount 72, Day 73. With the letter widths measured on 25 December the rule gives Region 66.

## Where a double-click makes no sheet

- On an item's label: see the next section.
- On the corner, `Row Labels`, `Column Labels` and the total's label nothing happens.
- With "Enable show details" off: "We can't change this part of the PivotTable."
- In a file saved without the source data: "The PivotTable report was saved without the underlying data. Use the Refresh
  Data command to update the report."
- With the workbook's structure protected: "Workbook is protected and cannot be changed."
- On a protected sheet without "Use PivotTable" nothing happens; a macro gets error 1004, "Unable to set the ShowDetail
  property of the Range class".

## A double-click on an item's label

`label.json` and `label-quarter.json` among the fixtures. Every step is one Undo entry, `Show/Hide Detail`.

- On an item of the innermost field the dialog Show Detail lists the fields that are not on that axis, the value's field
  too. Nothing is chosen at first and OK is grey.
- OK makes the chosen field the innermost one of the axis. A field from the other axis leaves it. Only the item that was
  clicked shows the new field's items; the other items of its field are closed.
- On an item of an outer field there is no dialog: the double-click closes the item, and the next one opens it.
- `Range.ShowDetail` reads True on an item of the innermost field, and setting it there fails with error 1004, "Unable to
  set the ShowDetail property of the Range class". On an outer item it opens and closes. A macro leaves nothing to undo.
- On a column label the same happens to the column fields. The three `column-label-region*.xlsx` fixtures are Excel's files:
  Q1 with Region under it, then Q1 closed, then Q2 opened. A closed column item is one column under its plain label, with
  one entry in `colItems` and no total. The header keeps a row for every column field, also when all items are closed.
- DNA Calc has this for compact tables, on the columns with one value field.
- A double-click within some 12 pixels of a row label's left edge selects that row of the table instead.

A file holds a closed item as `sd="0"` on the field's `item`. When Excel closes the others of a field, the item of its
subtotal (`t="default"`) gets it too and keeps it.

## Not explained

The order of the rows inside a group. East's Q2 rows come as 6, 1 for East's total and as 1, 6 for the Grand Total. DNA
Calc keeps the order of the source; the groups themselves come in Excel's order.

## A numeric item in a report filter

The filter's cell holds a number, not a text, in the source's number format and aligned left.
