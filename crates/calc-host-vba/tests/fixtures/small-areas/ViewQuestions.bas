Attribute VB_Name = "ViewQuestions"
Option Explicit
' Which sheet, zoom, selection and print settings Workbook.CustomViews bring back. Save a new macro workbook in a folder of its own,
' import this module and run AskViewsAgain. The answers go to view-questions.tsv beside the workbook. It leaves KeptViews.xlsx
' beside it, a workbook with nothing in it but numbers and four custom views, and closes everything else that it makes.
Private story As String
Private Sub Note(ByVal what As String, ByVal answer As String)
 Print #8, story & vbTab & what & vbTab & Replace(Replace(answer, vbLf, "\n"), vbCr, "\r")
End Sub
Private Function Sheets3(ByVal w As Workbook) As String
 Dim i As Long, r As String
 For i = 1 To w.Sheets.Count: r = r & " " & w.Sheets(i).Name & "=" & w.Sheets(i).Visible: Next
 Sheets3 = Mid$(r, 2)
End Function
' The active sheet, and then each visible sheet as its window shows it. The active sheet is put back.
Private Sub Look(ByVal what As String, ByVal w As Workbook)
 Dim s As Worksheet, was As Object, r As String
 Set was = w.ActiveSheet
 Note what, "active " & was.Name & ", " & Sheets3(w) & ", tabs " & ActiveWindow.DisplayWorkbookTabs & ", formula bar " & Application.DisplayFormulaBar
 For Each s In w.Worksheets
  If s.Visible = -1 Then
   s.Activate
   r = "zoom " & ActiveWindow.Zoom & ", selection " & Selection.Address(False, False) & " " & ActiveCell.Address(False, False) & ", scrolled " & ActiveWindow.ScrollRow & "/" & ActiveWindow.ScrollColumn
   r = r & ", gridlines " & ActiveWindow.DisplayGridlines & ", headings " & ActiveWindow.DisplayHeadings & ", formulas " & ActiveWindow.DisplayFormulas & ", zeros " & ActiveWindow.DisplayZeros & ", outline " & ActiveWindow.DisplayOutline & ", view " & ActiveWindow.View
   r = r & ", frozen " & ActiveWindow.FreezePanes & " " & ActiveWindow.SplitRow & "/" & ActiveWindow.SplitColumn
   Note what & ", " & s.Name, r
  End If
  r = "rows 3 5 9 hidden " & s.Rows(3).Hidden & " " & s.Rows(5).Hidden & " " & s.Rows(9).Hidden & ", column D " & s.Columns(4).Hidden & ", row 2 " & s.Rows(2).RowHeight & ", column B " & s.Columns(2).ColumnWidth & ", filter " & s.AutoFilterMode & " " & s.FilterMode
  With s.PageSetup
   r = r & ", area " & .PrintArea & ", titles " & .PrintTitleRows & ", header " & .CenterHeader & ", orientation " & .Orientation & ", left " & .LeftMargin & ", zoom " & .Zoom & ", wide " & .FitToPagesWide & ", gridlines " & .PrintGridlines & ", breaks " & s.HPageBreaks.Count & "/" & s.VPageBreaks.Count
  End With
  Note what & ", " & s.Name & " itself", r
 Next
 was.Activate
End Sub
Private Sub Shows(ByVal what As String, ByVal w As Workbook, ByVal view As String)
 On Error Resume Next
 Err.Clear
 w.CustomViews(view).Show
 If Err.Number <> 0 Then Note what, "error " & Err.Number & " " & Err.Description: Err.Clear Else Note what, "shown"
 On Error GoTo 0
 Look what, w
End Sub
Private Sub AddsView(ByVal w As Workbook, ByVal name As String, ByVal prints As Boolean, ByVal rows As Boolean)
 On Error Resume Next
 Err.Clear
 w.CustomViews.Add name, prints, rows
 If Err.Number <> 0 Then Note "Add " & name, "error " & Err.Number & " " & Err.Description: Err.Clear Else Note "Add " & name, "added"
End Sub
Private Function NewBook() As Workbook
 Dim w As Workbook, s As Worksheet, i As Long
 Set w = Workbooks.Add
 Do While w.Worksheets.Count < 3: w.Worksheets.Add After:=w.Worksheets(w.Worksheets.Count): Loop
 For i = 1 To 3: w.Worksheets(i).Name = Array("One", "Two", "Three")(i - 1): Next
 For Each s In w.Worksheets
  For i = 1 To 20: s.Cells(i, 1).Value = i: s.Cells(i, 2).Value = "r" & i Mod 3: Next
 Next
 Set NewBook = w
End Function
Private Sub Plain(ByVal w As Workbook)
 Dim s As Worksheet
 For Each s In w.Worksheets
  s.Visible = -1: s.Activate
  ActiveWindow.FreezePanes = False: ActiveWindow.View = 1: ActiveWindow.Zoom = 100: ActiveWindow.DisplayGridlines = True: ActiveWindow.DisplayHeadings = True
  ActiveWindow.DisplayFormulas = False: ActiveWindow.DisplayZeros = True: ActiveWindow.DisplayOutline = True
  ActiveWindow.ScrollRow = 1: ActiveWindow.ScrollColumn = 1: s.Range("A1").Select
  s.AutoFilterMode = False: s.Rows.Hidden = False: s.Columns.Hidden = False
  s.ResetAllPageBreaks
  With s.PageSetup
   .PrintArea = "": .PrintTitleRows = "": .CenterHeader = "": .Orientation = 1: .Zoom = 100: .PrintGridlines = False: .LeftMargin = 50
  End With
 Next
 ActiveWindow.DisplayWorkbookTabs = True: Application.DisplayFormulaBar = True
End Sub
Private Sub Dressed(ByVal w As Workbook)
 With w.Worksheets("One")
  .Activate: ActiveWindow.Zoom = 120: .Range("C3:D6").Select: .Range("D4").Activate
  .Rows(3).Hidden = True: .Columns(4).Hidden = True: .Rows(2).RowHeight = 30: .Columns(2).ColumnWidth = 20
  .PageSetup.PrintArea = "$A$1:$B$9": .PageSetup.PrintTitleRows = "$1:$1": .PageSetup.CenterHeader = "Head": .PageSetup.Orientation = 2
  .PageSetup.LeftMargin = 72: .PageSetup.PrintGridlines = True: .PageSetup.Zoom = False: .PageSetup.FitToPagesWide = 2
 End With
 With w.Worksheets("Two")
  .Activate: ActiveWindow.Zoom = 80: ActiveWindow.DisplayGridlines = False: ActiveWindow.DisplayHeadings = False: ActiveWindow.DisplayZeros = False
  .Range("B7").Select: ActiveWindow.ScrollRow = 4: ActiveWindow.ScrollColumn = 2
  .Rows(9).Hidden = True: .Range("A1:B20").AutoFilter 2, "r1"
  .HPageBreaks.Add .Range("A11")
 End With
 With w.Worksheets("Three")
  .Activate: ActiveWindow.SplitRow = 2: ActiveWindow.SplitColumn = 1: ActiveWindow.FreezePanes = True: ActiveWindow.ScrollRow = 8: ActiveWindow.DisplayFormulas = True: ActiveWindow.DisplayOutline = False
 End With
 ActiveWindow.DisplayWorkbookTabs = False: Application.DisplayFormulaBar = False
End Sub
Private Sub Ask()
 Dim w As Workbook, i As Long
 story = "views"
 Set w = NewBook(): Plain w
 w.Worksheets("One").Activate: AddsView w, "Plain", True, True
 Look "plain", w
 Dressed w
 w.Worksheets("Two").Activate: Look "dressed", w
 AddsView w, "Dressed", True, True: AddsView w, "Rows only", False, True: AddsView w, "Print only", True, False
 w.Worksheets("Three").Activate
 Shows "Plain from Three", w, "Plain"
 w.Worksheets("Three").Activate
 Shows "Dressed from Three", w, "Dressed"
 Plain w: w.Worksheets("One").Activate
 Shows "Rows only from plain", w, "Rows only"
 Plain w: w.Worksheets("One").Activate
 Shows "Print only from plain", w, "Print only"
 story = "views, file"
 w.CustomViews("Dressed").Show
 w.SaveAs ThisWorkbook.Path & Application.PathSeparator & "KeptViews.xlsx", 51: w.Close False
 Set w = Workbooks.Open(ThisWorkbook.Path & Application.PathSeparator & "KeptViews.xlsx")
 For i = 1 To w.CustomViews.Count: Note "view " & i, w.CustomViews(i).Name & " " & w.CustomViews(i).PrintSettings & " " & w.CustomViews(i).RowColSettings: Next
 Plain w: w.Worksheets("One").Activate
 Shows "Dressed after opening", w, "Dressed"
 w.Close False
 story = "views, sheets"
 Set w = NewBook(): Plain w
 w.Worksheets("Three").Visible = 0: w.Worksheets("Two").Activate: ActiveWindow.Zoom = 80: AddsView w, "Hidden", True, True
 w.Worksheets("Three").Visible = -1: w.Worksheets("One").Visible = 0: w.Worksheets("Three").Activate
 Shows "a hidden sheet", w, "Hidden"
 w.Worksheets("Three").Visible = 2: w.Worksheets("One").Activate
 Shows "a very hidden sheet", w, "Hidden"
 w.Worksheets("Three").Visible = -1: w.Worksheets("Two").Move Before:=w.Worksheets(1): w.Worksheets("Three").Activate
 Shows "sheets moved", w, "Hidden"
 w.Worksheets.Add(After:=w.Worksheets(3)).Name = "Four": w.Worksheets("Four").Rows(3).Hidden = True: w.Worksheets("Four").Range("B2").Select
 Shows "a sheet that came later", w, "Hidden"
 w.Worksheets("Two").Delete
 Shows "its active sheet deleted", w, "Hidden"
 w.Close False
 story = "views, protection"
 Set w = NewBook(): Plain w: w.Worksheets("One").Activate: AddsView w, "Plain", True, True
 Dressed w: w.Worksheets("One").Protect: w.Worksheets("Two").Protect: w.Worksheets("Three").Activate
 Shows "Plain on protected sheets", w, "Plain"
 AddsView w, "on protected sheets", True, True
 w.Worksheets("One").Unprotect: w.Worksheets("Two").Unprotect: w.Protect Structure:=True
 AddsView w, "with the structure protected", True, True
 Shows "Plain with the structure protected", w, "Plain"
 w.Unprotect: w.Close False
End Sub
Private Sub Part()
 On Error GoTo Failed
 Ask
 Exit Sub
Failed:
 Note "stopped", "error " & Err.Number & " " & Err.Description
End Sub
Public Sub AskViewsAgain()
 Open ThisWorkbook.Path & Application.PathSeparator & "view-questions.tsv" For Output As #8
 Application.DisplayAlerts = False
 Part
 Application.DisplayAlerts = True: Application.DisplayFormulaBar = True
 Close #8
End Sub
