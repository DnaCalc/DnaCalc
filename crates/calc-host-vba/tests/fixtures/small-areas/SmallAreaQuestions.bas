Attribute VB_Name = "SmallAreaQuestions"
Option Explicit
' Workbook.Date1904, RecentFiles, Watches and CustomViews. Save a new macro workbook in a folder of its own, import this module and
' run AskSmallAreas. The answers go to small-area-questions.tsv beside the workbook. It makes workbooks and Recent.xlsx and Views.xlsx
' beside it and removes them. Of the list of recent files it writes down only the file it adds itself, never another name, and it
' takes that one off again. It does not change how long the list is.
Private story As String
Private Sub Note(ByVal what As String, ByVal answer As String)
 Print #8, story & vbTab & what & vbTab & Replace(Replace(answer, vbLf, "\n"), vbCr, "\r")
End Sub
Private Function Said(ByVal v As Variant) As String
 If IsObject(v) Then
  Said = TypeName(v)
 ElseIf IsError(v) Then
  Said = CStr(v)
 ElseIf IsNull(v) Then
  Said = "Null"
 ElseIf VarType(v) = vbDate Then
  Said = "Date " & Format(v, "yyyy-mm-dd hh:nn:ss")
 Else
  Said = TypeName(v) & " " & CStr(v)
 End If
End Function
' The answer of a property or method, or its error.
Private Function Asked(ByVal o As Object, ByVal member As String, ByVal kind As VbCallType, ParamArray a() As Variant) As String
 On Error Resume Next
 Err.Clear
 Select Case UBound(a)
 Case -1: Asked = Said(CallByName(o, member, kind))
 Case 0: Asked = Said(CallByName(o, member, kind, a(0)))
 Case 1: Asked = Said(CallByName(o, member, kind, a(0), a(1)))
 Case 2: Asked = Said(CallByName(o, member, kind, a(0), a(1), a(2)))
 End Select
 If Err.Number <> 0 Then Asked = "error " & Err.Number & " " & Err.Description: Err.Clear
End Function
Private Sub PutsDates(ByVal w As Workbook, ByVal value As Variant)
 On Error Resume Next
 w.Date1904 = value
 If Err.Number <> 0 Then
  Note "Date1904 = " & TypeName(value) & " " & CStr(value), "error " & Err.Number & " " & Err.Description
 Else
  Note "Date1904 = " & TypeName(value) & " " & CStr(value), Said(w.Date1904)
 End If
End Sub
Private Sub Dates(ByVal s As Worksheet)
 Dim c As Range
 For Each c In s.Range("A1:A14").Cells
  Note c.Address(False, False) & " " & c.Formula, Said(c.Value) & " | " & Said(c.Value2) & " | " & c.Text & " | " & c.NumberFormat
 Next
End Sub
Private Sub AskDates()
 Dim w As Workbook, other As Workbook, s As Worksheet, i As Long
 Set w = Workbooks.Add: Set s = w.Worksheets(1)
 s.Columns("A:C").ColumnWidth = 24
 s.Range("A1").Value = DateSerial(2026, 1, 2)
 s.Range("A2").Value = DateSerial(2026, 1, 2) + TimeSerial(6, 30, 0)
 s.Range("A3").Value = TimeSerial(6, 30, 0): s.Range("A3").NumberFormat = "h:mm"
 s.Range("A4").Value = -1.5: s.Range("A4").NumberFormat = "h:mm"
 s.Range("A5").Value = 10
 s.Range("A6").Formula = "=DATE(2026,1,2)"
 s.Range("A7").Formula = "=YEAR(A1)"
 s.Range("A8").Formula = "=TEXT(0,""yyyy-mm-dd"")"
 s.Range("A9").Formula = "=DATEVALUE(""2026-01-02"")"
 s.Range("A10").Formula = "=A1-DATE(2026,1,1)"
 s.Range("A11").Formula = "=WEEKDAY(A1)"
 s.Range("A12").Value = 1: s.Range("A12").NumberFormat = "yyyy-mm-dd"
 s.Range("A13").Formula = "=DATE(1902,1,1)"
 s.Range("A14").Formula = "=A3-A2": s.Range("A14").NumberFormat = "h:mm"
 w.Saved = True
 story = "dates, 1900": Dates s
 Note "Date1904", Said(w.Date1904)
 story = "dates, set to 1904"
 PutsDates w, True
 Note "Saved", Said(w.Saved)
 Dates s
 s.Range("B1").Value = DateSerial(2026, 1, 2): Note "a date put now", Said(s.Range("B1").Value) & " | " & Said(s.Range("B1").Value2) & " | " & s.Range("B1").Text
 s.Range("B2").Value = "2026-01-02": Note "a date as text put now", Said(s.Range("B2").Value) & " | " & Said(s.Range("B2").Value2) & " | " & s.Range("B2").Text
 On Error Resume Next: s.Range("B3").Value = DateSerial(1903, 5, 6): If Err.Number <> 0 Then Note "putting a date before 1904", "error " & Err.Number & " " & Err.Description
 On Error GoTo 0
 Note "a date before 1904 put now", Said(s.Range("B3").Value) & " | " & Said(s.Range("B3").Value2) & " | " & s.Range("B3").Text
 Note "Evaluate DATE(2026,1,2)", Said(s.Evaluate("DATE(2026,1,2)"))
 Note "WorksheetFunction.Text", Said(Application.WorksheetFunction.Text(0, "yyyy-mm-dd"))
 Note "Application.Undo", Asked(Application, "Undo", VbMethod)
 Note "Date1904 after Undo", Said(w.Date1904)
 story = "dates, copied to a workbook that counts from 1900"
 Set other = Workbooks.Add
 w.Worksheets(1).Range("A1:A6").Copy other.Worksheets(1).Range("A1")
 For i = 1 To 6: Note "A" & i, Said(other.Worksheets(1).Cells(i, 1).Value2) & " | " & other.Worksheets(1).Cells(i, 1).Text: Next
 other.Worksheets(1).Range("C1").Formula = "='[" & w.Name & "]" & s.Name & "'!A1"
 Note "a link to A1", Said(other.Worksheets(1).Range("C1").Value2)
 other.Close False
 story = "dates, values of other kinds"
 PutsDates w, False
 Note "A1 again", Said(s.Range("A1").Value) & " | " & Said(s.Range("A1").Value2) & " | " & s.Range("A1").Text
 PutsDates w, 1
 PutsDates w, 0
 PutsDates w, "True"
 PutsDates w, "yes"
 PutsDates w, 2.5
 PutsDates w, False
 s.Protect: PutsDates w, True
 s.Unprotect: w.Protect Structure:=True: PutsDates w, False
 w.Unprotect
 w.Close False
End Sub
Private Sub AskRecent()
 Dim files As Object, own As String, before As Long, w As Workbook, i As Long, at As Long
 story = "recent files"
 Set files = Application.RecentFiles
 Note "TypeName", TypeName(files) & " of " & TypeName(files.Parent) & ", Creator " & files.Creator
 Note "Maximum", TypeName(files.Maximum) & ", Count " & TypeName(files.Count)
 before = files.Count
 own = ThisWorkbook.Path & Application.PathSeparator & "Recent.xlsx"
 Set w = Workbooks.Add: w.SaveAs own, 51, AddToMru:=False: w.Close False
 Note "saved without AddToMru", "changes Count by " & files.Count - before
 Note "Item(0)", Asked(files, "Item", VbGet, 0)
 Note "Item(Count + 1)", Asked(files, "Item", VbGet, files.Count + 1)
 Note "Item(text)", Asked(files, "Item", VbGet, "Recent.xlsx")
 Note "Add of no file", Asked(files, "Add", VbMethod, ThisWorkbook.Path & Application.PathSeparator & "Nothing here.xlsx")
 Note "Count after it", "changed by " & files.Count - before
 For i = files.Count To 1 Step -1
  If InStr(files.Item(i).Name, "Nothing here.xlsx") > 0 Then Note "it stands at", CStr(i): files.Item(i).Delete
 Next
 before = files.Count
 Note "Add", Asked(files, "Add", VbMethod, own)
 Note "Count after it", "changed by " & files.Count - before
 For i = 1 To files.Count
  If InStr(files.Item(i).Name, "Recent.xlsx") > 0 Then at = i
 Next
 Note "it stands at", CStr(at)
 If at > 0 Then
  Note "TypeName", TypeName(files(at)) & " of " & TypeName(files(at).Parent)
  Note "Name", Replace(files(at).Name, ThisWorkbook.Path, "<folder>")
  Note "Path", Replace(files(at).Path, ThisWorkbook.Path, "<folder>")
  Note "Index", Said(files(at).Index)
  Note "Add again", Asked(files, "Add", VbMethod, own) & ", Count changed by " & files.Count - before
  Note "Open", Asked(files(at), "Open", VbMethod)
  Note "the active workbook", ActiveWorkbook.Name
  If ActiveWorkbook.Name = "Recent.xlsx" Then ActiveWorkbook.Close False
  For i = files.Count To 1 Step -1
   If InStr(files.Item(i).Name, "Recent.xlsx") > 0 Then Note "Delete", Asked(files(i), "Delete", VbMethod)
  Next
  Note "Count at the end", "changed by " & files.Count - before
 End If
 Kill own
End Sub
Private Sub Watched(ByVal what As String)
 Dim i As Long, r As String, source As Variant
 For i = 0 To Application.Watches.Count - 1
  r = r & "; ": On Error Resume Next
  If IsObject(Application.Watches(i).Source) Then r = r & Application.Watches(i).Source.Address(External:=True) Else r = r & Said(Application.Watches(i).Source)
  If Err.Number <> 0 Then r = r & "error " & Err.Number: Err.Clear
  On Error GoTo 0
 Next
 Note what, Application.Watches.Count & r
End Sub
Private Function Added(ByVal source As Variant) As String
 On Error Resume Next
 If IsObject(source) Then Added = Said(Application.Watches.Add(source)) Else Added = Said(Application.Watches.Add((source)))
 If Err.Number <> 0 Then Added = "error " & Err.Number & " " & Err.Description
End Function
Private Function Watch(ByVal index As Variant) As String
 On Error Resume Next
 Watch = Said(Application.Watches.Item(index))
 If Err.Number <> 0 Then Watch = "error " & Err.Number & " " & Err.Description
End Function
Private Function Removed(ByVal index As Long) As String
 On Error Resume Next
 If index < 0 Then Application.Watches.Delete Else Application.Watches(index).Delete
 Removed = "fine"
 If Err.Number <> 0 Then Removed = "error " & Err.Number & " " & Err.Description
End Function
Private Sub AskWatches()
 Dim w As Workbook, other As Workbook, s As Worksheet, watches As Object
 story = "watches"
 Set watches = Application.Watches
 Note "TypeName", TypeName(watches) & " of " & TypeName(watches.Parent) & ", Count " & watches.Count
 If watches.Count > 0 Then Note "stopped", "somebody watches cells here": Exit Sub
 Set w = Workbooks.Add: w.Worksheets.Add: Set s = w.Worksheets(1)
 Note "Add a cell", Added(s.Range("B2")): Watched "then"
 Note "Add it again", Added(s.Range("B2")): Watched "then"
 Note "Add three cells", Added(s.Range("A1:A3")): Watched "then"
 Note "Add two areas", Added(s.Range("D1,F5")): Watched "then"
 Note "Add a text", Added("C1"): Watched "then"
 Note "Add a formula", Added("=C2"): Watched "then"
 Note "Add an address of another sheet", Added("=" & w.Worksheets(2).Name & "!$C$3"): Watched "then"
 Note "Add a number", Added(5): Watched "then"
 Note "Item(1)", Watch(1)
 Note "Item(k), k = 1 passed by reference", Watch(1)
 Note "Item(CLng(k))", Watch(CLng(1))
 Note "Item(0)", Watch(0)
 Note "Item(99)", Watch(99)
 Note "Item(a range)", Watch(s.Range("B2"))
 Note "Parent", TypeName(watches(1).Parent) & ", Creator " & watches(1).Creator
 s.Rows(1).Insert: Watched "a row inserted above"
 s.Range("B3").Cut s.Range("H9"): Watched "B3 cut to H9"
 s.Rows(2).Delete: Watched "row 2 deleted"
 w.Saved = True: Note "Delete one", Removed(1): Watched "then": Note "Saved", Said(w.Saved)
 Set other = Workbooks.Add
 Note "Add a cell of another workbook", Added(other.Worksheets(1).Range("A1")): Watched "then"
 w.Worksheets(1).Delete
 Watched "the sheet deleted"
 Note "Delete all", Removed(-1): Watched "then"
 Note "Delete all of none", Removed(-1)
 watches.Add other.Worksheets(1).Range("A1"): other.Close False: Watched "its workbook closed"
 w.Close False
 If watches.Count > 0 Then watches.Delete
End Sub
Private Sub Views(ByVal what As String, ByVal w As Workbook)
 Dim i As Long, r As String
 For i = 1 To w.CustomViews.Count
  r = r & "; " & w.CustomViews(i).Name & " " & w.CustomViews(i).PrintSettings & " " & w.CustomViews(i).RowColSettings
 Next
 Note what, w.CustomViews.Count & r
End Sub
' What a view may keep.
Private Sub Look(ByVal what As String, ByVal w As Workbook)
 Dim s As Worksheet, r As String
 r = "active " & w.ActiveSheet.Index & ", zoom " & ActiveWindow.Zoom & ", selection " & Selection.Address(False, False) & ", scrolled to " & ActiveWindow.ScrollRow & "/" & ActiveWindow.ScrollColumn
 r = r & ", gridlines " & ActiveWindow.DisplayGridlines & ", headings " & ActiveWindow.DisplayHeadings & ", formulas " & ActiveWindow.DisplayFormulas & ", view " & ActiveWindow.View & ", frozen " & ActiveWindow.FreezePanes
 r = r & ", tabs " & ActiveWindow.DisplayWorkbookTabs & ", formula bar " & Application.DisplayFormulaBar
 For Each s In w.Worksheets
  r = r & " | " & s.Index & ": visible " & s.Visible & ", row 3 " & s.Rows(3).Hidden & ", row 5 " & s.Rows(5).Hidden & ", column D " & s.Columns(4).Hidden & ", height 2 " & s.Rows(2).RowHeight
  r = r & ", filter " & s.AutoFilterMode & " " & s.FilterMode & ", area " & s.PageSetup.PrintArea & ", landscape " & (s.PageSetup.Orientation = 2) & ", header " & s.PageSetup.CenterHeader & ", titles " & s.PageSetup.PrintTitleRows
 Next
 Note what, r
End Sub
Private Sub AskViews()
 Dim w As Workbook, s As Worksheet, t As Worksheet, i As Long
 story = "custom views"
 Set w = Workbooks.Add
 Do While w.Worksheets.Count < 2: w.Worksheets.Add: Loop
 Set s = w.Worksheets(1): Set t = w.Worksheets(2): s.Activate
 For i = 1 To 20: s.Cells(i, 1).Value = i: s.Cells(i, 2).Value = "r" & i Mod 3: Next
 s.Range("A1:B1").Value = Array("Number", "Kind")
 Note "TypeName", TypeName(w.CustomViews) & " of " & TypeName(w.CustomViews.Parent) & ", Count " & w.CustomViews.Count
 Look "plain", w
 Note "Add", Asked(w.CustomViews, "Add", VbMethod, "Plain", True, True): Views "then", w
 s.Rows(3).Hidden = True: s.Columns(4).Hidden = True: s.Rows(2).RowHeight = 30: s.Range("A1:B20").AutoFilter 2, "r1"
 ActiveWindow.Zoom = 80: ActiveWindow.DisplayGridlines = False: ActiveWindow.DisplayHeadings = False
 s.Range("B7").Select: ActiveWindow.ScrollRow = 4
 s.PageSetup.PrintArea = "$A$1:$B$9": s.PageSetup.Orientation = 2: s.PageSetup.CenterHeader = "Head": s.PageSetup.PrintTitleRows = "$1:$1"
 t.Rows(5).Hidden = True: t.PageSetup.CenterHeader = "Second"
 Look "changed", w
 Note "Add", Asked(w.CustomViews, "Add", VbMethod, "Changed", True, True): Views "then", w
 Note "Add without settings", Asked(w.CustomViews, "Add", VbMethod, "Bare", False, False): Views "then", w
 Note "Add with a name alone", Asked(w.CustomViews, "Add", VbMethod, "alone"): Views "then", w
 Note "Add a name that is there", Asked(w.CustomViews, "Add", VbMethod, "PLAIN", False, True): Views "then", w
 Note "Add a wrong name", Asked(w.CustomViews, "Add", VbMethod, "", True, True): Views "then", w
 Note "Add a long name", Asked(w.CustomViews, "Add", VbMethod, String(300, "x"), True, True): Note "Count", CStr(w.CustomViews.Count)
 Note "Item by name", Asked(w.CustomViews, "Item", VbMethod, "changed")
 Note "Item(1)", Asked(w.CustomViews, "Item", VbMethod, 1)
 Note "Item of none", Asked(w.CustomViews, "Item", VbMethod, "nobody")
 Note "Item(99)", Asked(w.CustomViews, "Item", VbMethod, 99)
 For i = 1 To w.Names.Count
  If Not w.Names(i).Name Like "*_FilterDatabase" Then Note "a name", w.Names(i).Name & " " & w.Names(i).Visible & " " & w.Names(i).RefersTo
 Next
 w.Saved = True
 t.Activate
 Note "Show Plain", Asked(w.CustomViews("Plain"), "Show", VbMethod): Look "then", w
 Note "Saved", Said(w.Saved)
 Note "Show Changed", Asked(w.CustomViews("Changed"), "Show", VbMethod): Look "then", w
 Note "Show alone", Asked(w.CustomViews("alone"), "Show", VbMethod): Look "then", w
 s.AutoFilterMode = False: s.Rows.Hidden = False: s.Columns.Hidden = False: s.PageSetup.CenterHeader = "": ActiveWindow.Zoom = 100
 Look "undone by hand", w
 Note "Show Bare", Asked(w.CustomViews("Bare"), "Show", VbMethod): Look "then", w
 t.Visible = 0: Note "Show Changed with a hidden sheet", Asked(w.CustomViews("Changed"), "Show", VbMethod): Look "then", w
 s.Protect: Note "Show Changed on a protected sheet", Asked(w.CustomViews("Changed"), "Show", VbMethod): Look "then", w
 s.Unprotect
 s.Rows(2).Insert: Note "Show Changed after a row inserted", Asked(w.CustomViews("Changed"), "Show", VbMethod): Look "then", w
 w.SaveAs ThisWorkbook.Path & Application.PathSeparator & "Views.xlsx", 51: w.Close False
 Set w = Workbooks.Open(ThisWorkbook.Path & Application.PathSeparator & "Views.xlsx")
 Views "after opening again", w
 Note "Delete", Asked(w.CustomViews(1), "Delete", VbMethod): Views "then", w
 w.Worksheets(1).AutoFilterMode = False
 w.Worksheets(1).ListObjects.Add 1, w.Worksheets(1).Range("A1:B9"), , 1
 Note "Add with a table", Asked(w.CustomViews, "Add", VbMethod, "Table", True, True): Views "then", w
 Note "Show with a table", Asked(w.CustomViews(1), "Show", VbMethod)
 w.Close False: Kill ThisWorkbook.Path & Application.PathSeparator & "Views.xlsx"
End Sub
Private Sub Part(ByVal which As Long)
 On Error GoTo Failed
 Select Case which
 Case 1: AskDates
 Case 2: AskRecent
 Case 3: AskWatches
 Case 4: AskViews
 End Select
 Exit Sub
Failed:
 Note "stopped", "error " & Err.Number & " " & Err.Description
End Sub
Public Sub AskSmallAreas()
 Dim i As Long
 Open ThisWorkbook.Path & Application.PathSeparator & "small-area-questions.tsv" For Output As #8
 Application.DisplayAlerts = False
 For i = 1 To 4: Part i: Next
 Application.DisplayAlerts = True
 Close #8
End Sub
