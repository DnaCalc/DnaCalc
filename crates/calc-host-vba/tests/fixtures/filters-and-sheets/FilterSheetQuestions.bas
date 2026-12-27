Attribute VB_Name = "FilterSheetQuestions"
Option Explicit
' Filters without arrows, over merged cells and with a sort order, whole worksheets copied, borders and selections
' (dc-3zb90). Save a new macro workbook in a folder of its own, import this module and LabelWords.bas, run
' AskFilterSheets. The answers go to filter-sheet-questions.tsv beside the workbook. filters-by-excel.xlsx is written
' and closed. No window needs an answer.
Private Sub Say(ByVal what As String, ByVal answer As String)
 Print #8, what & vbTab & Replace(Replace(answer, vbLf, "|"), vbCr, "^")
End Sub

Private Function Caught() As String
 If Err.Number = 0 Then Caught = "done" Else Caught = "error " & Err.Number & " " & Err.Description
End Function

Private Function Hid(ByVal w As Worksheet, ByVal last As Long) As String
 Dim i As Long
 For i = 1 To last
  If w.Rows(i).Hidden Then Hid = Hid & i & " "
 Next
End Function

Private Function NewList(ByVal b As Workbook, ByVal title As String) As Worksheet
 Dim w As Worksheet: Set w = b.Worksheets.Add(After:=b.Worksheets(b.Worksheets.Count)): w.Name = title
 w.Range("A1:C1").Value = Array("Name", "Count", "Kind")
 w.Range("A2:C2").Value = Array("b", 2, "x"): w.Range("A3:C3").Value = Array("a", 3, "y")
 w.Range("A4:C4").Value = Array("c", 1, "x"): w.Range("A5:C5").Value = Array("a", 5, "z")
 w.Range("A6:C6").Value = Array("b", 4, "y")
 Set NewList = w
End Function

Private Function Edges(ByVal r As Range) As String
 Dim i
 For Each i In Array(7, 8, 9, 10, 11, 12)
  On Error Resume Next: Err.Clear
  Dim v: v = Empty: v = r.Borders(i).LineStyle
  If Err.Number <> 0 Then Edges = Edges & i & ":error " & Err.Number & " " Else If IsNull(v) Then Edges = Edges & i & ":Null " Else Edges = Edges & i & ":" & v & " "
 Next
End Function

Public Function FoundIn(ByVal where As Range, ByVal what As String, ByVal lookIn As Long) As String
 Dim c As Range
 On Error Resume Next
 Set c = where.Find(what, After:=where.Cells(where.Cells.Count), LookIn:=lookIn, LookAt:=xlWhole)
 If Err.Number <> 0 Then FoundIn = "error " & Err.Number: Exit Function
 If c Is Nothing Then FoundIn = "nothing" Else FoundIn = c.Address(False, False)
 Err.Clear: Set c = where.FindNext(c)
 If c Is Nothing Then FoundIn = FoundIn & " next nothing " & Err.Number Else FoundIn = FoundIn & " next " & c.Address(False, False)
End Function

Public Function ShownText(ByVal where As Range) As String
 If IsNull(where.Text) Then ShownText = "Null" Else ShownText = where.Text
End Function

Private Function Rule(ByVal w As Worksheet) As String
 Dim f As Object
 On Error Resume Next
 Rule = w.Cells.FormatConditions.Count & " "
 Set f = w.Cells.FormatConditions(1)
 f.AppliesTo.Cells(1, 1).Select
 Rule = Rule & f.AppliesTo.Address(False, False) & " " & f.Formula1
End Function

Public Sub AskFilterSheets()
 Dim folder As String, b As Workbook, w As Worksheet, n As Worksheet, o As ListObject, i As Long, v
 folder = ThisWorkbook.Path & Application.PathSeparator
 Open folder & "filter-sheet-questions.tsv" For Output As #8
 Say "version", Application.Version & "." & Application.Build & " " & Application.International(xlCountrySetting)
 Set b = Workbooks.Add(xlWBATWorksheet)
 On Error Resume Next

 ' --- arrows that a macro hides; the file shows them
 Set w = NewList(b, "hidden then other"): Err.Clear
 w.Range("A1:C6").AutoFilter 1, "a", xlAnd, , False: w.Range("A1:C6").AutoFilter 2, ">3": Say "hidden then other", Caught() & " " & Hid(w, 6)
 Set w = NewList(b, "hidden then same"): Err.Clear
 w.Range("A1:C6").AutoFilter 1, "a", xlAnd, , False: w.Range("A1:C6").AutoFilter 1, "b": Say "hidden then same", Caught() & " " & Hid(w, 6)
 Set w = NewList(b, "hidden then all"): Err.Clear
 w.Range("A1:C6").AutoFilter 1, "a", xlAnd, , False: w.ShowAllData: Say "hidden then all", Caught() & " " & Hid(w, 6)
 Set w = NewList(b, "hidden no condition"): Err.Clear
 w.Range("A1:C6").AutoFilter 1, , , , False: w.Range("A1:C6").AutoFilter 3, , , , False: Say "hidden no condition", Caught() & " " & w.AutoFilterMode & w.FilterMode
 Set w = NewList(b, "hidden no field"): Err.Clear
 w.Range("A1:C6").AutoFilter VisibleDropDown:=False: Say "hidden no field", Caught() & " " & w.AutoFilterMode
 Set w = NewList(b, "hidden in table"): Err.Clear
 Set o = w.ListObjects.Add(xlSrcRange, w.Range("A1:C6"), , xlYes): o.Range.AutoFilter 2, ">2", xlAnd, , False
 Say "hidden in table", Caught() & " " & Hid(w, 6) & o.ShowAutoFilterDropDown
 Err.Clear: o.ShowAutoFilterDropDown = False: Say "table without arrows", Caught() & " " & o.ShowAutoFilterDropDown & o.ShowAutoFilter & Hid(w, 6)

 ' --- merged cells
 Set w = NewList(b, "merged header"): Err.Clear
 w.Range("B1").ClearContents: w.Range("A1:B1").Merge: w.Range("A1:C6").AutoFilter: Say "merged header", Caught() & " " & w.AutoFilter.Range.Address & " " & w.AutoFilter.Filters.Count
 Err.Clear: w.Range("A1:C6").AutoFilter 2, ">3": Say "merged header, second column", Caught() & " " & Hid(w, 6)
 Set w = NewList(b, "merged after"): Err.Clear
 w.Range("A1:C6").AutoFilter: Application.DisplayAlerts = False: w.Range("B1:C1").Merge: Application.DisplayAlerts = True
 Say "merged after", Caught() & " " & w.AutoFilterMode
 Err.Clear: w.Range("B1:C1").UnMerge: Say "unmerged", Caught()
 Set w = NewList(b, "tall header"): Err.Clear
 Application.DisplayAlerts = False: w.Range("A1:A2").Merge: w.Range("C1:C2").Merge: Application.DisplayAlerts = True
 w.Range("A1:C6").AutoFilter 1, "a": Say "tall header", Caught() & " " & w.AutoFilter.Range.Address & " " & Hid(w, 6)
 Set w = NewList(b, "merged rows"): Err.Clear
 Application.DisplayAlerts = False: w.Range("A3:A4").Merge: Application.DisplayAlerts = True
 w.Range("A1:C6").AutoFilter 1, "a": Say "merged rows", Caught() & " " & Hid(w, 6)
 Err.Clear: w.Range("A1:C6").AutoFilter 1, "=": Say "merged rows, blanks", Caught() & " " & Hid(w, 6)
 Set w = NewList(b, "merged sort"): w.Range("A1:C6").AutoFilter
 Application.DisplayAlerts = False: w.Range("A3:A4").Merge: Application.DisplayAlerts = True: Err.Clear
 w.AutoFilter.Sort.SortFields.Add w.Range("B1:B6"): w.AutoFilter.Sort.Apply: Say "merged sort", Caught() & " " & w.Range("B2").Value

 ' --- what a filter remembers of a sort; the file shows it
 Set w = NewList(b, "range sort"): w.Range("A1:C6").AutoFilter: Err.Clear
 w.Range("A1:C6").Sort w.Range("B1"), xlDescending, Header:=xlYes: Say "range sort", Caught() & " " & w.AutoFilter.Sort.SortFields.Count & " " & w.Sort.SortFields.Count
 Set w = NewList(b, "filter sort"): w.Range("A1:C6").AutoFilter: Err.Clear
 w.AutoFilter.Sort.SortFields.Add w.Range("B1:B6"), xlSortOnValues, xlDescending: w.AutoFilter.Sort.SortFields.Add w.Range("A1:A6")
 w.AutoFilter.Sort.Header = xlYes: w.AutoFilter.Sort.Apply: Say "filter sort", Caught() & " " & w.AutoFilter.Sort.SortFields.Count & " " & w.Sort.SortFields.Count & " " & w.Range("B2").Value
 Err.Clear: w.Range("A1:C6").AutoFilter 1, "a": Say "filter sort, then a condition", Caught() & " " & w.AutoFilter.Sort.SortFields.Count
 w.Range("B2").Value = 0: Err.Clear: w.AutoFilter.ApplyFilter: Say "filter sort, applied again", Caught() & " " & w.Range("B2").Value & "," & w.Range("B3").Value & "," & w.Range("B4").Value & "," & w.Range("B5").Value & "," & w.Range("B6").Value & " " & Hid(w, 6)
 Err.Clear: w.Columns(1).Insert: Say "filter sort, column inserted", Caught() & " " & w.AutoFilter.Range.Address & " " & w.AutoFilter.Sort.SortFields(1).Key.Address
 Err.Clear: w.Columns(3).Delete: Say "filter sort, key deleted", Caught() & " " & w.AutoFilter.Range.Address & " " & w.AutoFilter.Sort.SortFields.Count
 Set w = NewList(b, "sheet sort"): w.Range("A1:C6").AutoFilter: Err.Clear
 w.Sort.SortFields.Add w.Range("B1:B6"): w.Sort.SetRange w.Range("A1:C6"): w.Sort.Header = xlYes: w.Sort.Apply: Say "sheet sort", Caught() & " " & w.AutoFilter.Sort.SortFields.Count & " " & w.Sort.SortFields.Count

 ' --- a whole worksheet copied
 Set w = NewList(b, "whole"): w.Rows(3).RowHeight = 40: w.Rows(9).Hidden = True: w.Rows(12).RowHeight = 50: w.Columns(2).ColumnWidth = 20: w.Columns(5).Hidden = True
 w.Columns("H:XFD").Interior.Color = vbYellow: w.Rows(4).Interior.Color = vbRed: w.Rows("14:15").Group: w.StandardWidth = 12: w.PageSetup.LeftHeader = "head"
 Set n = b.Worksheets.Add(After:=w): n.Name = "whole copy": n.Rows(20).RowHeight = 33: n.Rows(21).Hidden = True: n.Columns(4).ColumnWidth = 30: n.Range("A30").Value = "old"
 Err.Clear: w.Cells.Copy n.Cells: Say "whole", Caught()
 Err.Clear: Say "whole, sizes", n.Rows(3).RowHeight & " " & n.Rows(9).Hidden & " " & n.Rows(12).RowHeight & " " & n.Rows(20).RowHeight & " " & n.Rows(21).Hidden & " " & n.Columns(2).ColumnWidth & " " & n.Columns(4).ColumnWidth & " " & n.Columns(5).Hidden & " " & n.StandardWidth & " " & n.Rows(14).OutlineLevel & " " & Caught()
 Err.Clear: Say "whole, colors", n.Range("XFD1000").Interior.Color & " " & n.Range("XFD4").Interior.Color & " " & n.Range("A30").Value & " " & n.UsedRange.Address & " " & w.UsedRange.Address & " " & Caught()
 Set n = b.Worksheets.Add(After:=n): n.Name = "whole paste": Err.Clear
 w.Cells.Copy: n.Range("A1").PasteSpecial xlPasteFormats: Application.CutCopyMode = False
 Say "whole, formats", Caught() & " " & n.Rows(3).RowHeight & " " & n.Columns(2).ColumnWidth & " " & n.Range("XFD4").Interior.Color
 Set n = b.Worksheets.Add(After:=n): n.Name = "whole paste values": Err.Clear
 w.Cells.Copy: n.Range("A1").PasteSpecial xlPasteValues: Application.CutCopyMode = False
 Say "whole, values", Caught() & " " & n.Rows(3).RowHeight & " " & n.Columns(2).ColumnWidth & " " & n.Range("A3").Value
 Err.Clear: w.Cells.Copy: n.Range("B2").PasteSpecial xlPasteAll: Say "whole, at B2", Caught(): Application.CutCopyMode = False

 ' --- borders of one row and one column, and what Select takes
 Set w = b.Worksheets.Add(After:=n): w.Name = "borders": w.Activate
 Err.Clear: w.Range("B2:D2").Borders(xlInsideHorizontal).LineStyle = xlContinuous: Say "one row, inside horizontal", Caught() & " " & Edges(w.Range("B2:D2"))
 Err.Clear: w.Range("B4:B6").Borders(xlInsideVertical).LineStyle = xlContinuous: Say "one column, inside vertical", Caught() & " " & Edges(w.Range("B4:B6"))
 Err.Clear: w.Range("B8").Borders(xlInsideVertical).LineStyle = xlContinuous: Say "one cell, inside vertical", Caught() & " " & Edges(w.Range("B8"))
 Err.Clear: w.Range("B10:D10").Select: Selection.Borders(xlInsideHorizontal).LineStyle = xlNone: Say "one row selected, no line", Caught()
 Err.Clear: w.Range("B10:D10").Borders(xlInsideHorizontal).Weight = xlThin: Say "one row, weight", Caught() & " " & Edges(w.Range("B10:D10"))
 w.Range("F2:H4").Merge: Err.Clear: w.Range("G3").Select: Say "a cell in a merged one", Caught() & " " & Selection.Address & " " & ActiveCell.Address
 Err.Clear: w.Range("E3:F3").Select: Say "through a merged one", Caught() & " " & Selection.Address & " " & ActiveCell.Address
 Err.Clear: w.Columns("G").Select: Say "a column through it", Caught() & " " & Selection.Address & " " & ActiveCell.Address
 Err.Clear: w.Rows(3).Select: Say "a row through it", Caught() & " " & Selection.Address & " " & ActiveCell.Address
 Err.Clear: w.Range("G3").Activate: Say "activated", Caught() & " " & Selection.Address & " " & ActiveCell.Address

 ' --- charts whose series are given as text
 Set w = NewList(b, "series"): Dim c As Chart, s As Series: Set c = w.ChartObjects.Add(200, 10, 300, 200).Chart
 Set s = c.SeriesCollection.NewSeries
 For Each v In Array("=series!R2C2:R6C2", "='series'!$B$2:$B$6", "=series!B2:B6", "series!R2C2:R6C2", "=R2C2:R6C2", "={1,2,3}", "{4,5}", "7", "=7", "abc", "={1;2}", "={""5"",6}", "=nowhere!R1C1")
  Err.Clear: s.Values = v: Say "values " & v, Caught() & " " & s.Formula
 Next
 For Each v In Array("=series!R2C1:R6C1", "=series!R2C1", "=(series!R2C1:R3C1,series!R5C1:R6C1)", "={""p"",""q""}")
  Err.Clear: s.XValues = v: Say "categories " & v, Caught() & " " & s.Formula
 Next
 Err.Clear: s.Name = "=series!R1C2": Say "name in numbers", Caught() & " " & s.Formula

 ' --- protected again for the person only, and frozen rows
 Set w = NewList(b, "protect again"): w.Protect: Err.Clear: w.Range("A2").Value = 1: Say "protected, a value", Caught()
 Err.Clear: w.Protect UserInterfaceOnly:=True: Say "again for the person only", Caught() & " " & w.ProtectContents & w.ProtectDrawingObjects & w.ProtectionMode & w.Protection.AllowFormattingCells
 Err.Clear: w.Range("A2").Value = 1: Say "then a value", Caught()
 Err.Clear: w.Protect UserInterfaceOnly:=True, AllowFormattingCells:=True: Say "with one thing more", Caught() & " " & w.Protection.AllowFormattingCells & w.ProtectionMode
 Err.Clear: w.Protect UserInterfaceOnly:=False: Say "back", Caught() & " " & w.ProtectionMode: Err.Clear: w.Range("A2").Value = 1: Say "back, a value", Caught()
 Err.Clear: w.Protect "pw", UserInterfaceOnly:=True: Say "with a password now", Caught() & " " & w.ProtectionMode: Err.Clear: w.Unprotect: Say "without it off", Caught() & " " & w.ProtectContents
 w.Unprotect "pw": Set w = NewList(b, "frozen"): w.Activate
 ActiveWindow.SplitColumn = 1: ActiveWindow.SplitRow = 3: ActiveWindow.FreezePanes = True
 For Each v In Array(9, 1, 3, 4, 2): Err.Clear: ActiveWindow.ScrollRow = v: Say "row " & v, Caught() & " " & ActiveWindow.ScrollRow & " " & ActiveWindow.ScrollColumn & " " & ActiveWindow.VisibleRange.Cells(1, 1).Address: Next
 For Each v In Array(5, 1): Err.Clear: ActiveWindow.ScrollColumn = v: Say "column " & v, Caught() & " " & ActiveWindow.ScrollRow & " " & ActiveWindow.ScrollColumn: Next

 ' --- what Value gives for a number under a format, arrays of another size than the range, and the status bar
 Set w = NewList(b, "kinds"): Dim f, x, t As String
 For Each f In Array("General", "[$-F800]dddd, mmmm dd, yyyy", "[$-F400]h:mm:ss AM/PM", "[$-411]ge.m.d", "ggge", "e", "[>=100]0.0;[<0]-0;0", "General"" kg""", "[<5]yyyy;0", "[>5]yyyy;0", "[<100]yyyy;[>=50000]yyyy;0", "[=0]yyyy;0", "[Red][>5]yyyy;0", "[h]:mm", "[>5]$0;0", "[<5]$0;0", "0;yyyy", "0;0;yyyy", "yyyy;0", "@", "0.00E+00", "# ?/?", "b2yyyy", "mmmmm", "[DBNum1]0", "[Color 12]0", "0""d""", "\d0", """d""0")
  t = ""
  For Each x In Array(-1.5, 0, 1.5, 45000.5)
   w.Range("F1").NumberFormat = "General": w.Range("F1").Value2 = x: Err.Clear: w.Range("F1").NumberFormat = f: If Err.Number <> 0 Then t = t & "format error "
   Err.Clear: v = Empty: v = w.Range("F1").Value: If Err.Number = 0 Then t = t & TypeName(v) & " " Else t = t & "error " & Err.Number & " "
  Next
  Say "kind " & f, t
 Next
 Dim many(2, 2) As Double, row2(1 To 1, 1 To 3) As Double, column2(1 To 3, 1 To 1) As Double, k As Long
 For i = 0 To 2: For k = 0 To 2: many(i, k) = i * 3 + k + 1: Next: Next
 For i = 1 To 3: row2(1, i) = i: column2(i, 1) = i: Next
 For Each x In Array("A20:B21", "A20:E24", "A20", "A20:A22", "A20:C20", "A20:B21,D20:E21")
  For i = 1 To 6
   w.Range("A20:G26").ClearContents: Err.Clear
   Select Case i
    Case 1: w.Range(x).Value = many
    Case 2: w.Range(x).Value = row2
    Case 3: w.Range(x).Value = column2
    Case 4: w.Range(x).Value = Array(1, 2, 3)
    Case 5: w.Range(x).Value2 = row2
    Case 6: w.Range(x).Formula = row2
   End Select
   t = Caught() & " "
   For Each v In w.Range("A20:E24").Rows: For k = 1 To 5: t = t & v.Cells(1, k).Text & ",": Next: t = t & ";": Next
   Say "array " & i & " into " & x, t
  Next
 Next
 For Each x In Array(True, 12.5, 7, "", "words", False, #1/2/2026#, Empty, Null)
  Err.Clear: Application.StatusBar = x: t = Caught(): v = Application.StatusBar: Say "status bar " & TypeName(x), t & " " & TypeName(v) & " " & v
 Next
 Application.StatusBar = False

 ' --- formulas given to Value, names that are no plain range, and no choice in a list
 Set w = NewList(b, "by value"): w.Range("H1:H3").Value = 2: Application.Calculation = xlCalculationManual
 Err.Clear: w.Range("J1").Value = "=H1+1": w.Range("J2") = "=H1+2": w.Range("J3").Formula = "=H1+3": Say "manual, by Value", Caught() & " " & w.Range("J1").Value & " " & w.Range("J2").Value & " " & w.Range("J3").Value
 w.Range("H1").Value = 5: Say "manual, after a change", w.Range("J1").Value & " " & w.Range("J3").Value & " " & Application.CalculationState
 Application.Calculation = xlCalculationAutomatic
 For Each v In Array("=H1:H3*2", "=H1:H3", "=SUM(H1:H3*2)", "=ROW(H1:H3)", "=TRANSPOSE(H1:H3)", "=IF(H1:H3>1,1,2)", "=INDEX(H1:H3,2)", "=SEQUENCE(3)")
  w.Range("L1:N5").ClearContents: Err.Clear: w.Range("L1").Value = v
  Say "by Value " & v, Caught() & " " & w.Range("L1").Formula & " " & w.Range("L1").Formula2 & " " & w.Range("L1").HasArray & " " & w.Range("L1").HasSpill & " " & w.Range("L2").Text
  w.Range("L1:N5").ClearContents: Err.Clear: w.Range("L1").Formula = v
  Say "by Formula " & v, Caught() & " " & w.Range("L1").Formula & " " & w.Range("L1").Formula2 & " " & w.Range("L1").HasArray & " " & w.Range("L1").HasSpill & " " & w.Range("L2").Text
 Next
 Dim here As Worksheet: Set here = ThisWorkbook.Worksheets(1): here.Range("A1").Value = 5: here.Range("A2").Formula = "=A1+2": here.Range("A3").Value = "seven": here.Range("A5").Value = 7
 here.Range("D1").Formula = "=FoundIn(A1:A9,""7"",-4163)": here.Range("D2").Formula = "=FoundIn(A1:A9,""=A1+2"",-4123)": here.Range("D3").Formula = "=FoundIn(A1:A9,""SEVEN"",-4163)"
 Say "Find in a function", here.Range("D1").Text & " / " & here.Range("D2").Text & " / " & here.Range("D3").Text
 here.Range("A1").Value = 6: Say "Find in a function, after a change", here.Range("D1").Text & " / " & here.Range("D2").Text
 b.Names.Add "one", "='by value'!$A$1:$B$2": b.Names.Add "both", "=one,'by value'!$D$4": b.Names.Add "moving", "=OFFSET('by value'!$A$1,0,0,'by value'!$H$2,1)"
 b.Names.Add "indirect", "=INDIRECT(""'by value'!A1"")": b.Names.Add "words", "=""BW2""": b.Names.Add "number", "=1": b.Names.Add "rows", "='by value'!$5:$6": b.Names.Add "sheets", "=series!$A$1,'by value'!$A$1"
 b.Names.Add "gone", "=#REF!": b.Names.Add "cross", "='by value'!$A$1:$C$3 'by value'!$B$2:$D$9": b.Names.Add "indexed", "=INDEX('by value'!$A$1:$C$6,2,2)"
 For Each v In Array("one", "both", "moving", "indirect", "words", "number", "rows", "sheets", "gone", "cross", "indexed")
  Err.Clear: Dim a As String: a = "": a = b.Names(v).RefersToRange.Address(External:=True): Say "RefersToRange " & v, Caught() & " " & a
 Next
 w.Range("P1").Value = "a": w.Range("P2").Value = "b": Dim d As Object: Set d = w.DropDowns.Add(300, 10, 80, 20): d.ListFillRange = "P1:P2": d.LinkedCell = "P5"
 For Each v In Array(2, 0, 1, 3, -1): Err.Clear: d.Value = v: Say "list choice " & v, Caught() & " " & d.Value & " " & d.ListIndex & " " & w.Range("P5").Value: Next
 Set d = w.ListBoxes.Add(300, 60, 80, 60): d.ListFillRange = "P1:P2"
 For Each v In Array(2, 0, 3): Err.Clear: d.Value = v: Say "list box choice " & v, Caught() & " " & d.Value & " " & d.ListIndex: Next

 ' --- a conditional format that loses its first row or column, and rows inserted with the format of those below
 Set w = b.Worksheets.Add(After:=w): w.Name = "rules": w.Activate: Err.Clear
 w.Range("A2:A5").FormatConditions.Add xlExpression, , "=$B2>A$1": w.Rows(2).Delete: Say "rule, first row deleted", Caught() & " " & Rule(w)
 w.Range("A1").Select: w.Cells.FormatConditions.Delete: w.Range("A1:A5").FormatConditions.Add xlExpression, , "=$B1>1": w.Rows("1:2").Delete: Say "rule, two rows deleted", Caught() & " " & Rule(w)
 w.Range("A1").Select: w.Cells.FormatConditions.Delete: w.Range("A1:D1").FormatConditions.Add xlExpression, , "=A$1=B$1": w.Columns(1).Delete: Say "rule, first column deleted", Caught() & " " & Rule(w)
 w.Range("A1").Select: w.Cells.FormatConditions.Delete: w.Range("A3:A6").FormatConditions.Add xlCellValue, xlGreater, "=$A$3+A2": w.Range("A3").Delete xlShiftUp: Say "rule, first cell deleted", Caught() & " " & Rule(w)
 w.Range("A10").Interior.Color = vbRed: w.Range("A11").Interior.Color = vbBlue: Err.Clear: w.Rows(11).Insert CopyOrigin:=xlFormatFromRightOrBelow
 Say "row inserted, format from below", Caught() & " " & w.Range("A11").Interior.Color & " " & w.Range("A12").Interior.Color
 w.Rows(11).RowHeight = 40: w.Rows(12).RowHeight = 50: Err.Clear: w.Rows("12:13").Insert xlShiftDown, xlFormatFromRightOrBelow
 Say "rows inserted, height from below", Caught() & " " & w.Rows(12).RowHeight & " " & w.Rows(13).RowHeight & " " & w.Rows(14).RowHeight & " " & w.Range("A12").Interior.Color
 w.Range("D10").Interior.Color = vbRed: w.Range("E10").Interior.Color = vbBlue: w.Columns(5).ColumnWidth = 20: Err.Clear: w.Columns(5).Insert CopyOrigin:=xlFormatFromRightOrBelow
 Say "column inserted, format from the right", Caught() & " " & w.Range("E10").Interior.Color & " " & w.Columns(5).ColumnWidth & " " & w.Columns(6).ColumnWidth
 here.Range("F1").Value = 1.5: here.Range("F1").NumberFormat = "0.00": here.Range("F2").Value = DateSerial(2026, 12, 27): here.Range("F2").NumberFormat = "d mmm yyyy": here.Range("G1").Formula = "=ShownText(F1)": here.Range("G2").Formula = "=ShownText(F2)": here.Range("G3").Formula = "=ShownText(F1:F2)"
 Dim box As Shape: Set box = w.Shapes.AddShape(1, 10, 200, 40, 20)
 For Each v In Array(1, 0, 2, 0, -2, 0, 5, 0, True, "0", "1", "True"): Err.Clear: box.Visible = v: Say "Shape.Visible = " & v & " " & TypeName(v), Caught() & " " & box.Visible: Next
 Say "Text in a function", here.Range("G1").Text & " / " & here.Range("G2").Text & " / " & here.Range("G3").Text

 Err.Clear: Say "labels", CStr(Application.Run("'" & ThisWorkbook.Name & "'!LabelWords")): If Err.Number <> 0 Then Say "labels", Caught()
 Err.Clear: Application.DisplayAlerts = False: b.SaveAs folder & "filters-by-excel.xlsx", xlOpenXMLWorkbook: Say "saved", Caught()
 b.Close False: Application.DisplayAlerts = True
 Say "end", "done"
 Close #8
End Sub
