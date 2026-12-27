Attribute VB_Name = "KindQuestions"
Option Explicit
Private n As Integer
Private told As String
Private failure As String

' A shape made another shape, the standard column width, and files that a macro opens with their macros off. Run AskKinds in a
' saved, macro-enabled workbook. Answers go to kind-questions.tsv beside it; it also makes and deletes kind-copy.xlsm there.
Public Sub AskKinds()
    n = FreeFile
    Open ThisWorkbook.path & Application.PathSeparator & "kind-questions.tsv" For Output As #n
    Application.DisplayAlerts = False
    AskShapes
    AskWidths
    AskSecurity
    Close #n
    Application.DisplayAlerts = True
End Sub

' Whether this workbook's code runs, asked from the other one.
Public Function Runs() As String
    Runs = "yes"
End Function

Private Sub AskShapes()
    Dim b As Workbook, s As Worksheet, p As Shape, v As Variant, f As FreeformBuilder
    Set b = Workbooks.Add: Set s = b.Worksheets(1)
    On Error Resume Next
    Set p = s.Shapes.AddShape(1, 20, 20, 60, 40): p.TextFrame2.TextRange.Text = "Hello": p.Fill.ForeColor.RGB = 255
    Say "A rectangle", Kind(p)
    For Each v In Array(5, 9, 1, 7, 16, 25, 33, 51, 61, 92, 105, 137, 138, 139, 140, 183, 184, -2, 0)
        Err.Clear: p.AutoShapeType = v: Say "AutoShapeType = " & v, Kind(p)
    Next v
    p.AutoShapeType = 5: p.Adjustments(1) = 0.4
    Err.Clear: p.AutoShapeType = 5: Say "The same kind again", Kind(p) & " " & Round(p.Adjustments(1), 3)
    Err.Clear: p.AutoShapeType = 51: Say "Another kind", Kind(p) & " " & Round(p.Adjustments(1), 3)
    told = "": told = p.TextFrame2.TextRange.Text & " " & p.Fill.ForeColor.RGB: Say "Its text and color", told
    Set p = s.Shapes.AddTextbox(1, 100, 100, 80, 30): Say "A text box", Kind(p)
    Err.Clear: p.AutoShapeType = 9: Say "A text box made an oval", Kind(p)
    Set p = s.Shapes.AddLine(10, 10, 50, 50): Say "A line", Kind(p)
    Err.Clear: p.AutoShapeType = 9: Say "A line made an oval", Kind(p)
    Set p = s.Shapes.AddConnector(2, 10, 10, 50, 50)
    Err.Clear: p.AutoShapeType = 9: Say "A connector made an oval", Kind(p)
    Set f = s.Shapes.BuildFreeform(0, 20, 30): f.AddNodes 0, 0, 100, 30: f.AddNodes 0, 0, 100, 80: f.AddNodes 0, 0, 20, 30
    Set p = f.ConvertToShape: Say "A freeform", Kind(p)
    Err.Clear: p.AutoShapeType = 1: Say "A freeform made a rectangle", Kind(p)
    Err.Clear: s.Shapes.Range(Array(1, 2)).AutoShapeType = 6: Say "Two at once", Kind(s.Shapes(1)) & " " & Kind(s.Shapes(2))
    s.Protect
    Err.Clear: s.Shapes(1).AutoShapeType = 1: Say "On a protected sheet", Kind(s.Shapes(1))
    b.Close False
End Sub

Private Sub AskWidths()
    Dim b As Workbook, s As Worksheet, v As Variant
    Set b = Workbooks.Add: Set s = b.Worksheets(1)
    On Error Resume Next
    s.Columns(3).ColumnWidth = 20
    Say "StandardWidth", Widths(s)
    For Each v In Array(12, 12.34, 0, -1, 255, 256, "x", 8.43)
        Err.Clear: s.StandardWidth = v: Say "StandardWidth = " & v, Widths(s)
    Next v
    s.StandardWidth = 15: s.Columns(3).UseStandardWidth = True: Say "Column C as the others", Widths(s)
    s.Protect
    Err.Clear: s.StandardWidth = 5: Say "On a protected sheet", Widths(s)
    b.Close False
End Sub

Private Sub AskSecurity()
    Dim b As Workbook, was As Long, copy As String, v As Variant
    copy = ThisWorkbook.path & Application.PathSeparator & "kind-copy.xlsm"
    On Error Resume Next
    was = Application.AutomationSecurity: told = "": told = was: Say "AutomationSecurity", told
    ThisWorkbook.SaveCopyAs copy
    For Each v In Array(0, 4, 2, 3)
        Err.Clear: Application.AutomationSecurity = v: told = "": told = Application.AutomationSecurity: Say "AutomationSecurity = " & v, told
    Next v
    Err.Clear: Set b = Workbooks.Open(copy): told = "": told = b.Name & " " & b.HasVBProject: Say "Opened with macros off", told
    Err.Clear: told = "": told = Application.Run("'kind-copy.xlsm'!Runs"): Say "Its macro", told
    b.Close False
    Err.Clear: Application.AutomationSecurity = was: told = "": told = Application.AutomationSecurity: Say "AutomationSecurity as it was", told
    Err.Clear: Kill copy: Say "Kill", "done"
End Sub

Private Function Kind(ByVal p As Shape) As String
    Dim v As Variant
    Caught
    On Error Resume Next
    v = "-": v = p.AutoShapeType: Kind = v
    v = "-": v = p.Type: Kind = Kind & " " & v
    v = "-": v = p.Name: Kind = Kind & " " & v
    v = "-": v = p.Adjustments.Count: Kind = Kind & " " & v
    v = "-": v = Round(p.Left) & "," & Round(p.Top) & "," & Round(p.Width) & "," & Round(p.Height): Kind = Kind & " " & v
    Err.Clear
End Function

Private Function Widths(ByVal s As Worksheet) As String
    Caught
    On Error Resume Next
    Widths = s.StandardWidth & " " & s.Columns(1).ColumnWidth & " " & s.Columns(3).ColumnWidth & " " & s.Range("B1").Left
    Err.Clear
End Function

' What went wrong before the answer is made: every On Error line clears it.
Private Sub Caught()
    If Err.Number <> 0 Then failure = failure & " error " & Err.Number & " " & Replace(Replace(Err.Description, vbCr, " "), vbLf, " ")
End Sub

Private Sub Say(ByVal question As String, ByVal answer As String)
    Caught
    Print #n, question & vbTab & answer & failure
    failure = ""
    Err.Clear
End Sub
