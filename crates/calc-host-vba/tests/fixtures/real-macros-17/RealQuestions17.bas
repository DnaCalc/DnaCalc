Attribute VB_Name = "RealQuestions17"
Option Explicit
' What set 16 left open: links over cells that hold something, Replace, filters, borders and rules on a protected sheet with what
' it allows, a cell variable after Cut, table styles, page breaks, and filters beside a table (dc-3zb90).
' Run AskReal17 in a new macro-enabled workbook that is saved in a folder; the answers go to real-macros-17.tsv beside it.
' Nothing is printed, no window needs an answer, no ActiveX. The workbook can be thrown away afterwards.
Private s As Worksheet

Private Sub Say(ByVal label As String, ByVal answer As String)
    Print #9, label & vbTab & Replace(Replace(answer, vbCr, " "), vbLf, " ")
End Sub

Private Function Caught() As String
    If Err.Number = 0 Then Caught = "done" Else Caught = "error " & Err.Number & " " & Err.Description
    Err.Clear
End Function

Private Sub Fresh()
    If Not s Is Nothing Then s.Unprotect: s.Delete
    Set s = ThisWorkbook.Worksheets.Add(After:=ThisWorkbook.Worksheets(1))
    s.Range("A1:B1").Value = "h": s.Range("A2:B4").Value = 5: s.Range("A3").Value = 2
    s.Range("D1:F6").Value = "text": s.Range("E4:F5").Locked = False
End Sub

Private Function Shown(ByVal address As String) As String
    Dim one As Range
    For Each one In s.Range(address).Cells: Shown = Shown & CStr(one.Formula) & ",": Next one
End Function

Private Sub Linked()
    Dim one As Variant, c As Range, k As Long
    On Error Resume Next
    Call Fresh: Err.Clear
    For Each one In Array("", "words", 7, 2.5, True, "=1+1", "=""a""&""b""", "'12", "#N/A", #1/2/2020#)
        k = k + 1: Set c = s.Cells(k, 8)
        If one <> "" Then c.Value = one
        Err.Clear
        s.Hyperlinks.Add c, "http://example.com/a", "", "tip", "link": Say "link over " & one, Caught() & " " & c.Formula & " " & TypeName(c.Value) & " " & c.Hyperlinks(1).TextToDisplay
        Err.Clear
        c.Hyperlinks(1).TextToDisplay = "other": Say "TextToDisplay over " & one, Caught() & " " & c.Formula & " " & TypeName(c.Value)
        c.Hyperlinks(1).TextToDisplay = "12": Say "TextToDisplay a number over " & one, Caught() & " " & c.Formula & " " & TypeName(c.Value)
    Next one
    s.Range("J1").Value = 7: Err.Clear
    s.Hyperlinks.Add s.Range("J1"), "http://example.com/a": Say "link without a text over 7", Caught() & " " & s.Range("J1").Formula
    s.Hyperlinks.Add s.Range("J2"), "http://example.com/a", "x!A1": Say "link without a text over nothing", Caught() & " " & s.Range("J2").Formula
    s.Range("K1:K3").Value = 7: Err.Clear
    s.Hyperlinks.Add s.Range("K1:K3"), "http://example.com/a", "", "", "link": Say "link over three cells", Caught() & " " & Shown("K1:K3")
End Sub

Private Sub Protected(ByVal how As Long)
    Dim name As String, c As Range
    On Error Resume Next
    name = Array("plain", "macros free", "formats allowed", "filters allowed", "objects free")(how) & ", "
    Fresh
    s.Range("E2,E4").FormatConditions.Add xlExpression, , "=1=1"
    s.Range("E2").AddComment "note": s.Range("E4").AddComment "note": s.Range("E4").Comment.Shape.Locked = False
    s.Range("H1:I1").Value = "k": s.Range("H2").Value = ">2"
    s.Range("H1").Value = "h"
    s.Range("A1:B4").Name = "Listed"
    s.Shapes.AddShape(1, 300, 10, 40, 20).Name = "Fixed"
    s.Shapes.AddShape(1, 300, 50, 40, 20).Name = "Free": s.Shapes("Free").Locked = False
    s.Shapes.AddShape(1, 300, 90, 40, 20).Name = "Words": s.Shapes("Words").DrawingObject.LockedText = False
    s.ChartObjects.Add(400, 100, 100, 80).Name = "Chart": s.ChartObjects(1).Locked = False
    s.Rows("11:12").Group
    Select Case how
    Case 0: s.Protect
    Case 1: s.Protect UserInterfaceOnly:=True
    Case 2: s.Protect AllowFormattingCells:=True, AllowInsertingHyperlinks:=True
    Case 3: s.Protect AllowFiltering:=True, AllowFormattingRows:=True
    Case 4: s.Protect DrawingObjects:=False
    End Select
    Err.Clear
    s.Range("E2").Replace "text", "new": Say name & "Replace, locked", Caught() & " " & Shown("E2")
    Err.Clear
    s.Range("E4").Replace "text", "new": Say name & "Replace, unlocked", Caught() & " " & Shown("E4")
    Err.Clear
    s.Range("E3:E5").Replace "text", "new": Say name & "Replace, both", Caught() & " " & Shown("E3:E5")
    Err.Clear
    s.Range("E2").FormatConditions.Add xlExpression, , "=2=2": Say name & "rule added, locked", Caught() & " " & s.Range("E2").FormatConditions.Count
    s.Range("E4").FormatConditions.Add xlExpression, , "=2=2": Say name & "rule added, unlocked", Caught() & " " & s.Range("E4").FormatConditions.Count
    s.Range("E4").FormatConditions(1).Interior.Color = 255: Say name & "rule colored", Caught()
    s.Range("E4").FormatConditions.Delete: Say name & "rules deleted", Caught() & " " & s.Range("E4").FormatConditions.Count
    s.Range("A1:B4").AdvancedFilter xlFilterInPlace, s.Range("H1:H2"): Say name & "AdvancedFilter", Caught() & " " & s.FilterMode & s.Rows(3).Hidden
    s.ShowAllData: Say name & "ShowAllData", Caught() & " " & s.FilterMode
    s.Range("A1:B4").AdvancedFilter xlFilterCopy, s.Range("H1:H2"), s.Range("M1"): Say name & "AdvancedFilter to locked cells", Caught() & " " & s.Range("M1").Value
    s.Range("A1:B4").AutoFilter 1, ">2": Say name & "AutoFilter", Caught() & " " & s.AutoFilterMode
    s.Rows(12).EntireRow.ShowDetail = False: Say name & "ShowDetail", Caught() & " " & s.Rows(11).Hidden
    s.Outline.ShowLevels 1: Say name & "ShowLevels", Caught() & " " & s.Rows(11).Hidden
    s.Rows("14:15").Group: Say name & "Group", Caught() & " " & s.Rows(14).OutlineLevel
    s.Rows("11:12").Ungroup: Say name & "Ungroup", Caught() & " " & s.Rows(11).OutlineLevel
    s.Rows(14).OutlineLevel = 3: Say name & "OutlineLevel", Caught() & " " & s.Rows(14).OutlineLevel
    s.Cells.ClearOutline: Say name & "ClearOutline", Caught() & " " & s.Rows(14).OutlineLevel
    s.Outline.SummaryRow = xlSummaryAbove: Say name & "SummaryRow", Caught() & " " & s.Outline.SummaryRow
    s.Range("E4").BorderAround xlContinuous: Say name & "BorderAround", Caught() & " " & s.Range("E4").Borders(xlEdgeTop).LineStyle
    s.Range("E2").Comment.Text "other": Say name & "Comment.Text, locked", Caught() & " " & s.Range("E2").Comment.Text
    s.Range("E4").Comment.Text "other": Say name & "Comment.Text, unlocked", Caught() & " " & s.Range("E4").Comment.Text
    s.Range("E4").NoteText "third": Say name & "NoteText, unlocked", Caught() & " " & s.Range("E4").Comment.Text
    s.Range("F5").NoteText "new": Say name & "NoteText, a new note", Caught() & " " & s.Comments.Count
    s.Range("F4").AddComment "new": Say name & "AddComment", Caught() & " " & s.Comments.Count
    s.Range("E4").ClearComments: Say name & "ClearComments, unlocked", Caught() & " " & s.Comments.Count
    s.Range("E2").ClearComments: Say name & "ClearComments, locked", Caught() & " " & s.Comments.Count
    s.Range("E4").ClearHyperlinks: Say name & "ClearHyperlinks of nothing", Caught()
    s.Hyperlinks.Add s.Range("E4"), "http://example.com/a", "", "", "link": Say name & "Hyperlinks.Add, unlocked", Caught() & " " & s.Hyperlinks.Count & Shown("E4")
    s.Hyperlinks.Add s.Range("E3"), "http://example.com/a", "", "", "link": Say name & "Hyperlinks.Add, locked", Caught() & " " & s.Hyperlinks.Count & Shown("E3")
    s.Range("A1:B4").RemoveDuplicates 1, xlYes: Say name & "RemoveDuplicates", Caught() & " " & Shown("A1:A4")
    s.Range("E5").TextToColumns s.Range("E5"), xlDelimited: Say name & "TextToColumns", Caught()
    s.Range("A1:B4").Subtotal 1, xlSum, Array(2): Say name & "Subtotal", Caught() & " " & Shown("A5:A6")
    s.Shapes("Free").TextFrame2.TextRange.Text = "abc": Say name & "text of the free shape", Caught() & " " & s.Shapes("Free").TextFrame2.TextRange.Text
    s.Shapes("Words").TextFrame2.TextRange.Text = "abc": Say name & "text of a shape with free text", Caught() & " " & s.Shapes("Words").TextFrame2.TextRange.Text
    s.Shapes("Chart").Left = 420: Say name & "the free chart moved", Caught() & " " & s.Shapes("Chart").Left
    s.ChartObjects(1).Left = 430: Say name & "the free chart object moved", Caught() & " " & s.ChartObjects(1).Left
    s.ChartObjects(1).Chart.HasTitle = True: Say name & "a title for the free chart", Caught() & " " & s.ChartObjects(1).Chart.HasTitle
    s.ChartObjects(1).Delete: Say name & "the free chart deleted", Caught() & " " & s.ChartObjects.Count
    s.Shapes("Free").Duplicate: Say name & "the free shape doubled", Caught()
    s.Shapes("Free").Delete: Say name & "the free shape deleted", Caught()
    s.Shapes("Fixed").Delete: Say name & "the locked shape deleted", Caught()
    s.Scenarios.Add "one", s.Range("E2"), Array(1): Say name & "Scenarios.Add", Caught() & " " & s.Scenarios.Count
    s.Scenarios(1).Show: Say name & "Scenario.Show", Caught() & " " & Shown("E2")
    s.Scenarios(1).Delete: Say name & "Scenario.Delete", Caught() & " " & s.Scenarios.Count
    s.HPageBreaks.Add s.Range("A30"): Say name & "HPageBreaks.Add", Caught() & " " & s.HPageBreaks.Count & " " & s.Rows(30).PageBreak
    s.Rows(35).PageBreak = xlPageBreakManual: Say name & "PageBreak", Caught() & " " & s.Rows(35).PageBreak
End Sub

Private Sub Moved()
    Dim c As Range, d As Range, other As Worksheet, t As ListObject
    On Error Resume Next
    Fresh
    Set other = ThisWorkbook.Worksheets(1): other.Cells.Clear: other.Range("A1:C3").Value = "there": s.Range("A1:C3").Value = "here"
    s.Range("E4").Value = "cut": s.Range("E4").Name = "Cutter": Set c = s.Range("E4"): Set d = s.Range("D3:F5"): Err.Clear
    c.Cut other.Range("B2"): Say "cut to another sheet, the cell", Caught() & " " & c.Address & " " & c.Parent.Name & " " & c.Value
    Say "the range around it", d.Address & " " & d.Parent.Name & " " & Caught()
    Say "its name", ThisWorkbook.Names("Cutter").RefersTo & " " & Caught()
    Set c = s.Range("D1"): Set d = s.Range("D1:D2"): c.Cut s.Range("J5"): Say "cut on the same sheet", Caught() & " " & c.Address & " " & c.Value & " " & d.Address
    Set c = s.Range("D5"): c.Cut: s.Paste s.Range("J8"): Say "cut and pasted", Caught() & " " & c.Address & " " & c.Value
    Set c = s.Range("D6"): Set d = s.Range("J9"): c.Cut d: Say "the cell it came to", Caught() & " " & c.Address & " " & d.Address & " " & d.Value
    s.ListObjects.Add xlSrcRange, s.Range("P1:Q3"), , xlNo: Set t = s.ListObjects(1): Err.Clear
    t.TableStyle = "TableStyleLight1": Say "TableStyle", Caught() & " " & t.TableStyle
    Say "TableStyle.Name", t.TableStyle.Name & " " & Caught()
    s.Range("A1:B4").AutoFilter 1, "here": Say "AutoFilter beside a table", Caught() & " " & s.AutoFilterMode & s.Rows(3).Hidden
    s.AutoFilterMode = False: Say "and off", Caught() & " " & s.Rows(3).Hidden
    s.Range("A20:B21").Value = 1: s.Range("A20:B24").AutoFilter 1, "2": Say "AutoFilter under a table", Caught() & " " & s.Rows(21).Hidden
    s.Protect: Err.Clear
    s.ListObjects(1).TableStyle = "TableStyleLight2": Say "protected, TableStyle", Caught() & " " & t.TableStyle
    s.Range("E4").Style = "Normal": Say "protected, Style", Caught()
    s.Unprotect
    s.Range("E4").Style = "Normal": Say "Style", Caught()
    s.HPageBreaks.Add s.Range("A30"): Say "HPageBreaks.Add", Caught() & " " & s.HPageBreaks.Count & " " & s.Rows(30).PageBreak
    s.Range("A60").Value = 1: Say "with a cell under it", s.HPageBreaks.Count & " " & Caught()
    s.HPageBreaks(1).Delete: Say "HPageBreak.Delete", Caught() & " " & s.HPageBreaks.Count & " " & s.Rows(30).PageBreak
End Sub

Public Sub AskReal17()
    Dim how As Long
    Application.DisplayAlerts = False
    Open ThisWorkbook.Path & Application.PathSeparator & "real-macros-17.tsv" For Output As #9
    Print #9, "version" & vbTab & Application.Version & " " & Application.Build
    Linked
    For how = 0 To 4: Protected how: Next how
    Moved
    Close #9
    Application.DisplayAlerts = True
End Sub
