Option Explicit
' What changes when a macro sets Application.UseSystemSeparators, DecimalSeparator and ThousandsSeparator. Save a new macro
' workbook in a folder of its own, import this module and run AskSeparators. The answers go to separator-questions.tsv beside
' the workbook. It notes the three settings first and puts them back at the end, also after an error. It makes one workbook and
' removes it, and writes Separators.csv beside this one and deletes it again. The first lines tell the region of Windows.
Private story As String
Private Function Said(ByVal v As Variant) As String
 If IsError(v) Then
  Said = CStr(v)
 ElseIf IsNull(v) Then
  Said = "Null"
 Else
  Said = TypeName(v) & " " & Replace(Replace(CStr(v), vbLf, "\n"), vbCr, "\r")
  If VarType(v) = vbDouble Then Said = "Double " & Trim(Str(v))
  If VarType(v) = vbString Then If Len(v) = 1 Then Said = Said & " (" & AscW(v) & ")"
 End If
End Function
Private Sub Note(ByVal what As String, ByVal answer As String)
 Print #8, story & vbTab & what & vbTab & answer
End Sub
Private Sub Gets(ByVal o As Object, ByVal members As String)
 Dim m, r As String
 For Each m In Split(members)
  r = "": On Error Resume Next
  r = Said(CallByName(o, m, VbGet))
  If Err.Number <> 0 Then r = "error " & Err.Number & " " & Err.Description: Err.Clear
  On Error GoTo 0
  Note CStr(m), r
 Next
End Sub
Private Sub Sets(ByVal member As String, ByVal value As Variant)
 Dim r As String
 On Error Resume Next
 CallByName Application, member, VbLet, value
 r = "fine"
 If Err.Number <> 0 Then r = "error " & Err.Number & " " & Err.Description: Err.Clear
 On Error GoTo 0
 Note member & " = " & Said(value), r
End Sub
Private Sub Puts(ByVal c As Range, ByVal member As String, ByVal value As Variant)
 Dim r As String
 c.Clear
 On Error Resume Next
 CallByName c, member, VbLet, value
 If Err.Number <> 0 Then r = "error " & Err.Number & " " & Err.Description & " ": Err.Clear
 r = r & Said(c.Value) & ", format " & c.NumberFormat & ", formula " & c.Formula & ", shown " & c.Text
 If Err.Number <> 0 Then r = r & "error " & Err.Number: Err.Clear
 On Error GoTo 0
 Note member & " = " & Said(value), r
End Sub
Private Sub Settings()
 Gets Application, "UseSystemSeparators DecimalSeparator ThousandsSeparator"
 Note "International(xlDecimalSeparator)", Said(Application.International(3))
 Note "International(xlThousandsSeparator)", Said(Application.International(4))
 Note "International(xlListSeparator)", Said(Application.International(5))
 Note "International(xlColumnSeparator)", Said(Application.International(14))
 Note "International(xlRowSeparator)", Said(Application.International(15))
End Sub
' What the cells made at the start show, and what formulas made then give.
Private Sub Shown(ByVal s As Worksheet)
 Dim c As Range
 For Each c In s.Range("A1:A9").Cells: Note "shows " & c.Formula & " as " & c.NumberFormat, c.Text: Next
 For Each c In s.Range("B1:B12").Cells: Note "gives " & c.Formula, Said(c.Value): Next
End Sub
Private Sub Everything(ByVal s As Worksheet)
 Dim t, r As String
 Settings
 Shown s
 Note "NumberFormatLocal of " & s.Range("A3").NumberFormat, s.Range("A3").NumberFormatLocal
 Note "NumberFormatLocal of " & s.Range("A7").NumberFormat, s.Range("A7").NumberFormatLocal
 s.Range("D1").Formula = "=SUM(1.5,A1,{1.5,2;3,4})"
 Note "FormulaLocal", s.Range("D1").FormulaLocal
 For Each t In Array("1.5", "1,5", "1.234,5", "1,234.5", "1 234,5", "12,5%", "12.5%", "$1,234.50", "1.5e3", "1,5e3", "1/2", "1.2.2026", "1,234")
  Puts s.Range("E1"), "Value", t
  Puts s.Range("E1"), "FormulaLocal", t
 Next
 Puts s.Range("E1"), "Value", 1234.5
 Puts s.Range("E1"), "Formula", "=1.5+1"
 Puts s.Range("E1"), "FormulaLocal", "=1,5+1"
 Puts s.Range("E1"), "FormulaLocal", "=1.5+1"
 Puts s.Range("E1"), "FormulaLocal", "=SUM(1;2)"
 Puts s.Range("E1"), "FormulaLocal", "=SUM(1,2)"
 s.Range("E1").Clear: s.Range("E1").Value = 1234.5
 On Error Resume Next
 s.Range("E1").NumberFormatLocal = "#.##0,00"
 If Err.Number <> 0 Then r = "error " & Err.Number & " ": Err.Clear
 On Error GoTo 0
 Note "NumberFormatLocal = #.##0,00", r & s.Range("E1").NumberFormat & ", shown " & s.Range("E1").Text
 Note "Evaluate(""1.5+1"")", Said(Application.Evaluate("1.5+1"))
 Note "Evaluate(""VALUE(""""1,5"""")"")", Said(Application.Evaluate("VALUE(""1,5"")"))
 Note "WorksheetFunction.Text", Said(Application.WorksheetFunction.Text(1234.5, "#,##0.00"))
 Note "CStr(1.5)", CStr(1.5)
 Note "Format(1234.5, ""#,##0.00"")", Format(1234.5, "#,##0.00")
 r = "": On Error Resume Next
 r = Trim(Str(CDbl("1,5"))): If Err.Number <> 0 Then r = "error " & Err.Number: Err.Clear
 Note "CDbl(""1,5"")", r
 r = Trim(Str(CDbl("1.5"))): If Err.Number <> 0 Then r = "error " & Err.Number: Err.Clear
 Note "CDbl(""1.5"")", r
 On Error GoTo 0
End Sub
Public Sub AskSeparators()
 Dim w As Workbook, s As Worksheet, useSystem As Boolean, point As String, group As String, m, i As Long, f
 Dim folder As String, text As String
 folder = ThisWorkbook.Path & Application.PathSeparator
 useSystem = Application.UseSystemSeparators: point = Application.DecimalSeparator: group = Application.ThousandsSeparator
 Open folder & "separator-questions.tsv" For Output As #8
 story = "before"
 Note "Version", Application.Version & " " & Application.Build
 Note "country of Windows", Said(Application.International(2))
 Settings
 Set w = Workbooks.Add: Set s = w.Worksheets(1)
 On Error GoTo Restore
 Application.UseSystemSeparators = False: Application.DecimalSeparator = ".": Application.ThousandsSeparator = ","
 i = 0
 For Each f In Array("General", "0.00", "#,##0.00", "0.0,", "0.00E+00", "# ?/?", "$#,##0.00", "0""x.y,z""0.0", "@")
  i = i + 1: s.Cells(i, 1).Value = 1234567.5: s.Cells(i, 1).NumberFormat = f
 Next
 s.Columns(1).ColumnWidth = 30
 i = 0
 For Each f In Array("=1234.5&""""", "=TEXT(1234.5,""#,##0.00"")", "=TEXT(1234.5,""#.##0,00"")", "=VALUE(""1,5"")", "=VALUE(""1.5"")", _
   "=""1,5""+1", "=FIXED(1234.5,1)", "=DOLLAR(1234.5)", "=NUMBERVALUE(""1.234,5"")", "=VALUE(""1.234,5"")", "=LEN(1.5)", "=SUM(""1.5"",1)")
  i = i + 1: s.Cells(i, 2).Formula = f
 Next
 story = "point and comma": Everything s
 story = "one at a time"
 Sets "DecimalSeparator", ","
 Settings
 Sets "ThousandsSeparator", "."
 Settings
 story = "comma and point, before calculating": Shown s
 Application.Calculate
 story = "comma and point, after Calculate": Shown s
 Application.CalculateFull
 story = "comma and point": Everything s
 story = "comma and point, a file"
 s.Range("G1").Value = 1.5: s.Range("H1").Value = 1234.5: s.Range("H1").NumberFormat = "#,##0.00"
 s.Range("A1:F20").Clear
 For i = 0 To 1
  Application.DisplayAlerts = False
  w.SaveAs folder & "Separators.csv", 6, Local:=(i = 1)
  Open folder & "Separators.csv" For Input As #7: text = Input(LOF(7), #7): Close #7
  Note "CSV, Local:=" & (i = 1), Replace(Replace(text, vbCr, "\r"), vbLf, "\n")
 Next
 w.Close False: Kill folder & "Separators.csv"
 Application.DisplayAlerts = True
 Set w = Workbooks.Add: Set s = w.Worksheets(1)
 story = "text to columns"
 s.Range("A1").NumberFormat = "@": s.Range("A1").Value = "1,5;1.234,5;1.5"
 s.Range("A1").TextToColumns Destination:=s.Range("B1"), DataType:=1, Semicolon:=True
 Note "B1", Said(s.Range("B1").Value): Note "C1", Said(s.Range("C1").Value): Note "D1", Said(s.Range("D1").Value)
 story = "system again, others kept"
 Sets "UseSystemSeparators", True
 Settings
 s.Range("A5").Value = 1234.5: s.Range("A5").NumberFormat = "#,##0.00"
 Note "shown", s.Range("A5").Text
 story = "set while the system's are in use"
 Sets "DecimalSeparator", "'"
 Settings
 Note "shown", s.Range("A5").Text
 story = "own again"
 Sets "UseSystemSeparators", False
 Settings
 Note "shown", s.Range("A5").Text
 story = "odd values"
 For Each m In Array("", "ab", " ", "5", ";", "-", "x", """", "/", ":", "e", 1, True)
  Application.DecimalSeparator = ".": Application.ThousandsSeparator = ","
  Sets "DecimalSeparator", m
  Note "read again", Said(Application.DecimalSeparator) & ", shown " & s.Range("A5").Text
  Application.DecimalSeparator = "."
  Sets "ThousandsSeparator", m
  Note "read again", Said(Application.ThousandsSeparator) & ", shown " & s.Range("A5").Text
 Next
 story = "both the same"
 Application.DecimalSeparator = ".": Application.ThousandsSeparator = ","
 Sets "DecimalSeparator", ","
 Note "shown", s.Range("A5").Text
 Puts s.Range("E1"), "FormulaLocal", "1,5"
 Puts s.Range("E1"), "FormulaLocal", "1,234"
 GoTo Done
Restore:
 Note "stopped", Err.Number & " " & Err.Description
 Resume Done
Done:
 On Error Resume Next
 Application.DisplayAlerts = True
 Application.DecimalSeparator = point: Application.ThousandsSeparator = group: Application.UseSystemSeparators = useSystem
 story = "after": Settings
 w.Close False
 Close #8
End Sub
