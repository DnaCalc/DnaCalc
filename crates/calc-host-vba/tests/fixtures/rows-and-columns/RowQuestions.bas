Attribute VB_Name = "RowQuestions"
Option Explicit
' What Rows, Columns and the ranges made from them count and give one by one. Run AskRows in a saved workbook.
' Writes rows-and-columns.tsv beside it.

Private Sub Say(ByVal what As String, ByVal answer As String)
 Print #8, what & vbTab & answer
End Sub

Private Sub One(ByVal what As String, ByVal r As Range)
 Dim v As Variant, n As Long, t As String, c As Range
 On Error Resume Next
 t = "count " & r.Count
 If Err.Number <> 0 Then t = "count error " & Err.Number
 Err.Clear
 For Each v In r
  n = n + 1
  If n < 5 Then t = t & " " & v.Address(0, 0)
  If n > 40000 Then Exit For
 Next
 If Err.Number <> 0 Then t = t & " each error " & Err.Number
 Err.Clear: t = t & ", each " & n
 Set c = r.Item(2): If Err.Number <> 0 Then t = t & ", item error " & Err.Number Else t = t & ", item 2 " & c.Address(0, 0)
 Err.Clear: Set c = r(1): If Err.Number <> 0 Then t = t & ", first error " & Err.Number Else t = t & ", first " & c.Address(0, 0) & " count " & c.Count
 Err.Clear: Set c = r.Item(1, 2): If Err.Number <> 0 Then t = t & ", item 1,2 error " & Err.Number Else t = t & ", item 1,2 " & c.Address(0, 0)
 Err.Clear: t = t & ", rows " & r.Rows.Count & ", columns " & r.Columns.Count & ", cells " & r.Cells.CountLarge & ", large " & r.CountLarge
 If Err.Number <> 0 Then t = t & " error " & Err.Number
 Say what, t
End Sub

Public Sub AskRows()
 Dim w As Worksheet, a As Range, m As Range, r As Range, s As Variant
 Open ThisWorkbook.Path & Application.PathSeparator & "rows-and-columns.tsv" For Output As #8
 Say "version", Application.Version & "." & Application.Build & " " & Application.International(xlCountrySetting)
 Set w = ThisWorkbook.Worksheets(1): w.Activate
 Set a = w.Range("B2:D5"): Set m = w.Range("A1:B2,D1:D3,F7")
 One "Range", a: One "Range.Rows", a.Rows: One "Range.Columns", a.Columns: One "Range.Cells", a.Cells
 One "Range.Rows.Cells", a.Rows.Cells: One "Range.Rows.Rows", a.Rows.Rows: One "Range.Rows.Columns", a.Rows.Columns: One "Range.Columns.Rows", a.Columns.Rows
 One "Range.Rows(2)", a.Rows(2): One "Range.Columns(2)", a.Columns(2): One "Range.Rows.Item(2)", a.Rows.Item(2): One "Range.Rows(""2:3"")", a.Rows("2:3"): One "Range.Columns(""A:B"")", a.Columns("A:B")
 One "Range.Rows(2).Cells", a.Rows(2).Cells: One "Range.Rows(2, 2)", a.Rows.Item(2, 2)
 One "Sheet.Rows(3)", w.Rows(3): One "Sheet.Rows(""3:4"")", w.Rows("3:4"): One "Sheet.Columns(2)", w.Columns(2): One "Sheet.Columns(""B"")", w.Columns("B"): One "Sheet.Columns(""B:C"")", w.Columns("B:C")
 One "Range(""3:4"")", w.Range("3:4"): One "Range(""B:C"")", w.Range("B:C"): One "Rows(3)", Rows(3): One "Columns(""B:C"")", Columns("B:C")
 One "Sheet.Rows(3).Rows", w.Rows(3).Rows: One "Sheet.Rows(3).Cells", w.Rows(3).Cells: One "Sheet.Rows(3).Columns", w.Rows(3).Columns
 One "Range.EntireRow", a.EntireRow: One "Range.EntireColumn", a.EntireColumn: One "Range.EntireRow.Rows", a.EntireRow.Rows: One "cell.EntireRow", w.Range("C3").EntireRow: One "cell.EntireColumn", w.Range("C3").EntireColumn
 One "Range.Rows.EntireRow", a.Rows.EntireRow: One "Range.Rows.Offset", a.Rows.Offset(1, 0): One "Range.Rows.Resize", a.Rows.Resize(2): One "Range.Rows(2).Offset", a.Rows(2).Offset(1, 0): One "Range.Rows(2).Resize", a.Rows(2).Resize(2)
 One "Range.Rows.Areas(1)", a.Rows.Areas(1)
 One "Areas range", m: One "Areas range.Rows", m.Rows: One "Areas range.Columns", m.Columns: One "Areas range.Rows(2)", m.Rows(2)
 One "Union of rows", Union(w.Rows(3), w.Rows(5)): One "Union of a range's rows", Union(a.Rows(1), a.Rows(3)): One "Intersect with a row", Intersect(w.Rows(3), a): One "Intersect of rows", Intersect(a.Rows, a.Rows)
 Set r = a.Rows: One "Rows in a variable", r
 a.Rows.Select: One "Rows selected", Selection
 w.Rows("3:4").Select: One "Sheet rows selected", Selection
 a.Rows.Name = "someRows": One "Rows by a name", w.Range("someRows")
 One "Range of Rows", w.Range(a.Rows(1), a.Rows(3))
 One "UsedRange.Rows", w.UsedRange.Rows
 Dim o As ListObject: w.Range("H1:I3").Value = 1: Set o = w.ListObjects.Add(xlSrcRange, w.Range("H1:I3"), , xlNo)
 One "ListRow.Range", o.ListRows(1).Range: One "DataBodyRange.Rows", o.DataBodyRange.Rows
 Say "sheet rows count", w.Rows.Count & " " & w.Columns.Count & " " & Rows.Count
 a.Value = 1: Say "Sum of Rows", Application.WorksheetFunction.Sum(a.Rows) & " " & Application.WorksheetFunction.CountA(a.Rows(1)) & " " & TypeName(a.Rows.Value) & " " & UBound(a.Rows.Value, 1) & " " & UBound(a.Rows.Value, 2)
 Dim n As Long: n = 0: For Each r In a.Rows: For Each s In r: n = n + 1: Next: Next: Say "cells of each row", n
 n = 0: For Each r In a.Rows: For Each s In r.Cells: n = n + 1: Next: Next: Say "Cells of each row", n
 Say "end", "done"
 Close #8
End Sub
