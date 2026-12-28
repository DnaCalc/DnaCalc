Attribute VB_Name = "RealQuestions2"
Option Explicit
' What stopped the macros of real workbooks on 27 December (dc-3zb90): a cell given where a number or a name is asked,
' the workbook's built-in properties, Series.Values with plain text, and a sheet copied to a new workbook whose rules
' read another sheet. Save a new macro workbook in a folder of its own, import this module, run AskReal2.
' The answers go to real-macros-2.tsv beside the workbook. No window needs an answer.
Private Sub Say(ByVal what As String, ByVal answer As String)
 Print #8, what & vbTab & Replace(Replace(answer, vbLf, "|"), vbCr, "^")
End Sub
Private Function Caught() As String
 If Err.Number = 0 Then Caught = "done" Else Caught = "error " & Err.Number & " " & Err.Description
End Function
Private Sub Cell_(ByVal what As String, ByVal given As Range)
 Say what, Caught() & " " & Where(given)
End Sub
Private Function Where(ByVal given As Range) As String
 If given Is Nothing Then Where = "nothing" Else Where = given.Address(False, False)
End Function
Public Sub AskReal2()
 Dim w As Worksheet, o As Worksheet, b As Workbook, r As Range, x As Object, v, p, i As Long
 Open ThisWorkbook.Path & Application.PathSeparator & "real-macros-2.tsv" For Output As #8
 Say "version", Application.Version & "." & Application.Build & " " & Application.International(xlCountrySetting)
 On Error Resume Next
 Set w = ThisWorkbook.Worksheets(1)
 Set o = ThisWorkbook.Worksheets.Add(After:=w): o.Name = "Other"
 w.Activate
 w.Range("A1").Value = 2: w.Range("A2").Value = 3: w.Range("A3").Value = "Other": w.Range("A4").Value = "B": w.Range("A5").Value = "2"
 w.Range("A6").Value = "C3"
 Err.Clear: Set r = Nothing: Set r = w.Range("C3").Offset(w.Range("A1"), w.Range("A2")): Cell_ "Offset cells", r
 Err.Clear: Set r = Nothing: Set r = w.Range("C3").Offset(0, w.Range("A1")): Cell_ "Offset one cell", r
 Err.Clear: Set r = Nothing: Set r = w.Range("C3").Offset(w.Range("A5"), 0): Cell_ "Offset text cell", r
 Err.Clear: Set r = Nothing: Set r = w.Range("C3").Offset(w.Range("A1:A2"), 0): Cell_ "Offset two cells", r
 Err.Clear: Set r = Nothing: Set r = w.Range("C3").Offset(w.Range("Z1"), 0): Cell_ "Offset empty cell", r
 Err.Clear: Set r = Nothing: Set r = w.Range("C3").Resize(w.Range("A1"), w.Range("A2")): Cell_ "Resize cells", r
 Err.Clear: Set r = Nothing: Set r = w.Cells(w.Range("A1"), w.Range("A2")): Cell_ "Cells cells", r
 Err.Clear: Set r = Nothing: Set r = w.Cells(1, w.Range("A4")): Cell_ "Cells letter cell", r
 Err.Clear: Set r = Nothing: Set r = w.Cells(w.Range("A1"), 1): Cell_ "Cells row cell", r
 Err.Clear: Set r = Nothing: Set r = w.Range("B2:D9").Item(w.Range("A1"), w.Range("A1")): Cell_ "Item cells", r
 Err.Clear: Set r = Nothing: Set r = w.Range("B2:D9")(w.Range("A1")): Cell_ "Range by one cell", r
 Err.Clear: Set r = Nothing: Set r = w.Rows(w.Range("A1")): Cell_ "Rows cell", r
 Err.Clear: Set r = Nothing: Set r = w.Columns(w.Range("A4")): Cell_ "Columns cell", r
 Err.Clear: Set r = Nothing: Set r = w.Range(w.Range("A6")): Cell_ "Range of a cell", r
 Err.Clear: Set r = Nothing: Set r = w.Range("B2:D9").Rows(w.Range("A1")): Cell_ "rows of a range by cell", r
 Err.Clear: Set r = Nothing: Set r = Intersect(w.Range("A1:C3"), w.Range("B2")).Offset(w.Range("A1").Offset(0, 0)): Cell_ "Offset of a call", r
 Err.Clear: Set x = Nothing: Set x = Worksheets(w.Range("A3")): Say "Worksheets cell", Caught() & " " & TypeName(x)
 Err.Clear: Set x = Nothing: Set x = Sheets(w.Range("A1")): Say "Sheets number cell", Caught() & " " & TypeName(x)
 Err.Clear: Set x = Nothing: Set x = Worksheets((w.Range("A3"))): Say "Worksheets cell in brackets", Caught() & " " & TypeName(x)
 Err.Clear: Set x = Nothing: Set x = Workbooks(w.Range("A1")): Say "Workbooks cell", Caught() & " " & TypeName(x)
 Err.Clear: Set x = Nothing: Set x = w.Shapes(w.Range("A3")): Say "Shapes cell", Caught() & " " & TypeName(x)
 w.Shapes.AddShape(1, 200, 10, 40, 20).Name = "Other"
 Err.Clear: Set x = Nothing: Set x = w.Shapes(w.Range("A3")): Say "Shapes cell there", Caught() & " " & TypeName(x)
 ThisWorkbook.Names.Add "Other_", "=1": w.Range("A7").Value = "Other_"
 Err.Clear: Set x = Nothing: Set x = ThisWorkbook.Names(w.Range("A7")): Say "Names cell", Caught() & " " & TypeName(x)
 Err.Clear: v = Empty: v = w.Range("A1:A3").End(w.Range("A1")).Address: Say "End cell", Caught() & " " & v
 Err.Clear: w.Range("E1:E3").Insert w.Range("A1"): Say "Insert cell", Caught()
 Err.Clear: w.Range("F1").Interior.Color = w.Range("A1"): Say "Color cell", Caught() & " " & w.Range("F1").Interior.Color
 Err.Clear: w.Range("F1").Interior.ColorIndex = w.Range("A1"): Say "ColorIndex cell", Caught() & " " & w.Range("F1").Interior.ColorIndex
 Err.Clear: w.Columns(7).ColumnWidth = w.Range("A2"): Say "ColumnWidth cell", Caught() & " " & w.Columns(7).ColumnWidth
 Err.Clear: w.Range("F2").NumberFormat = w.Range("A5"): Say "NumberFormat cell", Caught() & " " & w.Range("F2").NumberFormat
 Err.Clear: o.Name = w.Range("A4"): Say "Name cell", Caught() & " " & o.Name: o.Name = "Other"
 Err.Clear: v = Empty: v = Application.WorksheetFunction.Round(2.345, w.Range("A1")): Say "Round cell", Caught() & " " & v
 Err.Clear: v = Empty: v = w.Range("A1:A5").Find(w.Range("A3")).Address: Say "Find cell", Caught() & " " & v
 Err.Clear: w.Range("H1:H5").Value = 1: w.Range("H1:H5").AutoFilter w.Range("Z1"), w.Range("A1"): Say "AutoFilter cells", Caught()
 w.AutoFilterMode = False
 Err.Clear: Application.Goto w.Range("A6"): Say "Goto cell", Caught() & " " & ActiveCell.Address

 Set p = ThisWorkbook.BuiltinDocumentProperties
 Say "properties", p.Count
 For i = 1 To p.Count
  Err.Clear: v = Empty: v = p(i).Value
  ' Names of people and times are left out.
  If i <> 3 And i <> 7 And i <> 21 And VarType(v) <> vbDate Then Say "property " & i, p(i).Name & " type " & p(i).Type & " " & TypeName(v) & " [" & v & "]" Else Say "property " & i, p(i).Name & " type " & p(i).Type & " " & TypeName(v)
 Next
 For Each v In Array("Content Status", "Content Type", "Language", "Document Version", "Format", "Hyperlink Base", "Template", "Revision Number")
  Err.Clear: p(v).Value = "Draft": Say "put " & v, Caught()
  Err.Clear: Say "read " & v, p(v).Value & " " & Caught()
  Err.Clear: p(v).Value = "": Say "clear " & v, Caught()
 Next
 Err.Clear: Say "no such property", p("Nowhere").Name & " " & Caught()

 Dim c As Chart
 w.Range("J1").Value = 4: w.Range("J2").Value = 5: w.Range("J3").Value = 6
 Set c = w.ChartObjects.Add(300, 10, 200, 150).Chart
 c.ChartType = xlColumnClustered
 For Each v In Array("2", "={2}", "={2,3}", "2,3", "J1:J3", "=J1:J3", "=" & w.Name & "!J1:J3", "=" & w.Name & "!$J$1:$J$3", "=" & w.Name & "!R1C10:R3C10", "Other_", 5, "text")
  Do While c.SeriesCollection.Count > 0: c.SeriesCollection(1).Delete: Loop
  Err.Clear: c.SeriesCollection.NewSeries: c.SeriesCollection(1).Values = v: Say "Values " & v, Caught()
  Err.Clear: Say "Values " & v & " gave", c.SeriesCollection(1).Formula & " " & UBound(c.SeriesCollection(1).Values) & " " & Caught()
  Err.Clear: c.SeriesCollection(1).XValues = v: Say "XValues " & v, Caught() & " " & c.SeriesCollection(1).Formula
  Err.Clear: c.SeriesCollection(1).Name = v: Say "Name " & v, Caught() & " " & c.SeriesCollection(1).Formula & " " & c.SeriesCollection(1).Name
 Next

 o.Range("A1").Value = 1: o.Range("A2").Value = 2
 w.Cells.FormatConditions.Delete
 With w.Range("L1:L3")
  .Value = 1
  Err.Clear: .FormatConditions.Add xlExpression, , "=L1=Other!$A$1": .FormatConditions(1).Interior.Color = 255: Say "rule", Caught()
  Err.Clear: .FormatConditions.Add xlCellValue, xlGreater, "=Other!$A$2": Say "second rule", Caught()
  Err.Clear: .Validation.Add xlValidateList, , , "=Other!$A$1:$A$2": Say "list", Caught()
 End With
 w.Range("L5").Formula = "=Other!A1+1"
 Err.Clear: w.Copy: Say "sheet copy", Caught()
 Set b = ActiveWorkbook
 If Not b Is ThisWorkbook Then
  With b.Worksheets(1)
   Say "copy has", .Range("L1:L3").FormatConditions.Count & " rules"
   For i = 1 To .Range("L1:L3").FormatConditions.Count
    Err.Clear: Say "copied rule " & i, Short_(.Range("L1:L3").FormatConditions(i).Formula1) & " " & .Range("L1:L3").FormatConditions(i).AppliesTo.Address & " " & Caught()
   Next
   Err.Clear: Say "copied color", .Range("L1").DisplayFormat.Interior.Color & " " & Caught()
   Err.Clear: Say "copied list", Short_(.Range("L1").Validation.Formula1) & " " & Caught()
   Err.Clear: Say "copied formula", Short_(.Range("L5").Formula) & " " & Caught()
  End With
  b.Close False
 End If
 Say "end", "done"
 Close #8
End Sub
' The folder and name of this workbook as "book".
Private Function Short_(ByVal text As String) As String
 Short_ = Replace(Replace(Replace(text, ThisWorkbook.Path & Application.PathSeparator, ""), ThisWorkbook.Path, ""), ThisWorkbook.Name, "book")
End Function
