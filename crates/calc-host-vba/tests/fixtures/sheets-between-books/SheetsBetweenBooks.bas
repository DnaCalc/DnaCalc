Attribute VB_Name = "SheetsBetweenBooks"
Option Explicit
' What goes along when a macro copies or moves a sheet to another open workbook, and what stays (dc-fa8cx). Save a new macro
' workbook in a folder of its own, import this module and run AskSheetsBetweenBooks. The answers go to
' sheets-between-books.tsv beside the workbook. Every workbook it makes is closed without saving. No dialog should open.
Private Sub Note(ByVal what As String, ByVal answer As Variant)
 Dim r As String
 If Err.Number <> 0 Then
  r = "error " & Err.Number: Err.Clear
 ElseIf IsError(answer) Then
  r = CStr(answer)
 Else
  r = Replace(Replace(CStr(answer), vbCr, "\r"), vbLf, "\n")
 End If
 Print #8, what & vbTab & r
End Sub

' The books are Book1, Book2 and so on, by how many were made before: they are called A, B and C here.
Private Function Plain(ByVal text As String, ByVal a As Workbook, ByVal b As Workbook) As String
 On Error Resume Next
 Plain = Replace(text, b.Name, "B")
 Plain = Replace(Plain, a.Name, "A")
End Function

Private Function SheetList(ByVal b As Workbook) As String
 Dim s As Object
 For Each s In b.Sheets
  SheetList = SheetList & s.Name & ","
 Next s
End Function

Private Sub Names_(ByVal tag As String, ByVal b As Workbook, ByVal a As Workbook, ByVal c As Workbook)
 Dim n As Name
 On Error Resume Next
 Note tag & " names", b.Names.Count
 For Each n In b.Names
  Note tag & " name " & n.Name, Plain(n.RefersTo, a, c)
 Next n
End Sub

Private Sub Cells_(ByVal tag As String, ByVal s As Worksheet, ByVal a As Workbook, ByVal b As Workbook)
 Dim i As Long
 On Error Resume Next
 For i = 1 To 14
  Note tag & " A" & i, Plain(s.Cells(i, 1).Formula, a, b) & " | " & s.Cells(i, 1).Text
 Next i
End Sub

Private Sub Looks(ByVal tag As String, ByVal s As Worksheet, ByVal a As Workbook, ByVal b As Workbook)
 Dim r As Variant, t As ListObject, p As Shape
 On Error Resume Next
 r = "": r = s.Range("A1").Interior.Color & " " & s.Range("A1").Font.Bold & " " & s.Range("A1").NumberFormat & " " & s.Columns(1).ColumnWidth: Note tag & " looks", r
 r = "": r = s.Range("A1").Style.Name & " " & s.Range("B2").Style.Name: Note tag & " styles", r
 r = "": r = s.Range("A1").Comment.Text: Note tag & " note", r
 r = "": r = Plain(s.Range("A1").Validation.Formula1, a, b): Note tag & " validation", r
 r = "": r = Plain(s.Range("A2").FormatConditions(1).Formula1, a, b) & " " & s.Range("A2").FormatConditions(1).Interior.Color: Note tag & " condition", r
 For Each t In s.ListObjects
  Note tag & " table", t.Name & " " & t.Range.Address & " " & t.TableStyle
 Next t
 For Each p In s.Shapes
  r = "": r = Plain(p.OnAction, a, b): Note tag & " shape " & p.Name, r
 Next p
 r = "": r = Plain(s.ChartObjects(1).Chart.SeriesCollection(1).Formula, a, b): Note tag & " series", r
 r = "": r = Plain(s.ChartObjects(1).Chart.SeriesCollection(2).Formula, a, b): Note tag & " series of another sheet", r
 r = "": r = s.PageSetup.Orientation & " " & s.PageSetup.PrintArea & " " & s.Tab.Color: Note tag & " page", r
 r = "": r = s.ProtectContents & " " & s.Visible: Note tag & " protection", r
End Sub

' A workbook with two sheets that need each other, names of every kind, a table, a button and a chart.
Private Function MakeSource() As Workbook
 Dim a As Workbook, s As Worksheet, o As Worksheet, st As Style
 Set a = Workbooks.Add(xlWBATWorksheet)
 Set s = a.Worksheets(1): s.Name = "Data"
 Set o = a.Worksheets.Add(After:=s): o.Name = "Other"
 o.Range("A1").Value = 17: o.Range("A2").Value = 18
 s.Range("B1").Value = 3: s.Range("B2").Value = 4
 a.Names.Add "Factor", "=Data!$B$1"
 a.Names.Add "Unused", "=Data!$B$2"
 a.Names.Add "Far", "=Other!$A$1"
 a.Names.Add "FarUnused", "=Other!$A$2"
 a.Names.Add "Fixed", "=42"
 a.Names.Add "Both", "=Factor+Far"
 a.Names.Add "InRule", "=Data!$B$2"
 s.Names.Add "Own", "=Data!$A$1"
 s.Names.Add "OwnUnused", "=Other!$A$1"
 s.Range("D1").Value = "Item": s.Range("E1").Value = "Sum": s.Range("D2").Value = "x": s.Range("E2").Value = 4
 s.ListObjects.Add(1, s.Range("D1:E2"), , 1).Name = "Items"
 o.Range("D1").Value = "Item": o.Range("E1").Value = "Sum": o.Range("D2").Value = "y": o.Range("E2").Value = 5
 o.ListObjects.Add(1, o.Range("D1:E2"), , 1).Name = "Others"
 s.Range("A1").Value = 5
 s.Range("A2").Formula = "=A1*2"
 s.Range("A3").Formula = "=Data!A1+Other!A1"
 s.Range("A4").Formula = "=Factor*A1"
 s.Range("A5").Formula = "=Own"
 s.Range("A6").Formula = "=SUM(Items[Sum])"
 s.Range("A7").Formula = "=SUM(Others[Sum])"
 s.Range("A8").Formula = "=Far"
 s.Range("A9").Formula = "=Fixed"
 s.Range("A10").Formula = "=Both"
 s.Range("A12").Formula = "=INDIRECT(""Other!A1"")"
 s.Range("A13").FormulaArray = "=SUM(Other!A1:A2*2)"
 s.Range("A1").Interior.Color = 255: s.Range("A1").Font.Bold = True: s.Range("A1").NumberFormat = "0.00": s.Columns(1).ColumnWidth = 20
 Set st = a.Styles.Add("Special"): st.Font.Italic = True: s.Range("B2").Style = "Special"
 s.Range("A1").AddComment "Note"
 s.Range("A1").Validation.Add 3, 1, 1, "=InRule"
 s.Range("A2").FormatConditions.Add(2, , "=$A$1>Factor").Interior.Color = 65535
 s.Shapes.AddShape(1, 200, 100, 50, 20).Name = "Box": s.Shapes("Box").OnAction = "'" & a.Name & "'!Press"
 With s.ChartObjects.Add(300, 150, 200, 100).Chart
  .SetSourceData s.Range("A1:A2")
  .SeriesCollection.NewSeries.Values = o.Range("A1:A2")
 End With
 s.PageSetup.Orientation = 2: s.PageSetup.PrintArea = "$A$1:$E$20": s.Tab.Color = 255
 o.Range("B1").Formula = "=Data!A1"
 o.Range("B2").Formula = "=Factor"
 o.Range("B3").Formula = "=SUM(Items[Sum])"
 Set MakeSource = a
End Function

' How a copy or a move leaves both workbooks.
Private Sub Report_(ByVal tag As String, ByVal a As Workbook, ByVal b As Workbook, ByVal t As Object)
 Dim r As Variant, i As Long
 On Error Resume Next
 r = "": r = IIf(ActiveWorkbook Is b, "B", "A") & " " & ActiveSheet.Name & " " & t.Name & " " & t.CodeName: Note tag & " active", r
 r = "": r = SheetList(a): Note tag & " sheets of A", r
 r = "": r = SheetList(b): Note tag & " sheets of B", r
 Cells_ tag, t, a, b
 Looks tag, t, a, b
 Names_ tag & " B", b, a, b
 Names_ tag & " A", a, a, b
 For i = 1 To 3
  Note tag & " Other B" & i, Plain(a.Worksheets("Other").Cells(i, 2).Formula, a, b) & " | " & a.Worksheets("Other").Cells(i, 2).Text
 Next i
 r = "": r = UBound(b.LinkSources(1)): Note tag & " links of B", r
 r = "": r = UBound(a.LinkSources(1)): Note tag & " links of A", r
End Sub

Private Sub Shut(ByVal a As Workbook)
 On Error Resume Next
 a.Close False
End Sub

Public Sub AskSheetsBetweenBooks()
 Dim a As Workbook, b As Workbook, c As Workbook, r As Variant, s As Object, books As Long, k As Chart
 On Error Resume Next
 Application.DisplayAlerts = False
 Open ThisWorkbook.Path & Application.PathSeparator & "sheets-between-books.tsv" For Output As #8

 Set a = MakeSource(): Note "source", SheetList(a)
 Set b = Workbooks.Add(xlWBATWorksheet): b.Worksheets(1).Name = "First"
 a.Worksheets("Data").Copy After:=b.Worksheets(1): Note "copy after", "done"
 Report_ "copy", a, b, b.Worksheets(2)
 ' Once more: every name, table and sheet name is taken now.
 a.Worksheets("Data").Copy Before:=b.Worksheets(1): Note "second copy", "done"
 Report_ "second", a, b, b.Worksheets(1)
 Shut b: Shut a

 ' A workbook with names and tables of the same name that mean something else.
 Set a = MakeSource()
 Set b = Workbooks.Add(xlWBATWorksheet): b.Worksheets(1).Name = "Other"
 b.Worksheets(1).Range("A1").Value = 100: b.Names.Add "Factor", "=Other!$A$1": b.Names.Add "Fixed", "=43": b.Names.Add "Own", "=7"
 b.Styles.Add("Special").Font.Bold = True
 b.Worksheets(1).Range("D1").Value = "Item": b.Worksheets(1).Range("D2").Value = "z"
 b.Worksheets(1).ListObjects.Add(1, b.Worksheets(1).Range("D1:D2"), , 1).Name = "Items"
 a.Worksheets("Data").Copy After:=b.Worksheets(1): Note "copy to names that are taken", "done"
 Report_ "taken", a, b, b.Worksheets(2)
 r = "": r = b.Worksheets(2).Range("B2").Font.Bold & " " & b.Worksheets(2).Range("B2").Font.Italic: Note "taken style", r
 Shut b: Shut a

 Set a = MakeSource()
 Set b = Workbooks.Add(xlWBATWorksheet): b.Worksheets(1).Name = "First"
 a.Worksheets("Data").Move Before:=b.Worksheets(1): Note "move", "done"
 Report_ "move", a, b, b.Worksheets(1)
 ' The last sheet of a workbook takes the workbook with it.
 books = Workbooks.Count
 a.Worksheets("Other").Move After:=b.Worksheets(b.Worksheets.Count): Note "move the last sheet", "done"
 r = "": r = Workbooks.Count - books & " " & SheetList(b): Note "after the last sheet", r
 Cells_ "last", b.Worksheets("Data"), a, b
 r = "": r = b.Worksheets("Other").Range("B1").Formula & " " & b.Worksheets("Other").Range("B2").Formula & " " & b.Worksheets("Other").Range("B3").Formula: Note "last Other", r
 Shut b: Shut a

 ' Both at once, and to a workbook of their own.
 Set a = MakeSource()
 Set b = Workbooks.Add(xlWBATWorksheet): b.Worksheets(1).Name = "First"
 a.Worksheets(Array("Data", "Other")).Copy After:=b.Worksheets(1): Note "copy both", "done"
 Report_ "both", a, b, b.Worksheets(2)
 r = "": r = b.Worksheets(3).Range("B1").Formula & " " & b.Worksheets(3).Range("B2").Formula & " " & b.Worksheets(3).Range("B3").Formula: Note "both Other", r
 Shut b
 books = Workbooks.Count
 a.Worksheets("Data").Copy: Note "copy to a new workbook", "done"
 r = "": r = Workbooks.Count - books: Note "new workbooks", r
 Set b = ActiveWorkbook
 If Not b Is a Then Report_ "new", a, b, b.Worksheets(1): Shut b
 books = Workbooks.Count
 a.Worksheets("Data").Move: Note "move to a new workbook", "done"
 Set b = ActiveWorkbook
 If Not b Is a Then Report_ "moved new", a, b, b.Worksheets(1): Shut b
 Shut a

 ' Hidden and protected sheets, a protected workbook, and places that are none.
 Set a = MakeSource()
 Set b = Workbooks.Add(xlWBATWorksheet): b.Worksheets(1).Name = "First"
 a.Worksheets("Data").Visible = False: a.Worksheets("Data").Protect "secret"
 a.Worksheets("Data").Copy After:=b.Worksheets(1): Note "copy a hidden, protected sheet", "done"
 r = "": r = SheetList(b) & " " & ActiveSheet.Name & " " & b.Sheets(2).Visible & " " & b.Sheets(2).ProtectContents: Note "hidden", r
 b.Sheets(2).Unprotect "secret": Note "its password", "done"
 a.Worksheets("Data").Copy Before:=b.Worksheets(1), After:=b.Worksheets(1): Note "copy before and after", "done"
 r = "": r = SheetList(b): Note "sheets then", r
 b.Protect Structure:=True
 a.Worksheets("Other").Copy After:=b.Worksheets(1): Note "copy into a protected workbook", "done"
 a.Worksheets("Other").Move After:=b.Worksheets(1): Note "move into a protected workbook", "done"
 b.Unprotect
 a.Protect Structure:=True
 a.Worksheets("Other").Copy After:=b.Worksheets(1): Note "copy out of a protected workbook", "done"
 a.Worksheets("Other").Move After:=b.Worksheets(1): Note "move out of a protected workbook", "done"
 r = "": r = SheetList(a) & " " & SheetList(b): Note "sheets at last", r
 a.Unprotect
 Shut b: Shut a

 ' Where a new chart sheet goes, and a chart sheet that goes to another workbook.
 Set a = MakeSource()
 Set b = Workbooks.Add(xlWBATWorksheet): b.Worksheets(1).Name = "First"
 a.Activate: a.Worksheets("Data").Activate: a.Worksheets("Data").Range("H1").Select
 Set k = a.Charts.Add(After:=a.Worksheets("Data")): Note "Charts.Add After the first of two", SheetList(a)
 k.Name = "Plot": k.SetSourceData a.Worksheets("Other").Range("A1:A2")
 Set k = a.Charts.Add(After:=a.Sheets(a.Sheets.Count)): Note "Charts.Add After the last", SheetList(a)
 Set k = a.Charts.Add(Before:=a.Sheets(1)): Note "Charts.Add Before the first", SheetList(a)
 Set k = a.Charts.Add: Note "Charts.Add", SheetList(a)
 a.Charts("Plot").Copy After:=b.Worksheets(1): Note "copy a chart sheet", SheetList(b)
 r = "": r = Plain(b.Charts(1).SeriesCollection(1).Formula, a, b): Note "its series", r
 a.Charts("Plot").Move Before:=b.Worksheets(1): Note "move a chart sheet", SheetList(b)
 r = "": r = Plain(b.Charts(1).SeriesCollection(1).Formula, a, b): Note "its series then", r
 Shut b: Shut a
 Close #8
 Application.DisplayAlerts = True
End Sub
