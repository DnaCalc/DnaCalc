Attribute VB_Name = "RealQuestions18"
Option Explicit
' What sets 11 to 17 left open: GoalSeek from an odd start, scenarios added under protection, a filter that hides nothing,
' rules that only show a message under Sort, Cut and Insert, page breaks beside the used cells (dc-3zb90).
' Run AskReal18 in a new macro-enabled workbook that is saved in a folder; the answers go to real-macros-18.tsv beside it.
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
End Sub

Private Sub Sought(ByVal label As String, ByVal formula As String, ByVal start As Variant, ByVal goal As Variant)
    Dim found As Variant
    Call Fresh
    On Error Resume Next
    s.Range("B1").Formula = formula: s.Range("A1").Value = start: Err.Clear
    found = s.Range("B1").GoalSeek(goal, s.Range("A1"))
    Say "GoalSeek, " & label, Caught() & " " & CStr(found) & " " & TypeName(s.Range("A1").Value) & " " & Left$(CStr(s.Range("A1").Text), 6) & " " & Left$(CStr(s.Range("B1").Text), 6)
    Err.Clear
End Sub

Private Function Titles() As String
    Dim one As Range, t As String
    On Error Resume Next
    For Each one In s.Range("A1:A6").Cells
        t = "-": t = one.Validation.InputTitle: Err.Clear
        Titles = Titles & t & ","
    Next one
    Err.Clear
End Function

Private Sub Messages()
    Dim i As Long
    Call Fresh
    For i = 1 To 5: s.Cells(i, 1).Value = 6 - i: Next i
    s.Range("A2").Validation.Add xlValidateInputOnly: s.Range("A2").Validation.InputTitle = "two": s.Range("A2").Validation.InputMessage = "m"
    s.Range("A5").Validation.Add xlValidateWholeNumber, , xlGreater, "0": s.Range("A5").Validation.InputTitle = "five"
End Sub

Public Sub AskReal18()
    Dim i As Long, scene As Scenario
    Open ThisWorkbook.Path & Application.PathSeparator & "real-macros-18.tsv" For Output As #9
    Application.DisplayAlerts = False
    On Error Resume Next
    Say "version", Application.Version & "." & Application.Build
    Sought "from nothing", "=A1*2", Empty, 10
    Sought "from a text", "=A1*2", "abc", 10
    Sought "from a number text", "=A1*2", "'3", 10
    Sought "a text for every start", "=""x""&A1", 1, 10
    Sought "an error at the start", "=1/A1", 0, 4
    Sought "never there", "=A1^2", 1, -5
    Sought "goal as text", "=A1*2", 1, "10"
    Sought "goal is no number", "=A1*2", 1, "ten"
    Sought "no formula", "7", 1, 10
    Sought "start is a formula", "=A1*2", "=1+1", 10

    Call Fresh
    s.Range("A1").Value = 1: s.Scenarios.Add "before", s.Range("A1"), Array(5)
    Say "scenario before, added", Caught() & " " & s.Scenarios.Count
    Say "scenario before", s.Scenarios("before").Locked & " " & s.Scenarios("before").Hidden & " " & Caught()
    s.Protect Scenarios:=True
    s.Scenarios.Add "under", s.Range("A1"), Array(6): Say "scenario under protection", Caught() & " " & s.Scenarios.Count
    s.Scenarios.Add "asked", s.Range("A1"), Array(7), , True: Say "scenario with Locked", Caught() & " " & s.Scenarios.Count
    For Each scene In s.Scenarios: Say "locked " & scene.Name, scene.Locked & " " & Caught(): Next scene
    s.Scenarios("under").Comment = "c": Say "Comment under", Caught()
    s.Scenarios("under").Delete: Say "Delete under", Caught() & " " & s.Scenarios.Count
    s.Scenarios("asked").Delete: Say "Delete asked", Caught() & " " & s.Scenarios.Count
    s.Scenarios("before").Delete: Say "Delete before", Caught() & " " & s.Scenarios.Count

    Call Fresh
    s.Range("A1").Value = "h": s.Range("A2:A5").Value = 3
    s.Range("A1:A5").AutoFilter 1, 3: Say "a filter that hides nothing", s.FilterMode & " " & s.AutoFilter.FilterMode & " " & s.AutoFilter.Filters(1).On & " " & Caught()
    s.ShowAllData: Say "ShowAllData there", Caught() & " " & s.AutoFilter.Filters(1).On
    s.Range("A1:A5").AutoFilter 1, "<>": Say "a filter for all that is filled", s.FilterMode & " " & s.AutoFilter.FilterMode & " " & Caught()

    Call Messages: Say "messages", Titles() & " " & Caught()
    s.Range("A1:A5").Sort s.Range("A1"), xlAscending: Say "after Sort", Titles() & " " & Caught()
    Call Messages: s.Range("A2").Cut s.Range("A6"): Say "after Cut", Titles() & " " & Caught()
    Call Messages: s.Rows(1).Insert: Say "after Insert", Titles() & " " & Caught()
    Call Messages: s.Range("A2").Copy s.Range("A4"): Say "after Copy", Titles() & " " & s.Range("A4").Validation.Type & " " & Caught()
    Call Messages: s.Range("A2").Value = "x": Say "Value under a message", s.Range("A2").Validation.Value & " " & Caught()

    Call Fresh
    s.VPageBreaks.Add s.Range("D1"): Say "VPageBreak on an empty sheet", Caught() & " " & s.VPageBreaks.Count & " " & s.Columns(4).PageBreak
    s.Range("C9").Value = 1: Say "used up to C", s.VPageBreaks.Count & " " & Caught()
    s.Range("D9").Value = 1: Say "used up to D", s.VPageBreaks.Count & " " & Caught()
    s.Range("D9").ClearContents: s.Range("F2").Interior.ColorIndex = 6: Say "a colour in F", s.VPageBreaks.Count & " " & s.UsedRange.Address & " " & Caught()
    s.HPageBreaks.Add s.Range("A9"): Say "HPageBreak at the last row", Caught() & " " & s.HPageBreaks.Count
    s.HPageBreaks.Add s.Range("A10"): Say "HPageBreak just under it", Caught() & " " & s.HPageBreaks.Count
    Application.DisplayAlerts = True
    Close #9
End Sub
