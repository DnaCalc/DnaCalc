Option Explicit
' What Range.PivotCell, PivotField, PivotItem and LocationInTable answer for every cell of PivotTables in several layouts
' (dc-3zb90). Save a new macro workbook in a folder of its own, import this module and run AskPivotCells. The answers go
' to pivot-cell-questions.tsv beside the workbook. Nothing else is written; every workbook it makes is closed unsaved.
Private story As String

Private Function Got(ByVal o As Object, ByVal path As String) As String
 Dim m, v As Object, i As Long, r As String
 On Error Resume Next
 Set v = o
 For Each m In Split(path, ".")
  If m = Split(path, ".")(UBound(Split(path, "."))) Then r = CStr(CallByName(v, m, VbGet)) Else Set v = CallByName(v, m, VbGet)
  If Err.Number <> 0 Then Got = "#" & Err.Number: Exit Function
 Next
 Got = r
End Function
Private Function Items(ByVal o As Object, ByVal member As String) As String
 Dim v As Object, i As Long, r As String
 On Error Resume Next
 Set v = CallByName(o, member, VbGet)
 If Err.Number <> 0 Then Items = "#" & Err.Number: Exit Function
 For i = 1 To v.Count: r = r & "," & v.Item(i).Parent.Name & "=" & v.Item(i).Name: Next
 Items = v.Count & r
End Function
Private Sub Cell(ByVal c As Range)
 Dim r As String, p As Object
 r = "text=" & c.Text & "; table=" & Got(c, "PivotTable.Name") & "; field=" & Got(c, "PivotField.Name") & "; item=" & Got(c, "PivotItem.Name") & "; place=" & Got(c, "LocationInTable")
 On Error Resume Next
 Set p = c.PivotCell
 If Err.Number <> 0 Then
  r = r & "; cell=#" & Err.Number & " " & Err.Description
 Else
  r = r & "; type=" & Got(p, "PivotCellType") & "; cellfield=" & Got(p, "PivotField.Name") & "; cellitem=" & Got(p, "PivotItem.Name") & "; data=" & Got(p, "DataField.Name") _
   & "; rows=" & Items(p, "RowItems") & "; columns=" & Items(p, "ColumnItems") & "; function=" & Got(p, "CustomSubtotalFunction") & "; range=" & p.Range.Address(0, 0) _
   & "; rowline=" & Got(p, "PivotRowLine.LineType") & "/" & Got(p, "PivotRowLine.Position") & "; columnline=" & Got(p, "PivotColumnLine.LineType") & "/" & Got(p, "PivotColumnLine.Position") _
   & "; changed=" & Got(p, "CellChanged") & "; source=" & Got(p, "DataSourceValue") & "; mdx=" & Got(p, "MDX") & "; parent=" & TypeName(p.Parent)
 End If
 Print #8, story & vbTab & c.Address(0, 0) & vbTab & r
End Sub
Private Sub Every(ByVal t As PivotTable, ByVal name As String)
 Dim c As Range
 story = name
 For Each c In t.TableRange2.Cells: Cell c: Next
 Cell t.TableRange1.Cells(1).Offset(0, -1)
End Sub

Public Sub AskPivotCells()
 Dim b As Workbook, d As Worksheet, w As Worksheet, t As PivotTable, i As Long
 If ThisWorkbook.Path = "" Then Err.Raise 5, , "Save this workbook in a folder of its own first."
 Application.DisplayAlerts = False
 Open ThisWorkbook.Path & "\pivot-cell-questions.tsv" For Output As #8
 Print #8, "story" & vbTab & "cell" & vbTab & "Excel " & Application.Version & "." & Application.Build & " " & Application.International(xlCountrySetting)
 Set b = Workbooks.Add(xlWBATWorksheet): Set d = b.Worksheets(1): d.Name = "Data"
 d.Range("A1:E1").Value = Array("Region", "Product", "Year", "Units", "Price")
 For i = 2 To 13
  d.Cells(i, 1).Value = Array("North", "South")(i Mod 2): d.Cells(i, 2).Value = Array("Apple", "Pear", "Plum")(i Mod 3)
  d.Cells(i, 3).Value = Array(2024, 2025)((i \ 2) Mod 2): d.Cells(i, 4).Value = i: d.Cells(i, 5).Value = i / 4
 Next
 Set w = b.Worksheets.Add
 Set t = b.PivotCaches.Create(xlDatabase, "Data!R1C1:R13C5").CreatePivotTable(w.Name & "!R5C3", "Sales")
 Every t, "empty"
 t.AddDataField t.PivotFields("Units"), "Sum of Units", xlSum: Every t, "one value"
 t.PivotFields("Region").Orientation = xlRowField: Every t, "rows"
 t.PivotFields("Year").Orientation = xlColumnField: Every t, "rows and columns"
 t.PivotFields("Product").Orientation = xlRowField: Every t, "two row fields"
 t.PivotFields("Region").PivotItems("South").ShowDetail = False: Every t, "collapsed": t.PivotFields("Region").PivotItems("South").ShowDetail = True
 t.RowAxisLayout xlOutlineRow: Every t, "outline"
 t.RowAxisLayout xlTabularRow: Every t, "tabular"
 t.PivotFields("Region").Subtotals = Array(False, True, True, False, False, False, False, False, False, False, False, False): Every t, "two kinds of subtotals"
 t.PivotFields("Region").LayoutBlankLine = True: Every t, "blank lines"
 t.PivotFields("Region").Subtotals = Array(True, False, False, False, False, False, False, False, False, False, False, False): t.PivotFields("Region").LayoutBlankLine = False
 t.PivotFields("Product").Orientation = xlPageField: Every t, "filter"
 t.PivotFields("Product").CurrentPage = "Pear": Every t, "one item filtered"
 t.AddDataField t.PivotFields("Price"), "Average", xlAverage: Every t, "two values"
 t.DataPivotField.Orientation = xlRowField: Every t, "values on rows"
 t.ColumnGrand = False: t.RowGrand = False: Every t, "no grand totals"
 Close #8: b.Close False
End Sub
