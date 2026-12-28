Attribute VB_Name = "RealQuestions5"
Option Explicit
' Whole rows pasted on many rows, rules that come with formats, a full-width colon in an address, text as the values of
' a series, objects that keep their proportions (dc-3zb90). Save a new macro workbook in a folder of
' its own, import this module, run AskReal5. The answers go to real-macros-5.tsv beside the workbook. No window needs an answer.
Private Sub Say(ByVal what As String, ByVal answer As String)
 Print #8, what & vbTab & Replace(Replace(answer, vbLf, "|"), vbCr, "^")
End Sub
Private Function Caught() As String
 If Err.Number = 0 Then Caught = "done" Else Caught = "error " & Err.Number & " " & Err.Description
End Function
Private Function Fresh() As Worksheet
 Set Fresh = ThisWorkbook.Worksheets.Add(After:=ThisWorkbook.Worksheets(ThisWorkbook.Worksheets.Count))
End Function
Private Function Look(ByVal c As Range) As String
 Look = c.Interior.ColorIndex & "/" & c.NumberFormat & "/" & c.Font.Bold & "/" & c.RowHeight & "/" & c.Formula
End Function
Private Sub WholeRows()
 Dim s As Worksheet, mode As Variant, at As Variant, t As String
 On Error Resume Next
 For Each mode In Array(0, xlPasteFormats, xlPasteValues, xlPasteFormulas)
  Set s = Fresh
  s.Rows(1).Interior.ColorIndex = 6: s.Rows(2).NumberFormat = "0.00": s.Rows(2).RowHeight = 30
  s.Range("B1").Value = 1: s.Range("B2").Formula = "=B1+1": s.Range("C2").Font.Bold = True
  s.Range("D400").Value = "old": s.Range("F8").Interior.ColorIndex = 3
  s.Range("B1:C2").FormatConditions.Add(xlExpression, , "=B1>5").Interior.ColorIndex = 4
  Err.Clear
  If mode = 0 Then s.Rows("1:2").Copy s.Rows("5:404") Else s.Rows("1:2").Copy: s.Rows("5:404").PasteSpecial mode
  Say "rows " & mode, Caught(): Err.Clear
  For Each at In Array("A5", "B5", "B6", "C6", "F8", "D400", "B404", "XFD5", "XFD6", "XFD403", "ZZ404", "A405")
   Say "rows " & mode & " " & at, Look(s.Range(at))
  Next
  t = "": Dim i As Long
  For i = 1 To s.Cells.FormatConditions.Count: t = t & s.Cells.FormatConditions(i).AppliesTo.Address(0, 0) & " " & s.Cells.FormatConditions(i).Formula1 & ";": Next
  Say "rows " & mode & " rules", t
  Say "rows " & mode & " used", s.UsedRange.Address(0, 0)
  Application.CutCopyMode = False: Err.Clear
 Next
 ' Many repetitions of one rule.
 Set s = Fresh
 s.Range("A1:M1").FormatConditions.Add(xlExpression, , "=$A1>5").Interior.ColorIndex = 4
 s.Range("B1").FormatConditions.Add(xlCellValue, xlGreater, "3").Interior.ColorIndex = 5
 s.Range("A1:M1").Copy: s.Range("A4:M4500").PasteSpecial xlPasteFormats
 Say "many", Caught(): Err.Clear: Application.CutCopyMode = False
 t = "": For i = 1 To s.Cells.FormatConditions.Count: t = t & s.Cells.FormatConditions(i).AppliesTo.Address(0, 0) & " " & s.Cells.FormatConditions(i).Formula1 & ";": Next
 Say "many rules", t
End Sub
Private Function Place(ByVal r As Range) As String
 If r Is Nothing Then Place = " nothing" Else Place = " " & r.Address
End Function
Private Sub Wide()
 Dim colon As String, comma As String, r As Range
 colon = ChrW(&HFF1A): comma = ChrW(&HFF0C)
 On Error Resume Next
 Set r = Range("A1" & colon & "B2"): Say "wide colon", Caught() & Place(r): Err.Clear: Set r = Nothing
 Set r = ActiveSheet.Range("A1" & colon & "B2"): Say "wide colon of a sheet", Caught() & Place(r): Err.Clear: Set r = Nothing
 Set r = Range("A1" & comma & "B2"): Say "wide comma", Caught() & Place(r): Err.Clear: Set r = Nothing
 Set r = Range(ChrW(&HFF21) & ChrW(&HFF11)): Say "wide A1", Caught() & Place(r): Err.Clear: Set r = Nothing
 Range("H1").Formula = "=SUM(A1" & colon & "B2)": Say "wide colon in a formula", Caught() & " " & AscW(Mid(Range("H1").Formula, 8, 1)) & " " & Range("H1").Text: Err.Clear
 Say "language", Application.LanguageSettings.LanguageID(2) & " " & Application.International(xlCountrySetting)
End Sub
Private Sub SeriesText()
 Dim s As Worksheet, c As Chart, v As Variant, own As Series, t As String, one As Variant
 On Error Resume Next
 Set s = Fresh: s.Range("A1:A3").Value = 7
 Set c = s.ChartObjects.Add(10, 10, 200, 150).Chart
 c.ChartType = xlColumnClustered
 Set own = c.SeriesCollection.NewSeries
 For Each v In Array("2", "2,3", "={2}", "={2,3}", "text", "A1:A3", "'" & s.Name & "'!A1:A3", "='" & s.Name & "'!A1:A3", 5, "")
  own.Values = Array(1): Err.Clear
  own.Values = v
  Say "Values = " & v, Caught(): Err.Clear
  t = "": For Each one In own.Values: t = t & TypeName(one) & " " & one & ",": Next
  Say "Values = " & v & " gives", t & " " & own.Formula: Err.Clear
  own.XValues = Array(1): Err.Clear
  own.XValues = v
  Say "XValues = " & v, Caught(): Err.Clear
  t = "": For Each one In own.XValues: t = t & TypeName(one) & " " & one & ",": Next
  Say "XValues = " & v & " gives", t & " " & own.Formula: Err.Clear
 Next
End Sub
Private Sub Proportions()
 Dim s As Worksheet, o As Shape, i As Long
 On Error Resume Next
 Set s = Fresh
 For i = 1 To 2
  If i = 1 Then Set o = s.Shapes.AddFormControl(xlButtonControl, 10, 10, 60, 30)
  If i = 2 Then Set o = s.Shapes.AddFormControl(xlDropDown, 10, 60, 60, 30)
  Say "locked " & i, o.LockAspectRatio & " " & Caught(): Err.Clear
  o.LockAspectRatio = msoTrue: Say "lock " & i, o.LockAspectRatio & " " & Caught(): Err.Clear
  o.Height = 60: Say "height " & i, o.Width & " " & o.Height & " " & Caught(): Err.Clear
  o.Width = 60: Say "width " & i, o.Width & " " & o.Height & " " & Caught(): Err.Clear
  o.ScaleWidth 2, msoFalse: Say "scale " & i, o.Width & " " & o.Height & " " & Caught(): Err.Clear
 Next
End Sub
Public Sub AskReal5()
 Open ThisWorkbook.Path & Application.PathSeparator & "real-macros-5.tsv" For Output As #8
 Application.DisplayAlerts = False
 WholeRows
 Wide
 SeriesText
 Proportions
 Close #8
 Application.DisplayAlerts = True
End Sub
