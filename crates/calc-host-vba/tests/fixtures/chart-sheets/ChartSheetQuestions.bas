Attribute VB_Name = "ChartSheetQuestions"
Option Explicit
' What a chart sheet answers as a sheet: its page setup, its protection and its copies, and what a chart on a worksheet answers to
' the same members (dc-3zb90). Save a new macro workbook in a folder of its own, import this module and run AskChartSheets. The
' answers go to chart-sheet-questions.tsv beside the workbook, with two PDF files. Nothing is printed, and no dialog should open.
Private Const READS As String = "Orientation PaperSize Zoom FitToPagesWide FitToPagesTall LeftMargin RightMargin TopMargin BottomMargin HeaderMargin FooterMargin CenterHorizontally CenterVertically PrintGridlines PrintHeadings BlackAndWhite Draft Order FirstPageNumber PrintComments PrintErrors PrintArea PrintTitleRows PrintTitleColumns LeftHeader CenterHeader RightHeader LeftFooter CenterFooter RightFooter OddAndEvenPagesHeaderFooter DifferentFirstPageHeaderFooter ScaleWithDocHeaderFooter AlignMarginsHeaderFooter"

Private Sub Note(ByVal what As String, ByVal answer As Variant)
 Dim r As String
 If Err.Number <> 0 Then
  r = "error " & Err.Number: Err.Clear
 Else
  r = TypeName(answer) & " " & CStr(answer)
 End If
 Print #8, what & vbTab & r
End Sub

Private Sub ReadSetup(ByVal tag As String, ByVal c As Chart)
 Dim p As PageSetup, name As Variant, r As Variant
 On Error Resume Next
 Set p = c.PageSetup
 Note tag & " PageSetup", TypeName(p)
 If p Is Nothing Then Exit Sub
 r = "": r = TypeName(p.Parent): Note tag & " Parent", r
 r = "": r = p.Creator: Note tag & " Creator", r
 r = "": r = p.Pages.Count: Note tag & " Pages.Count", r
 For Each name In Split(READS)
  r = "": r = CallByName(p, CStr(name), VbGet): Note tag & " " & name, r
 Next name
End Sub

Private Sub PutSetup(ByVal tag As String, ByVal p As PageSetup, ByVal name As String, ByVal value As Variant)
 Dim r As Variant
 On Error Resume Next
 CallByName p, name, VbLet, value
 Note tag & " " & name & " = " & CStr(value), "done"
 r = "": r = CallByName(p, name, VbGet): Note tag & " " & name & " reads", r
End Sub

Private Sub PutAll(ByVal tag As String, ByVal c As Chart)
 Dim p As PageSetup
 On Error Resume Next
 Set p = c.PageSetup
 If p Is Nothing Then Err.Clear: Exit Sub
 On Error GoTo 0
 PutSetup tag, p, "Orientation", 1
 PutSetup tag, p, "Orientation", 2
 PutSetup tag, p, "PaperSize", 9
 PutSetup tag, p, "LeftMargin", 36
 PutSetup tag, p, "HeaderMargin", 18
 PutSetup tag, p, "CenterHeader", "&A"
 PutSetup tag, p, "RightFooter", "Page &P of &N"
 PutSetup tag, p, "BlackAndWhite", True
 PutSetup tag, p, "BlackAndWhite", False
 PutSetup tag, p, "Draft", True
 PutSetup tag, p, "Draft", False
 PutSetup tag, p, "FirstPageNumber", 5
 PutSetup tag, p, "Zoom", 50
 PutSetup tag, p, "Zoom", False
 PutSetup tag, p, "FitToPagesWide", 2
 PutSetup tag, p, "CenterHorizontally", True
 PutSetup tag, p, "PrintGridlines", True
 PutSetup tag, p, "PrintHeadings", True
 PutSetup tag, p, "Order", 2
 PutSetup tag, p, "PrintComments", 1
 PutSetup tag, p, "PrintErrors", 1
 PutSetup tag, p, "PrintArea", "A1:B2"
 PutSetup tag, p, "PrintTitleRows", "$1:$1"
End Sub

Private Function Flags(ByVal c As Chart) As String
 Flags = c.ProtectContents & " " & c.ProtectDrawingObjects & " " & c.ProtectionMode
End Function

' What a macro may still change in a chart sheet that is protected in some way.
Private Sub TryChanges(ByVal tag As String, ByVal c As Chart)
 Dim r As Variant, was As String
 On Error Resume Next
 r = "": r = Flags(c): Note tag & " flags", r
 c.HasTitle = True: Note tag & " HasTitle", "done"
 c.ChartTitle.Text = "Title": Note tag & " ChartTitle.Text", "done"
 c.ChartType = xlLine: Note tag & " ChartType", "done"
 c.ChartType = xlColumnClustered: Note tag & " ChartType back", "done"
 c.SeriesCollection(1).Name = "Named": Note tag & " Series.Name", "done"
 c.SeriesCollection(1).Format.Fill.ForeColor.RGB = 255: Note tag & " Series fill", "done"
 c.ChartArea.Interior.Color = 65535: Note tag & " ChartArea.Interior.Color", "done"
 c.HasLegend = False: Note tag & " HasLegend", "done"
 c.Axes(xlValue).MaximumScale = 50: Note tag & " MaximumScale", "done"
 c.SetSourceData ThisWorkbook.Worksheets(1).Range("A1:B4"): Note tag & " SetSourceData", "done"
 c.Shapes.AddTextbox 1, 10, 10, 50, 20: Note tag & " Shapes.AddTextbox", "done"
 c.PageSetup.Orientation = 1: Note tag & " PageSetup.Orientation", "done"
 c.PageSetup.Orientation = 2: Err.Clear
 was = c.Name
 c.Name = "Renamed": Note tag & " Name", "done"
 c.Name = was: Err.Clear
 c.Tab.Color = 255: Note tag & " Tab.Color", "done"
 r = "": r = c.HasTitle & " " & c.HasLegend: Note tag & " reads", r
End Sub

Private Sub AskProtection(ByVal c As Chart)
 Dim r As Variant
 On Error Resume Next
 c.Protect: Note "Protect", "done"
 TryChanges "protected", c
 c.Protect "again": Note "Protect once more with a password", "done"
 r = "": r = Flags(c): Note "protected once more", r
 c.Unprotect "wrong": Note "Unprotect with a password it does not have", "done"
 r = "": r = Flags(c): Note "unprotected", r
 c.Unprotect: Note "Unprotect once more", "done"
 c.Protect "secret", True, True: Note "Protect with a password", "done"
 c.Unprotect "Secret": Note "Unprotect with another password", "done"
 r = "": r = Flags(c): Note "still protected", r
 c.Unprotect "secret": Note "Unprotect with its password", "done"
 r = "": r = Flags(c): Note "unprotected again", r
 c.Protect Password:="", UserInterfaceOnly:=True: Note "Protect UserInterfaceOnly", "done"
 TryChanges "interface only", c
 c.Unprotect
 c.Protect DrawingObjects:=True, Contents:=False: Note "Protect DrawingObjects alone", "done"
 TryChanges "objects only", c
 c.Unprotect
 c.Protect DrawingObjects:=False, Contents:=True: Note "Protect Contents alone", "done"
 TryChanges "contents only", c
 c.Unprotect
 c.Protect DrawingObjects:=False, Contents:=False: Note "Protect nothing", "done"
 r = "": r = Flags(c): Note "nothing protected", r
 c.Unprotect: Err.Clear
End Sub

Private Function Sheets_() As String
 Dim s As Object
 For Each s In ThisWorkbook.Sheets
  Sheets_ = Sheets_ & s.Name & ","
 Next s
 Sheets_ = Sheets_ & " active " & ThisWorkbook.ActiveSheet.Name
End Function

' What a macro may still change in the shapes, the button, the notes and the chart of a worksheet that is protected in some way.
Private Sub TryObjects(ByVal tag As String, ByVal s As Worksheet)
 Dim p As Shape, b As Shape, e As Chart, r As Variant, n As Shape
 On Error Resume Next
 Set p = s.Shapes("Box"): Set b = s.Shapes("Press"): Set e = s.ChartObjects(1).Chart
 r = "": r = s.ProtectContents & " " & s.ProtectDrawingObjects: Note tag & " flags", r
 p.Left = 300: Note tag & " Shape.Left", "done"
 p.Name = "Other": Note tag & " Shape.Name", "done"
 p.Name = "Box": Err.Clear
 p.Visible = False: Note tag & " Shape.Visible", "done"
 p.Visible = True: Err.Clear
 p.Fill.ForeColor.RGB = 255: Note tag & " Shape.Fill.ForeColor.RGB", "done"
 p.Line.Weight = 2: Note tag & " Shape.Line.Weight", "done"
 p.TextFrame2.TextRange.Text = "New": Note tag & " TextFrame2.TextRange.Text", "done"
 p.TextFrame.Characters.Text = "Newer": Note tag & " TextFrame.Characters.Text", "done"
 p.OnAction = "Nothing": Note tag & " Shape.OnAction", "done"
 p.Placement = 3: Note tag & " Shape.Placement", "done"
 p.ZOrder 0: Note tag & " Shape.ZOrder", "done"
 p.Locked = False: Note tag & " Shape.Locked = False", "done"
 p.Left = 310: Note tag & " Shape.Left once unlocked", "done"
 p.Locked = True: Note tag & " Shape.Locked = True", "done"
 b.OLEFormat.Object.Caption = "Go": Note tag & " Button.Caption", "done"
 b.ControlFormat.Enabled = False: Note tag & " ControlFormat.Enabled", "done"
 s.CheckBoxes(1).Value = 1: Note tag & " CheckBox.Value", "done"
 r = "": r = s.Range("D9").Value: Note tag & " its linked cell", r
 s.CheckBoxes(1).Value = -4146: Err.Clear
 e.HasTitle = True: Note tag & " Chart.HasTitle", "done"
 e.ChartTitle.Text = tag: Note tag & " ChartTitle.Text", "done"
 e.ChartType = 4: Note tag & " ChartType", "done"
 e.SeriesCollection(1).Interior.Color = 255: Note tag & " Series.Interior.Color", "done"
 s.ChartObjects(1).Width = 250: Note tag & " ChartObject.Width", "done"
 s.ChartObjects(1).Visible = True: Note tag & " ChartObject.Visible as it is", "done"
 Set n = Nothing: Set n = s.Shapes.AddShape(1, 5, 300, 20, 20): Note tag & " Shapes.AddShape", TypeName(n)
 If Not n Is Nothing Then n.Delete
 Err.Clear
 s.Buttons.Add 5, 330, 40, 20: Note tag & " Buttons.Add", "done"
 ' Excel was seen to end when a chart is added while the objects alone are protected.
 If tag <> "objects only" Then s.ChartObjects.Add 5, 360, 100, 60: Note tag & " ChartObjects.Add", "done"
 s.Range("F1").AddComment "Note": Note tag & " AddComment", "done"
 s.Range("F1").Comment.Text "Other": Note tag & " Comment.Text", "done"
 s.Range("F1").Comment.Delete: Err.Clear
 p.Duplicate: Note tag & " Shape.Duplicate", "done"
 s.Shapes("Gone").Delete: Note tag & " Shape.Delete", "done"
 r = "": r = s.Shapes.Count: Note tag & " Shapes.Count", r
End Sub

Private Sub AskObjects(ByVal s As Worksheet)
 Dim i As Long, r As Variant
 On Error Resume Next
 s.Shapes.AddShape(1, 10, 300, 60, 30).Name = "Box"
 s.Buttons.Add(80, 300, 60, 30).Name = "Press"
 s.CheckBoxes.Add(150, 300, 60, 30).LinkedCell = "D9"
 For i = 1 To 5
  s.Unprotect: Err.Clear
  s.Range("F1").Comment.Delete: Err.Clear
  s.Shapes.AddShape(1, 10, 400, 60, 30).Name = "Gone": Err.Clear
  Select Case i
  Case 1: s.Protect: r = "all"
  Case 2: s.Protect UserInterfaceOnly:=True: r = "a person only"
  Case 3: s.Protect DrawingObjects:=False, Contents:=True: r = "cells only"
  Case 4: s.Protect DrawingObjects:=True, Contents:=False: r = "objects only"
  Case 5: r = "nothing"
  End Select
  Err.Clear
  TryObjects CStr(r), s
 Next i
End Sub

Public Sub AskChartSheets()
 Dim s As Worksheet, c As Chart, e As Chart, r As Variant, books As Long, folder As String, k As Chart
 folder = ThisWorkbook.Path & Application.PathSeparator
 Open folder & "chart-sheet-questions.tsv" For Output As #8
 Set s = ThisWorkbook.Worksheets(1)
 s.Range("A1").Value = "Name": s.Range("B1").Value = "Amount"
 s.Range("A2").Value = "a": s.Range("A3").Value = "b": s.Range("A4").Value = "c"
 s.Range("B2").Value = 10: s.Range("B3").Value = 20: s.Range("B4").Value = 30
 Set e = s.ChartObjects.Add(100, 100, 300, 200).Chart
 e.SetSourceData s.Range("A1:B4")
 Set c = ThisWorkbook.Charts.Add(After:=s)
 c.SetSourceData s.Range("A1:B4")
 c.Name = "Sheet of a chart"
 On Error Resume Next
 ReadSetup "sheet", c
 ReadSetup "embedded", e
 c.ExportAsFixedFormat 0, folder & "chart-sheet.pdf": Note "ExportAsFixedFormat", "done"
 PutAll "sheet", c
 PutAll "embedded", e
 c.PageSetup.Orientation = 1: Err.Clear
 c.ExportAsFixedFormat 0, folder & "chart-sheet-portrait.pdf": Note "ExportAsFixedFormat portrait", "done"
 c.PageSetup.Orientation = 2: Err.Clear
 AskProtection c
 e.Protect: Note "embedded Protect", "done"
 r = "": r = e.ProtectContents: Note "embedded ProtectContents", r
 e.Unprotect: Note "embedded Unprotect", "done"
 s.Protect: e.HasTitle = True: Note "embedded, on a protected worksheet: HasTitle", "done"
 s.Unprotect: Err.Clear
 e.Copy: Note "embedded Copy", "done"
 c.Copy After:=c: Note "Copy After", "done"
 r = "": r = Sheets_(): Note "sheets", r
 c.Copy Before:=s: Note "Copy Before", "done"
 r = "": r = Sheets_(): Note "sheets again", r
 Set k = ThisWorkbook.ActiveChart
 r = "": r = k.SeriesCollection(1).Formula: Note "series of the copy", r
 r = "": r = k.PageSetup.CenterHeader & " " & k.PageSetup.PaperSize: Note "page setup of the copy", r
 books = Workbooks.Count
 c.Copy: Note "Copy to a new workbook", "done"
 r = "": r = Workbooks.Count - books & " " & ActiveWorkbook.Sheets.Count & " " & ActiveSheet.Name: Note "new workbook", r
 If Workbooks.Count > books Then ActiveWorkbook.Close False
 Err.Clear
 r = "": r = e.PageSetup.Orientation: Note "embedded once more", r
 Set s = ThisWorkbook.Worksheets.Add
 s.Range("A1").Value = 1: s.Range("A2").Value = 2
 s.ChartObjects.Add(200, 100, 200, 150).Chart.SetSourceData s.Range("A1:A2")
 AskObjects s
 Close #8
End Sub
