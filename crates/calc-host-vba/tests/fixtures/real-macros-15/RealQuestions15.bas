Attribute VB_Name = "RealQuestions15"
Option Explicit
' Sorts of whole columns and of a header alone, ShowAllData with nothing hidden, data validation and the order of objects on a
' protected sheet, and new series in other kinds of chart (dc-3zb90).
' Run AskReal15 in a new macro-enabled workbook that is saved in a folder; the answers go to real-macros-15.tsv beside it.
' Nothing is printed, no window needs an answer, no ActiveX. The workbook can be thrown away afterwards.
Private s As Worksheet

Private Sub Say(ByVal label As String, ByVal answer As String)
    Print #9, label & vbTab & Replace(Replace(answer, vbCr, " "), vbLf, " ")
End Sub

Private Function Caught() As String
    If Err.Number = 0 Then Caught = "done" Else Caught = "error " & Err.Number & " " & Err.Description
    Err.Clear
End Function

Private Function Seen(ByVal address As String) As String
    Dim one As Range
    For Each one In s.Range(address).Cells: Seen = Seen & CStr(one.Value) & IIf(one.Interior.ColorIndex = xlNone, "", "*") & ",": Next one
End Function

Private Sub Fresh()
    On Error Resume Next
    s.Unprotect: s.ShowAllData: s.AutoFilterMode = False
    s.Cells.EntireRow.Hidden = False: s.Cells.Clear: s.Cells.Validation.Delete: s.Sort.SortFields.Clear
    s.Range("A1:C1").Value = Array("k", "x", "y")
    s.Range("A2").Value = 3: s.Range("A3").Value = 1: s.Range("A5").Value = 4: s.Range("A6").Value = 2
    s.Range("B2:B6").Formula = "=ROW()": s.Range("C2:C6").Formula = "=A2*2"
    s.Range("A3").Interior.Color = 255: s.Range("A9").Interior.Color = 255: s.Range("C12").Interior.Color = 255
    Err.Clear
End Sub

Private Sub Sorted()
    Dim one As Variant
    On Error Resume Next
    For Each one In Array("A:C", "A:A", "A:E", "A1:C20")
        Call Fresh: s.Range(one).Sort Key1:=s.Range("A2"), Order1:=xlAscending, Header:=xlYes
        Say "sort " & one, Caught() & " " & Seen("A1:C12")
        Call Fresh: s.Range(one).Sort Key1:=s.Range("A2"), Order1:=xlDescending, Header:=xlGuess
        Say "sort " & one & ", guess", Caught() & " " & Seen("A1:C12")
        Call Fresh: s.Range(one).Sort Key1:=s.Range("A2"), Order1:=xlDescending, Header:=xlNo
        Say "sort " & one & ", no header", Caught() & " " & Seen("A1:C12")
        Call Fresh: s.Sort.SortFields.Add s.Range(one).Columns(1), xlSortOnCellColor: s.Sort.SortFields(1).SortOnValue.Color = 255
        s.Sort.SetRange s.Range(one): s.Sort.Header = xlYes: s.Sort.Apply
        Say "sort " & one & " by color", Caught() & " " & Seen("A1:C12")
    Next one
    Call Fresh: s.Cells.Sort Key1:=s.Range("A1"), Order1:=xlAscending, Header:=xlYes: Say "sort Cells", Caught() & " " & Seen("A1:C12")
    Call Fresh: s.Cells.Sort Key1:=s.Range("H1"), Order1:=xlAscending, Header:=xlYes: Say "sort Cells by an empty column", Caught() & " " & Seen("A1:C12")
    Call Fresh: s.Range("A3:C3").EntireRow.Hidden = True: s.Range("A:C").Sort Key1:=s.Range("A2"), Order1:=xlAscending, Header:=xlYes
    Say "sort with a hidden row", Caught() & " " & Seen("A1:C12")
    Call Fresh: s.Range("1:1").Sort Key1:=s.Range("A1"), Order1:=xlAscending, Orientation:=xlLeftToRight: Say "sort a whole row", Caught() & " " & Seen("A1:D1")
    Call Fresh: s.Range("A1:C1").Sort Key1:=s.Range("A1"), Header:=xlYes: Say "sort a header alone", Caught() & " " & Seen("A1:C2")
    Call Fresh: s.Range("A1:C1").Sort Key1:=s.Range("A1"), Header:=xlNo: Say "sort one row", Caught() & " " & Seen("A1:C2")
    Call Fresh: s.Sort.SortFields.Add s.Range("A1"): s.Sort.SetRange s.Range("A1:C1"): s.Sort.Header = xlYes: s.Sort.Apply: Say "Apply to a header alone", Caught()
    Call Fresh: s.Range("H1:I1").Value = "h": s.Range("H1:I1").AutoFilter
    s.AutoFilter.Sort.SortFields.Add s.Range("H1"): s.AutoFilter.Sort.Header = xlYes: s.AutoFilter.Sort.Apply: Say "Apply to a filter without rows", Caught()
    Call Fresh: s.Range("K:M").Sort Key1:=s.Range("K1"), Header:=xlYes: Say "sort empty columns", Caught()
End Sub

Private Sub Shown()
    On Error Resume Next
    Call Fresh: Err.Clear: s.ShowAllData: Say "ShowAllData without a filter", Caught() & " " & s.FilterMode
    s.Range("H1").Value = "k": s.Range("H2").Value = "'>0": s.Range("A1:A3").AdvancedFilter xlFilterInPlace, s.Range("H1:H2")
    Say "a filter that hides nothing", Caught() & " " & s.FilterMode
    s.ShowAllData: Say "ShowAllData then", Caught() & " " & s.FilterMode
    s.ShowAllData: Say "ShowAllData once more", Caught() & " " & s.FilterMode
    s.Range("A1:C6").AutoFilter 1, ">0": Say "an AutoFilter that hides a row", Caught() & " " & s.FilterMode
    s.ShowAllData: Say "ShowAllData of it", Caught() & " " & s.FilterMode
    s.Range("A1:C6").AutoFilter 2, ">0": Say "an AutoFilter that hides nothing", Caught() & " " & s.FilterMode
    s.ShowAllData: Say "ShowAllData of that", Caught() & " " & s.FilterMode
    s.ShowAllData: Say "ShowAllData of a filter without criteria", Caught() & " " & s.FilterMode
End Sub

Private Function Rule(ByVal at As String) As String
    On Error Resume Next
    Rule = "none": Rule = s.Range(at).Validation.Type & " " & s.Range(at).Validation.Formula1: Err.Clear
End Function

Private Sub Guarded()
    Dim i As Long, at As Variant
    On Error Resume Next
    For i = 1 To 2
        For Each at In Array("E2", "E3")
            Call Fresh: s.Range("E2").Locked = False
            s.Range("E2:E3").Validation.Add xlValidateWholeNumber, xlValidAlertStop, xlGreater, "1"
            If i = 1 Then s.Protect Else s.Protect UserInterfaceOnly:=True
            Err.Clear: s.Range(at).Validation.InputTitle = "Title": Say "protected " & i & ", InputTitle " & at, Caught() & " " & s.Range(at).Validation.InputTitle & " " & Caught()
            s.Range(at).Validation.Modify xlValidateWholeNumber, xlValidAlertStop, xlGreater, "2": Say "protected " & i & ", Modify " & at, Caught() & " " & Rule(at)
            s.Range(at).Validation.Delete: Say "protected " & i & ", Delete " & at, Caught() & " " & Rule("E2") & " " & Rule("E3")
            s.Range(at).Validation.Add xlValidateWholeNumber, xlValidAlertStop, xlGreater, "3": Say "protected " & i & ", Add " & at, Caught() & " " & Rule(at)
        Next at
    Next i
    s.Unprotect
End Sub

Private Function Names() As String
    Dim one As Shape
    For Each one In s.Shapes: Names = Names & one.Name & "(" & one.ZOrderPosition & ") ": Next one
End Function

Private Sub Ordered()
    Dim i As Long
    On Error Resume Next
    Call Fresh
    s.Shapes.AddShape(msoShapeRectangle, 200, 10, 30, 20).Name = "Box": s.Buttons.Add(240, 10, 30, 20).Name = "Press"
    s.ChartObjects.Add(280, 10, 60, 40).Name = "Plot": s.Shapes.AddShape(msoShapeOval, 350, 10, 30, 20).Name = "Round"
    s.Protect: Err.Clear
    s.Shapes("Box").ZOrder msoBringToFront: Say "protected, shape to the front", Caught() & " " & Names()
    s.Shapes("Press").ZOrder msoBringToFront: Say "protected, button to the front", Caught() & " " & Names()
    s.Shapes("Plot").ZOrder msoBringToFront: Say "protected, chart to the front", Caught() & " " & Names()
    s.ChartObjects(1).SendToBack: Say "protected, ChartObject to the back", Caught() & " " & Names()
    s.Buttons(1).SendToBack: Say "protected, Button to the back", Caught() & " " & Names()
    s.Unprotect: Do While s.Shapes.Count > 0: s.Shapes(1).Delete: Loop
End Sub

Private Sub Started()
    Dim kind As Variant, c As Chart, r As Series
    On Error Resume Next
    For Each kind In Array(xlColumnClustered, xlPie, xlLine, xlArea, xlBubble, xlRadar, xlDoughnut, xlXYScatter, xlXYScatterLines)
        Set c = s.ChartObjects.Add(200, 20, 200, 120).Chart: c.ChartType = kind: Err.Clear
        Set r = c.SeriesCollection.NewSeries: Say "NewSeries in " & kind, Caught() & " " & r.Formula & " " & r.Name & " " & Caught()
        Say "Values in " & kind, UBound(r.Values) & " " & UBound(r.XValues) & " " & r.Points.Count & " " & Caught()
        If kind = xlBubble Then Say "BubbleSizes", TypeName(r.BubbleSizes) & " " & Caught()
        r.Values = Array(4, 5): Say "Values given in " & kind, Caught() & " " & r.Formula & " " & r.Points.Count & " " & Caught()
        s.ChartObjects(1).Delete: Err.Clear
    Next kind
End Sub

Private Sub Steps()
    On Error Resume Next
    Dim i As Long
    For i = 1 To 2
        s.Unprotect: Say "clean-up " & i & ", Unprotect", Caught()
        s.ShowAllData: Say "clean-up " & i & ", ShowAllData", Caught()
        s.AutoFilterMode = False: Say "clean-up " & i & ", AutoFilterMode = False", Caught()
        s.Cells.EntireRow.Hidden = False: Say "clean-up " & i & ", Hidden", Caught()
        s.Cells.Clear: Say "clean-up " & i & ", Clear", Caught()
        s.Cells.Validation.Delete: Say "clean-up " & i & ", Validation.Delete", Caught()
        s.Sort.SortFields.Clear: Say "clean-up " & i & ", SortFields.Clear", Caught()
        s.Range("A1:C1").Value = Array("k", "x", "y")
        s.Range("B2:B6").Formula = "=ROW()"
        s.Range("A3").Interior.Color = 255: Say "clean-up " & i & ", the cells", Caught()
    Next i
End Sub

Public Sub AskReal15()
    Application.ScreenUpdating = False: Application.DisplayAlerts = False
    Open ThisWorkbook.Path & Application.PathSeparator & "real-macros-15.tsv" For Output As #9
    Set s = ThisWorkbook.Worksheets.Add: s.Name = "Data"
    Steps
    Sorted
    Shown
    Guarded
    Ordered
    Started
    Close #9
    Application.DisplayAlerts = True: Application.ScreenUpdating = True
End Sub
