Private book As Object, data As Object, pt As Object, said As String, caseName As String
Private Function Value(ByVal cell As Object) As String
 Dim v
 v = cell.Value2
 If IsError(v) Then Value = CStr(v) Else Value = CStr(v)
End Function
Private Function Area(ByVal range As Object) As String
 Dim cell
 For Each cell In range.Cells
  If cell.Formula <> "" Then Area = Area & ";" & cell.Address(False, False) & "=" & Value(cell)
 Next
 Area = Mid(Area, 2)
End Function
Private Sub Tables(ByVal label As String)
 Dim sheet, i
 For Each sheet In book.Worksheets
  For i = 1 To sheet.PivotTables().Count
   said = said & caseName & vbTab & label & vbTab & sheet.PivotTables(i).Name & " " & sheet.Name & "!" & sheet.PivotTables(i).TableRange2.Address(False, False) & vbTab & Area(sheet.PivotTables(i).TableRange2) & vbLf
  Next
 Next
End Sub
Private Sub Start(ByVal rows As String)
 Dim i, k, r, sheet
 Set book = Application.Workbooks.Add(): Set data = book.Worksheets(1): data.Name = "Data"
 r = Split("Region,Product,Quarter,Amount,Qty,Net Cost;" & rows, ";")
 For i = 0 To UBound(r)
  For k = 0 To 5
   If Split(r(i), ",")(k) = "" Then
   ElseIf i > 0 And k > 2 And IsNumeric(Split(r(i), ",")(k)) Then
    data.Cells(i + 1, k + 1).Value2 = CDbl(Split(r(i), ",")(k))
   Else
    data.Cells(i + 1, k + 1).Formula = Split(r(i), ",")(k)
   End If
  Next
 Next
 Set sheet = book.Worksheets.Add(, data): sheet.Name = "Out"
 Set pt = book.PivotCaches().Create(1, "Data!R1C1:R" & (UBound(r) + 1) & "C6", 8).CreatePivotTable("Out!R5C1", "PTest", , 8)
End Sub
Private Sub Orient(ByVal fields As String, ByVal axis As Long)
 Dim f
 For Each f In Split(fields, ","): pt.PivotFields(f).Orientation = axis: Next
End Sub
Private Sub Act(ByVal line As String)
 On Error Resume Next
 Step line
 If Err.Number <> 0 Then said = said & caseName & vbTab & line & vbTab & "ERROR" & vbTab & Err.Description & vbLf
End Sub
Private Sub Step(ByVal line As String)
 Dim p, f, i, on1(1 To 12), sums, t
 p = Split(line, " | ")
 ReDim Preserve p(0 To 6)
 Select Case p(0)
 Case "case": caseName = p(1): Start p(2)
 Case "rows": Orient p(1), 1
 Case "cols": Orient p(1), 2
 Case "pages": Orient p(1), 3
 Case "value"
  Set f = pt.AddDataField(pt.PivotFields(p(1)))
  If p(2) <> "0" Then f.Function = CLng(p(2))
 Case "calc"
  Set f = pt.DataFields(CLng(p(1)))
  f.Calculation = CLng(p(2))
  If p(3) <> "" Then f.BaseField = p(3)
  If p(4) <> "" Then f.BaseItem = p(4)
 Case "ask": Tables p(1)
 Case "layout": pt.RowAxisLayout CLng(p(1))
 Case "subtotals"
  For i = 1 To 12: on1(i) = False: Next
  If p(2) <> "" Then
   For Each i In Split(p(2), ","): on1(CLng(i)) = True: Next
  End If
  pt.PivotFields(p(1)).Subtotals = Array(on1(1), on1(2), on1(3), on1(4), on1(5), on1(6), on1(7), on1(8), on1(9), on1(10), on1(11), on1(12))
 Case "hide": pt.PivotFields(p(1)).PivotItems(p(2)).Visible = False
 Case "clear": pt.PivotFields(p(1)).ClearAllFilters
 Case "page": pt.PivotFields(p(1)).CurrentPage = p(2)
 Case "sort": pt.PivotFields(p(1)).AutoSort CLng(p(2)), pt.DataFields(CLng(p(3))).Name
 Case "valuefilter": pt.PivotFields(p(1)).PivotFilters.Add2 CLng(p(2)), pt.DataFields(CLng(p(3))), CDbl(p(4))
 Case "labelfilter": pt.PivotFields(p(1)).PivotFilters.Add2 CLng(p(2)), , p(3)
 Case "item": pt.PivotFields(p(1)).CalculatedItems().Add p(2), p(3), True
 Case "delitem": pt.PivotFields(p(1)).CalculatedItems(p(2)).Delete
 Case "numgroup": pt.PivotFields(p(1)).PivotItems(1).LabelRange.Cells(1, 1).Group CDbl(p(2)), CDbl(p(3)), CDbl(p(4))
 Case "handgroup": pt.PivotFields(p(1)).DataRange.Cells(1, 1).Resize(2, 1).Group
 Case "refresh": pt.PivotCache().Refresh
 Case "valuesrows": pt.DataPivotField.Orientation = 1
 Case "bottom": pt.PivotFields(p(1)).LayoutSubtotalLocation = 2
 Case "blank": pt.PivotFields(p(1)).LayoutBlankLine = True
 Case "form": pt.PivotFields(p(1)).LayoutForm = CLng(p(2))
 Case "repeat": pt.PivotFields(p(1)).RepeatLabels = True
 Case "mergelabels": pt.MergeLabels = True
 Case "classic": pt.MergeLabels = False: pt.InGridDropZones = True: pt.RowAxisLayout 1
 Case "showall": pt.PivotFields(p(1)).ShowAllItems = True
 Case "write": book.Worksheets("Out").Range(p(1)).Value2 = p(2)
 Case "second"
  Set t = pt.PivotCache().CreatePivotTable("Out!" & p(1), "PTwo", , 8)
  t.PivotFields("Region").Orientation = 1: t.AddDataField t.PivotFields("Amount")
 Case "cut"
  If InStr(p(2), "!") > 0 Then
   book.Worksheets("Out").Range(p(1)).Cut data.Range(Split(p(2), "!")(1))
  Else
   book.Worksheets("Out").Range(p(1)).Cut book.Worksheets("Out").Range(p(2))
  End If
  t = ""
  For Each f In Split("C5 A20 A22 C20 A21", " "): t = t & " " & f & "=" & Value(book.Worksheets("Out").Range(f)): Next
  said = said & caseName & vbTab & line & vbTab & "cells" & vbTab & t & vbLf
 Case Else: Err.Raise 5, , "unknown step " & p(0)
 End Select
End Sub
