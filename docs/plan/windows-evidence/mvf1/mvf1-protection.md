# What a macro may do on a protected sheet (vbe2, 2026-12-10 21:25; for mvf1 findings 3 and 10, dc-l74t0)
Excel 16.0, build 20625. One new sheet per case: A1:C6 a list, E1 a formula; "locked" = every cell locked (the default), "unlocked" = A1:C9 unlocked. Protect with a password. What changed on the sheet was compared before and after, so "nothing" below means no error **and** no change.
protection-matrix.tsv: 156 edits by 37 kinds of protection (a blank cell was not run).

## Rules
1. **Writing cells** (Value, Formula, arrays, ClearContents, Clear, ClearFormats, FillDown, AutoFill, Copy or Cut to it, PasteSpecial, GoalSeek): 1004 if a target cell is locked, allowed if it is unlocked. A single value put into A2:E2 with only E2 locked raises 1004 **and has already written A2:C2**.
2. **Anything that moves or rearranges cells** (insert, delete, TextToColumns, RemoveDuplicates, Subtotal, Merge, UnMerge, Group, **Range.Sort**, **Range.AutoFilter of any kind**): 1004 **even on unlocked cells**.
3. **Formats** (Interior, Font, NumberFormat, alignment, borders, row height, column width, Hidden, AutoFit, Locked, FormulaHidden): 1004 even on unlocked cells. Range.Style raises **450**.
4. **SpecialCells (constants, last cell, visible) raises 1004 on any protected sheet**, though it only reads. Find works. Replace raises nothing and changes nothing, locked or not.
5. **Allowed on any protected sheet, with no error, and it takes effect**:
   - **Worksheet.Sort.Apply, ListObject.Sort.Apply and AutoFilter.Sort.Apply: they sort locked cells** (Range.Sort does not). Checked again with a separate plain macro, and in a file saved protected and reopened;
   - AutoFilter.ShowAllData (Worksheet.ShowAllData raises 1004), AdvancedFilter in place, ListObject.Unlist, Validation.Delete;
   - AddCommentThreaded, Comment.Delete, Comment.Text, Comment.Visible;
   - a shape's Left, Fill, Visible, Name, OnAction, Locked, Placement (but Delete and its text raise -2147024809); Chart.SetSourceData;
   - Name, Move, Copy, Visible, Delete of the sheet, Names.Add, Tab.Color, page setup, page breaks, FreezePanes, Zoom, gridlines, ScrollArea, EnableCalculation, Scenarios.Add, CustomProperties.Add, selecting locked cells, Protect again without the password (it stays protected).
6. Range.ClearComments raises nothing and **removes nothing**; Range.ClearNotes raises 1004 on locked cells and removes nothing on unlocked ones.

## UserInterfaceOnly:=True: not everything
It lets a macro do all of 1 to 4 above. **These still raise 1004**:
Range.Copy **from another sheet** with a Destination (copying within the sheet, Paste and PasteSpecial work); FormatConditions.Add and .Delete; Validation.Add; AddComment and NoteText; Hyperlinks.Delete (Hyperlinks.Add and ClearHyperlinks work); ChartObjects.Add, Chart.ChartType; ListObjects.Add (3000), ListRows.Add and .Delete, ListObject.Resize, ShowTotals, TableStyle (450); AutoFilterMode = False (Range.AutoFilter to turn it off works), AutoFilter.ApplyFilter; PivotCache.Refresh (PivotTable.RefreshTable works); AllowEditRanges.Add.

## What each argument of Protect adds (finding 3 and 10)
Only these; everything else stays as under the default. "Any cells" = locked or not.
| argument | a macro may then |
| --- | --- |
| AllowFormattingCells | any cells: Interior, Font, NumberFormat, alignment, WrapText, borders, Style, Characters.Font, FormatConditions.Add and .Delete, PasteSpecial formats. **Not** Locked, FormulaHidden, Merge, UnMerge |
| AllowFormattingRows | RowHeight, Rows.Hidden, Rows.AutoFit, ShowDetail, Outline.ShowLevels |
| AllowFormattingColumns | ColumnWidth, StandardWidth, Columns.Hidden, Columns.AutoFit |
| AllowInsertingRows, AllowInsertingColumns | insert whole rows (columns). Insert of cells (A2 down) still 1004, even with every cell unlocked |
| **AllowDeletingRows, AllowDeletingColumns** | delete a whole row (column) **only if every cell in it is unlocked** (all 16384, or all 1048576); without the argument 1004 even so |
| AllowInsertingHyperlinks | Hyperlinks.Add and ClearHyperlinks, **unlocked cells only** |
| **AllowSorting** | Range.Sort **when every cell of the range is unlocked**; one locked cell: 1004 |
| **AllowFiltering** | **no criterion, no turning on or off with Range.AutoFilter, no ShowAllData** (all 1004). Only AutoFilter.ApplyFilter and AutoFilterMode = False stop raising |
| AllowUsingPivotTables | PivotField.Orientation; RefreshTable and PivotCache.Refresh still 1004 |
| DrawingObjects:=False | shapes: add, delete, text; AddComment, NoteText; Chart.ChartType, delete a chart. ChartObjects.Add still 1004 |
| Contents:=False | every edit of cells; shapes, AddComment and NoteText are refused as under the default. (ChartObjects.Add **crashed Excel** in this state: do not copy that) |
| Scenarios:=False; EnableSelection = xlNoSelection | nothing |
| EnableAutoFilter = True with UserInterfaceOnly | as UserInterfaceOnly, and ApplyFilter and AutoFilterMode = False too |
| EnableOutlining = True with UserInterfaceOnly | as UserInterfaceOnly |
| Unprotect with the password | everything |

- **UserInterfaceOnly is not saved**: reopened, ProtectContents True, ProtectionMode False, and A1 = 5 raises 1004. After Unprotect there, Copy, Validation.Add, Clear and ClearComments all work.
- **Workbook.Protect Structure:=True**: 1004 for a sheet's Name, Add, Move, Copy, Visible, Delete, **and Tab.Color**; cells and Names.Add work.

## Texts
| text | from |
| --- | --- |
| `The cell or chart you're trying to change is on a protected sheet. To make a change, unprotect the sheet. You might be requested to enter a password.` | writing cells, Clear, Copy, Cut, Paste |
| `You cannot use this command on a protected sheet. To use this command, you must first unprotect the sheet (Review tab, Protect group, Unprotect Sheet button). You may be prompted for a password.` | AutoFilter, TextToColumns, Subtotal, Group, ClearOutline, CurrentArray |
| `Unable to set the X property of the Range class` (or Font, Borders) | formats, RowHeight, ColumnWidth, Hidden, FormulaArray |
| `X method of Range class failed` | Insert, Delete, AutoFit, Sort |
| `Application-defined or object-defined error` | Interior.Color, Merge, FormatConditions, Validation.Add, Hyperlinks.Add, RemoveDuplicates, ChartObjects.Add |
| `Table features aren't available because the sheet is protected.` | tables |
| `Cannot edit PivotTable on protected sheet.` | PivotCache.Refresh |

**Password boxes**: Unprotect with no password on a sheet that has one opens Excel's box "Unprotect Sheet" and the macro waits; so does Protect with other arguments (no password) on a sheet protected with a password. Protect with the same arguments does not ask. A wrong password raises 1004.
