Option Explicit
' What gradient fills of cells answer, and what Range.AutoFormat does to a small table (dc-3zb90). Save a new macro
' workbook in a folder of its own, import this module and run AskLooks. Every line catches its own error. The answers go
' to look-questions.tsv beside the workbook.
Private w As Worksheet, b As Workbook, story As String

Private Sub Say(ByVal what As String, ByVal value As String)
 Print #8, story & vbTab & what & vbTab & value
End Sub
Private Function Get1(ByVal o As Object, ByVal member As String) As String
 Dim v
 On Error GoTo No
 If o Is Nothing Then Get1 = "nothing": Exit Function
 v = CallByName(o, member, VbGet)
 If IsNull(v) Then
  Get1 = "Null"
 ElseIf IsEmpty(v) Then
  Get1 = "Empty"
 Else
  Get1 = TypeName(v) & " " & v
 End If
 Exit Function
No: Get1 = "error " & Err.Number & " " & Err.Description
End Function
Private Function Part(ByVal o As Object, ByVal member As String) As Object
 On Error Resume Next
 Set Part = CallByName(o, member, VbGet)
 If Err.Number <> 0 Then Say member, "error " & Err.Number & " " & Err.Description
End Function
Private Function Many(ByVal o As Object, ParamArray members()) As String
 Dim m: For Each m In members: Many = Many & m & "=" & Get1(o, m) & "; ": Next
End Function
Private Sub Do1(ByVal o As Object, ByVal member As String, ByVal value)
 On Error Resume Next
 If o Is Nothing Then Say member & " = " & value, "nothing": Exit Sub
 CallByName o, member, VbLet, value
 Say member & " = " & value, IIf(Err.Number = 0, "ok", "error " & Err.Number & " " & Err.Description)
End Sub
Private Sub Fresh(ByVal name As String)
 story = name
 If Not b Is Nothing Then Application.DisplayAlerts = False: b.Close False: Application.DisplayAlerts = True
 Set b = Workbooks.Add(xlWBATWorksheet): Set w = b.Worksheets(1): w.Name = "Data"
End Sub
Private Sub Fill(ByVal when_ As String, ByVal cell As Range)
 Dim g As Object, i As Long, s As Object
 On Error Resume Next
 Say when_ & " interior", Many(cell.Interior, "Pattern", "Color", "ColorIndex", "ThemeColor", "TintAndShade", "PatternColor", "PatternColorIndex", "PatternThemeColor", "PatternTintAndShade")
 Set g = cell.Interior.Gradient
 If Err.Number <> 0 Then Say when_ & " Gradient", "error " & Err.Number & " " & Err.Description: Exit Sub
 If g Is Nothing Then Say when_ & " Gradient", "nothing": Exit Sub
 Say when_ & " gradient", TypeName(g) & " " & Many(g, "Degree", "RectangleLeft", "RectangleRight", "RectangleTop", "RectangleBottom") & "stops " & g.ColorStops.Count
 For i = 1 To g.ColorStops.Count
  Set s = g.ColorStops(i): Say when_ & " stop " & i, Many(s, "Position", "Color", "ThemeColor", "TintAndShade")
 Next
End Sub
Private Sub Add1(ByVal cell As Range, ByVal position)
 Dim s As Object
 On Error Resume Next
 Set s = cell.Interior.Gradient.ColorStops.Add(position)
 If Err.Number <> 0 Then Say "Add " & position, "error " & Err.Number & " " & Err.Description Else Say "Add " & position, Many(s, "Position", "Color", "ThemeColor", "TintAndShade")
End Sub
Private Function Edge(ByVal cell As Range, ByVal which As Long) As String
 With cell.Borders(which)
  If .LineStyle = xlNone Then Edge = "-" Else Edge = .LineStyle & "/" & .Weight & "/" & .ColorIndex & "/" & .Color
 End With
End Function
Private Sub Look(ByVal cell As Range)
 Dim v As String
 On Error Resume Next
 With cell
  v = "font " & .Font.Name & "/" & .Font.Size & "/" & .Font.Bold & "/" & .Font.Italic & "/" & .Font.Underline & "/" & .Font.ColorIndex & "/" & .Font.Color & "/" & Get1(.Font, "ThemeColor")
  v = v & " fill " & .Interior.Pattern & "/" & .Interior.ColorIndex & "/" & .Interior.Color & "/" & .Interior.PatternColorIndex & "/" & .Interior.PatternColor & "/" & Get1(.Interior, "ThemeColor")
  v = v & " edges " & Edge(cell, 7) & " " & Edge(cell, 8) & " " & Edge(cell, 9) & " " & Edge(cell, 10)
  v = v & " format " & .NumberFormat & " align " & .HorizontalAlignment & "/" & .VerticalAlignment & "/" & .WrapText & "/" & .IndentLevel & " style " & .Style.Name
 End With
 Say cell.Address(False, False), v
End Sub
Private Sub Table1(ByVal rows_ As Long, ByVal columns_ As Long)
 Dim i As Long, j As Long
 w.Range("B2").Value = "Region"
 For j = 2 To columns_: w.Cells(2, j + 1).Value = "Quarter " & j - 1: Next
 For i = 2 To rows_
  w.Cells(i + 1, 2).Value = IIf(i = rows_, "Total", "Place " & i - 1)
  For j = 2 To columns_
   If i = rows_ Then w.Cells(i + 1, j + 1).FormulaR1C1 = "=SUM(R3C:R[-1]C)" Else w.Cells(i + 1, j + 1).Value = i * 1000 + j * 10.5
  Next
 Next
End Sub
Private Sub Formatted(ByVal name As String, ByVal rows_ As Long, ByVal columns_ As Long, ByVal format_, ByVal without As Long)
 Dim c As Range, i As Long, on_(1 To 6) As Boolean, answer
 Fresh name: Table1 rows_, columns_
 For i = 1 To 6: on_(i) = (i <> without): Next
 On Error Resume Next
 answer = w.Range("B2").Resize(rows_, columns_).AutoFormat(format_, on_(1), on_(2), on_(3), on_(4), on_(5), on_(6))
 If Err.Number <> 0 Then Say "AutoFormat " & format_, "error " & Err.Number & " " & Err.Description: Exit Sub
 Say "AutoFormat " & format_, "ok " & TypeName(answer) & " " & answer
 For Each c In w.Range("B2").Resize(rows_, columns_).Cells: Look c: Next
 For i = 1 To columns_ + 2: Say "column " & i, w.Columns(i).ColumnWidth & "": Next
 For i = 1 To rows_ + 2: Say "row " & i, w.Rows(i).RowHeight & "": Next
End Sub

Public Sub AskLooks()
 Dim v, g As Object, s As Object, c As Range
 If ThisWorkbook.Path = "" Then Err.Raise 5, , "Save this workbook in a folder of its own first."
 Open ThisWorkbook.Path & "\look-questions.tsv" For Output As #8
 Print #8, "story" & vbTab & "what" & vbTab & "Excel " & Application.Version & "." & Application.Build & " " & Application.International(xlCountrySetting)
 On Error Resume Next
 Fresh "no fill": Fill "new", w.Range("A1")
 For Each v In Array(4000, 4001)
  Fresh "gradient " & v: Do1 w.Range("A1").Interior, "Pattern", v: Fill "new", w.Range("A1")
  Fresh "gradient " & v & " over red": w.Range("A1").Interior.Color = 255: Do1 w.Range("A1").Interior, "Pattern", v: Fill "then", w.Range("A1")
  Fresh "gradient " & v & " over a pattern": w.Range("A1").Interior.Pattern = xlGray16: w.Range("A1").Interior.Color = 255: w.Range("A1").Interior.PatternColor = 65280: Do1 w.Range("A1").Interior, "Pattern", v: Fill "then", w.Range("A1")
  For Each c In w.Range("C1:C9").Cells
   c.Interior.Pattern = v
   Select Case c.Row
    Case 1: Do1 c.Interior, "Color", 255
    Case 2: Do1 c.Interior, "ThemeColor", 5
    Case 3: Do1 c.Interior, "TintAndShade", 0.4
    Case 4: Do1 c.Interior, "PatternColor", 65280
    Case 5: Do1 c.Interior, "PatternColorIndex", xlAutomatic
    Case 6: Do1 c.Interior, "Pattern", xlSolid
    Case 7: Do1 c.Interior, "Pattern", xlGray16
    Case 8: Do1 c.Interior, "Pattern", xlNone
    Case 9: Do1 c.Interior, "ColorIndex", 6
   End Select
   Fill "then", c
  Next
 Next
 Fresh "switch": w.Range("A1").Interior.Pattern = 4000: w.Range("A1").Interior.Gradient.Degree = 45: w.Range("A1").Interior.Gradient.ColorStops(2).Color = 255
 Do1 w.Range("A1").Interior, "Pattern", 4000: Fill "same again", w.Range("A1"): Do1 w.Range("A1").Interior, "Pattern", 4001: Fill "rectangle", w.Range("A1")
 Fresh "stops": w.Range("A1").Interior.Pattern = 4000: Set c = w.Range("A1")
 c.Interior.Gradient.ColorStops.Clear: Fill "cleared", c
 Add1 c, 1: Add1 c, 0: Add1 c, 0.5: Fill "three", c: Add1 c, 0.5: Add1 c, -0.1: Add1 c, 1.1: Fill "more", c
 Set s = c.Interior.Gradient.ColorStops(1): Do1 s, "Color", 255: Do1 s, "TintAndShade", 0.5: Do1 s, "TintAndShade", 2: Do1 s, "ThemeColor", 5: Do1 s, "ThemeColor", 13: Do1 s, "Position", 0.75: Fill "first moved to 0.75", c
 Say "the object after its move", Many(s, "Position", "Color"): Do1 s, "Position", 2
 s.Delete: Fill "deleted", c
 If Err.Number <> 0 Then Say "Delete", "error " & Err.Number & " " & Err.Description: Err.Clear
 Say "Item 0", Get1(c.Interior.Gradient.ColorStops, "Item"): Set s = Nothing: Set s = c.Interior.Gradient.ColorStops(9): Say "Item 9", "error " & Err.Number & " " & Err.Description: Err.Clear
 Fresh "one stop saved": Set c = w.Range("A1"): c.Interior.Pattern = 4000: c.Interior.Gradient.ColorStops(2).Delete: Fill "one", c
 Fresh "numbers": Set c = w.Range("A1"): c.Interior.Pattern = 4000: Set g = c.Interior.Gradient
 For Each v In Array(45, 90, 200.5, 360, 361, -45): Do1 g, "Degree", v: Say "Degree", Get1(g, "Degree"): Next
 c.Interior.Pattern = 4001: Set g = c.Interior.Gradient
 For Each v In Array(0.5, 1, 1.5, -0.5): Do1 g, "RectangleLeft", v: Do1 g, "RectangleTop", v: Say "sides", Many(g, "RectangleLeft", "RectangleRight", "RectangleTop", "RectangleBottom"): Next
 Fresh "several cells": w.Range("A1").Interior.Pattern = 4000: w.Range("A2").Interior.Pattern = 4001: Fill "two kinds", w.Range("A1:A2"): Fill "one without", w.Range("A1:B1")
 w.Range("A2").Interior.Pattern = 4000: w.Range("A2").Interior.Gradient.Degree = 90: Fill "two angles", w.Range("A1:A2")
 Do1 w.Range("A1:A2").Interior.Gradient, "Degree", 30: Fill "one angle", w.Range("A1:A2")
 Set g = w.Range("A1").Interior.Gradient: w.Range("A1").Interior.Color = 255: Say "a gradient no longer there", Many(g, "Degree") & Get1(g.ColorStops, "Count")
 Fresh "style": With b.Styles.Add("Mine").Interior: .Pattern = 4000: .Gradient.Degree = 90: .Gradient.ColorStops(2).Color = 255: End With: w.Range("A1").Style = "Mine": Fill "styled", w.Range("A1")
 For Each v In Array(-4142, -4154, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 31, 32, 42)
  Formatted "autoformat " & v & " 6x5", 6, 5, v, 0
 Next
 For Each v In Array(1, 7, 10, 12, 14)
  Formatted "autoformat " & v & " 3x3", 3, 3, v, 0: Formatted "autoformat " & v & " 9x7", 9, 7, v, 0
 Next
 Dim i As Long: For i = 1 To 6: Formatted "autoformat 1 without " & i, 5, 4, 1, i: Next
 Fresh "autoformat one cell": Table1 5, 4: w.Range("C3").AutoFormat 1: Say "one cell", "error " & Err.Number & " " & Err.Description: Err.Clear: Look w.Range("B2"): Look w.Range("C3")
 Application.DisplayAlerts = False: b.Close False: Application.DisplayAlerts = True
 Close #8
End Sub
