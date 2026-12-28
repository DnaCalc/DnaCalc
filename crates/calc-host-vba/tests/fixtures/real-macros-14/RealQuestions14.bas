Attribute VB_Name = "RealQuestions14"
Option Explicit
' Chart values given as a text, axes of a chart without values, closing the last window of a workbook, identities and order
' of objects in a saved file, and Worksheet.PasteSpecial as text (dc-3zb90).
' Run AskReal14 in a new macro-enabled workbook that is saved in a folder; the answers go to real-macros-14.tsv beside it.
' Nothing is printed, no window needs an answer, no ActiveX. The workbook can be thrown away afterwards.
Private s As Worksheet

Private Sub Say(ByVal label As String, ByVal answer As String)
    Print #9, label & vbTab & Replace(Replace(answer, vbCr, " "), vbLf, " ")
End Sub

Private Function Caught() As String
    If Err.Number = 0 Then Caught = "done" Else Caught = "error " & Err.Number & " " & Err.Description
    Err.Clear
End Function

Private Function Listed(ByVal v As Variant) As String
    Dim one As Variant
    If Not IsArray(v) Then Listed = TypeName(v) & " " & CStr(v): Exit Function
    Listed = "(" & LBound(v) & " to " & UBound(v) & ")"
    For Each one In v: Listed = Listed & " " & TypeName(one) & " " & CStr(one): Next one
End Function

Private Sub Texts()
    Dim given As Variant, one As Variant, c As Chart, r As Series, part As Variant
    On Error Resume Next
    given = Array("2", "=2", "={2}", "={2,3}", "2,3", "{2,3}", "abc", "=""abc""", "A1:A2", "=A1:A2", "Data!A1:A2", "=Data!A1:A2", "=Data!R1C1:R2C1", "='Data'!R1C1", " 2", "-1.5", "2%", "TRUE")
    For Each part In Array("Values", "XValues")
        For Each one In given
            Set c = s.ChartObjects.Add(200, 20, 200, 120).Chart: c.ChartType = xlXYScatter
            Set r = c.SeriesCollection.NewSeries: Err.Clear
            If part = "Values" Then r.Values = one Else r.Values = Array(5, 6): Err.Clear: r.XValues = one
            Say part & " " & one, Caught()
            Say part & " " & one & ", read", Listed(CallByName(r, part, VbGet)) & " " & Caught()
            Say part & " " & one & ", formula", r.Formula & " " & Caught()
            s.ChartObjects(1).Delete: Err.Clear
        Next one
    Next part
    Set c = s.ChartObjects.Add(200, 20, 200, 120).Chart: c.ChartType = xlXYScatter
    Set r = c.SeriesCollection.NewSeries: Err.Clear
    r.Name = "=""FO 1""": Say "Name as a formula", r.Name & " " & r.Formula & " " & Caught()
    r.Name = "FO 2": Say "Name as a text", r.Name & " " & r.Formula & " " & Caught()
    r.Name = "=Data!R1C1": Say "Name as a place", r.Name & " " & r.Formula & " " & Caught()
    s.ChartObjects(1).Delete
End Sub

Private Sub Limits(ByVal label As String, ByVal c As Chart, ByVal which As Long)
    Dim a As Axis
    On Error Resume Next
    Set a = c.Axes(which): Say label & ", axis " & which, Caught()
    If a Is Nothing Then Exit Sub
    Say label & ", minimum " & which, CStr(a.MinimumScale) & " " & CStr(a.MinimumScaleIsAuto) & " " & Caught()
    Say label & ", maximum " & which, CStr(a.MaximumScale) & " " & Caught()
    Say label & ", major unit " & which, CStr(a.MajorUnit) & " " & Caught()
    a.MinimumScale = 3: Say label & ", minimum put " & which, Caught() & " " & CStr(a.MinimumScale) & " " & CStr(a.MaximumScale) & " " & Caught()
End Sub

Private Sub Axes()
    Dim o As ChartObject, kind As Variant
    On Error Resume Next
    For Each kind In Array(xlColumnClustered, xlXYScatter)
        s.Range("D1:E3").Clear
        Set o = s.ChartObjects.Add(200, 20, 200, 120): o.Chart.ChartType = kind
        o.Chart.SeriesCollection.NewSeries.Values = s.Range("D1:D3")
        Limits "empty cells " & kind, o.Chart, xlValue
        If kind = xlXYScatter Then Limits "empty cells " & kind, o.Chart, xlCategory
        o.Delete
        s.Range("D1:D3").Value = "text"
        Set o = s.ChartObjects.Add(200, 20, 200, 120): o.Chart.ChartType = kind
        o.Chart.SeriesCollection.NewSeries.Values = s.Range("D1:D3")
        Limits "texts " & kind, o.Chart, xlValue
        o.Delete
        s.Range("D1:D3").Value = 5: s.Rows("1:3").Hidden = True
        Set o = s.ChartObjects.Add(200, 120, 200, 120): o.Chart.ChartType = kind
        o.Chart.SeriesCollection.NewSeries.Values = s.Range("D1:D3")
        Limits "hidden rows " & kind, o.Chart, xlValue
        o.Delete: s.Rows("1:3").Hidden = False
        Set o = s.ChartObjects.Add(200, 20, 200, 120): o.Chart.ChartType = kind
        Limits "no series " & kind, o.Chart, xlValue
        o.Delete
    Next kind
End Sub

Private Function Names(ByVal w As Worksheet) As String
    Dim one As Shape
    For Each one In w.Shapes: Names = Names & one.Name & "(" & one.ZOrderPosition & "," & one.ID & "," & one.Type & ") ": Next one
End Function

Private Sub Windowed()
    Dim b As Workbook, path As String, w As Worksheet, result As Variant, count As Long
    On Error Resume Next
    count = Workbooks.Count
    path = ThisWorkbook.Path & Application.PathSeparator & "real-macros-14-book.xlsx"
    Kill path: Err.Clear
    Set b = Workbooks.Add(xlWBATWorksheet): Set w = b.Worksheets(1)
    w.Shapes.AddShape msoShapeRectangle, 10, 10, 30, 20
    w.Buttons.Add 50, 10, 30, 20
    w.ChartObjects.Add 90, 10, 60, 40
    w.CheckBoxes.Add 10, 60, 60, 20
    w.Shapes.AddShape msoShapeOval, 10, 90, 30, 20
    Err.Clear
    Say "made", Names(w) & Caught()
    w.Shapes("Button 1").ZOrder msoSendToBack
    b.SaveAs path, xlOpenXMLWorkbook: Say "save", Caught()
    result = b.Windows(1).Close: Say "close the last window", TypeName(result) & " " & CStr(result) & " " & Caught() & " " & (Workbooks.Count - count)
    Set b = Workbooks.Open(path): Set w = b.Worksheets(1): Say "opened", Names(w) & Caught()
    w.Shapes("Button 1").Delete: Say "button deleted", Names(w) & w.Shapes.Count & " " & Caught()
    w.Shapes.AddShape msoShapeRectangle, 10, 120, 30, 20: Say "a new shape", Names(w) & Caught()
    w.Buttons.Add 50, 120, 30, 20: Say "a new button", Names(w) & Caught()
    w.ChartObjects(1).BringToFront: Say "chart to the front", Names(w) & Caught()
    b.NewWindow: Say "two windows", b.Windows.Count & " " & Caught()
    result = b.Windows(2).Close(False): Say "close one of two", CStr(result) & " " & b.Windows.Count & " " & Caught()
    result = b.Windows(1).Close(True): Say "close and save", CStr(result) & " " & Caught() & " " & (Workbooks.Count - count)
    Set b = Workbooks.Open(path): Set w = b.Worksheets(1): Say "opened again", Names(w) & Caught()
    w.Range("A1").Value = "lost"
    result = b.Windows(1).Close(False): Say "close without saving", CStr(result) & " " & Caught() & " " & (Workbooks.Count - count)
    Set b = Workbooks.Open(path): Say "not saved", TypeName(b.Worksheets(1).Range("A1").Value) & " " & Caught()
    b.Close False: Kill path
End Sub

Private Sub Pasted()
    Dim kind As Variant
    On Error Resume Next
    For Each kind In Array("Text", "Unicode Text", "CSV", "HTML", "nothing like this")
        s.Range("F1:J10").Clear
        s.Range("D1").Value = 1.234: s.Range("D1").NumberFormat = "0.0": s.Range("D1").Font.Bold = True: s.Range("E1").Formula = "=D1*2"
        s.Range("D1:E1").Copy: s.Range("G2").Select: Err.Clear
        s.PasteSpecial Format:=kind: Say "PasteSpecial " & kind, Caught()
        Say "PasteSpecial " & kind & ", cells", s.Range("G2").Formula & " | " & s.Range("H2").Formula & " | " & s.Range("G2").Font.Bold & " | " & s.Range("G2").NumberFormat & " | " & Selection.Address & " | " & Application.CutCopyMode & " " & Caught()
        Application.CutCopyMode = False
    Next kind
    Err.Clear: s.PasteSpecial Format:="Text": Say "PasteSpecial after the marks ended", Caught()
End Sub

Public Sub AskReal14()
    Application.ScreenUpdating = False: Application.DisplayAlerts = False
    Open ThisWorkbook.Path & Application.PathSeparator & "real-macros-14.tsv" For Output As #9
    Set s = ThisWorkbook.Worksheets.Add: s.Name = "Data"
    s.Range("A1").Value = 7: s.Range("A2").Value = 8
    Texts
    Axes
    Pasted
    Windowed
    Close #9
    Application.DisplayAlerts = True: Application.ScreenUpdating = True
End Sub
