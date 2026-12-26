Attribute VB_Name = "ConnectorQuestions"
Option Explicit
Private n As Integer
Private told As String
Private failure As String

' Ends and kinds of connectors, points of freeform shapes, checkboxes in cells, more of DisplayFormat, and the names of all
' built-in styles. Run AskConnectors in a saved, macro-enabled workbook. Answers go to connector-questions.tsv beside it.
Public Sub AskConnectors()
    n = FreeFile
    Open ThisWorkbook.path & Application.PathSeparator & "connector-questions.tsv" For Output As #n
    Application.DisplayAlerts = False
    AskEnds
    AskPoints
    AskCheckboxes
    AskShown
    AskStyleNames
    Close #n
    Application.DisplayAlerts = True
End Sub

Private Sub AskEnds()
    Dim b As Workbook, s As Worksheet, a As Shape, z As Shape, c As Shape, o As Shape, i As Long
    Set b = Workbooks.Add: Set s = b.Worksheets(1)
    On Error Resume Next
    Set a = s.Shapes.AddShape(1, 20, 20, 60, 40)
    Set z = s.Shapes.AddShape(1, 200, 120, 60, 40)
    For i = 1 To 3
        Err.Clear: Set c = Nothing: Set c = s.Shapes.AddConnector(i, 10, 10, 50, 60)
        told = "": told = c.ConnectorFormat.Type & " " & c.AutoShapeType & " " & c.Type & " " & c.Connector & " " & Place(c): Say "AddConnector " & i, told
    Next i
    Err.Clear: Set c = Nothing: Set c = s.Shapes.AddConnector(4, 10, 10, 50, 60): Say "AddConnector 4", TypeName(c)
    Set c = s.Shapes.AddConnector(1, 10, 10, 50, 60)
    Say "Ends of a new one", Ends(c)
    Err.Clear: c.ConnectorFormat.BeginConnect a, 1: Say "BeginConnect", Ends(c) & " " & Place(c)
    Err.Clear: c.ConnectorFormat.EndConnect z, 3: Say "EndConnect", Ends(c) & " " & Place(c)
    Err.Clear: c.RerouteConnections: Say "RerouteConnections", Ends(c) & " " & Place(c)
    For i = 2 To 3
        Err.Clear: c.ConnectorFormat.Type = i: told = "": told = c.ConnectorFormat.Type & " " & Place(c) & " " & c.Adjustments.Count: Say "Type = " & i, told
        told = "": told = c.Adjustments(1): Say "Its adjustment", told
    Next i
    Err.Clear: c.ConnectorFormat.Type = 1: told = "": told = c.ConnectorFormat.Type & " " & Place(c) & " " & c.Adjustments.Count: Say "Type = 1", told
    Err.Clear: c.ConnectorFormat.Type = 4: told = "": told = c.ConnectorFormat.Type: Say "Type = 4", told
    Err.Clear: c.ConnectorFormat.Type = 0: told = "": told = c.ConnectorFormat.Type: Say "Type = 0", told
    Err.Clear: c.ConnectorFormat.BeginDisconnect: Say "BeginDisconnect", Ends(c) & " " & Place(c)
    Err.Clear: c.ConnectorFormat.BeginDisconnect: Say "BeginDisconnect again", Ends(c)
    Err.Clear: c.RerouteConnections: Say "RerouteConnections with one end", Ends(c) & " " & Place(c)
    Err.Clear: a.Left = 40: Say "The shape let go moves", Place(c)
    Err.Clear: z.Left = 220: Say "The other shape moves", Place(c)
    Err.Clear: c.ConnectorFormat.EndDisconnect: Say "EndDisconnect", Ends(c) & " " & Place(c)
    ' On a shape: all its connectors.
    c.ConnectorFormat.BeginConnect a, 2: c.ConnectorFormat.EndConnect z, 4
    Err.Clear: a.RerouteConnections: Say "RerouteConnections of a shape", Ends(c) & " " & Place(c)
    ' Shapes with other sites, above each other and beside each other.
    Set o = s.Shapes.AddShape(9, 20, 300, 50, 50)
    c.ConnectorFormat.BeginConnect a, 1: c.ConnectorFormat.EndConnect o, 1
    Err.Clear: c.RerouteConnections: Say "Rerouted, one above the other", Ends(c) & " " & Place(c)
    a.Left = 200: a.Top = 300
    Err.Clear: c.RerouteConnections: Say "Rerouted, side by side", Ends(c) & " " & Place(c)
    a.Left = 20: a.Top = 300: a.Width = 50: a.Height = 50
    Err.Clear: c.RerouteConnections: Say "Rerouted, one on the other", Ends(c) & " " & Place(c)
    Err.Clear: told = "": told = a.ConnectorFormat.Type: Say "ConnectorFormat of a shape", told
    Err.Clear: z.RerouteConnections: Say "RerouteConnections without connectors", "done"
    Err.Clear: s.Shapes.AddLine(1, 1, 50, 50).ConnectorFormat.BeginConnect a, 1: Say "A line", s.Shapes(s.Shapes.Count).ConnectorFormat.BeginConnected & " " & s.Shapes(s.Shapes.Count).ConnectorFormat.Type
    b.Close False
End Sub

Private Sub AskPoints()
    Dim b As Workbook, s As Worksheet, f As FreeformBuilder, p As Shape, q As Shape, i As Long
    Set b = Workbooks.Add: Set s = b.Worksheets(1)
    On Error Resume Next
    Set p = Polygon(s, True): Say "A closed shape", Dots(p)
    Err.Clear: p.Nodes.SetPosition 2, 150, 20: Say "SetPosition", Dots(p)
    Err.Clear: p.Nodes.SetPosition 1, 30, 40: Say "SetPosition of the first", Dots(p)
    Err.Clear: p.Nodes.SetPosition 9, 30, 40: Say "SetPosition of none", Dots(p)
    Err.Clear: p.Nodes.Insert 2, 0, 0, 120, 60: Say "Insert", Dots(p)
    Err.Clear: p.Nodes.Insert 1, 0, 0, 60, 30: Say "Insert after the first", Dots(p)
    Err.Clear: p.Nodes.Insert p.Nodes.Count, 0, 0, 20, 90: Say "Insert after the last", Dots(p)
    Err.Clear: p.Nodes.Delete 3: Say "Delete", Dots(p)
    Err.Clear: p.Nodes.Delete 1: Say "Delete the first", Dots(p)
    Err.Clear: p.Nodes.Delete p.Nodes.Count: Say "Delete the last", Dots(p)
    Err.Clear: p.Nodes.Delete 0: Say "Delete none", Dots(p)
    For i = 1 To 5
        Err.Clear: p.Nodes.Delete 1: Say "Delete down to nothing " & i, Dots(p)
    Next i
    Set p = Polygon(s, False): Say "An open line", Dots(p)
    Err.Clear: p.Nodes.Delete 1: Say "Delete its first", Dots(p)
    Err.Clear: p.Nodes.Insert p.Nodes.Count, 0, 0, 20, 150: Say "Insert at its end", Dots(p)
    Err.Clear: p.Nodes.SetPosition p.Nodes.Count, 5, 150: Say "SetPosition of its last", Dots(p)
    Err.Clear: p.Nodes.Insert 1, 1, 1, 60, 10, 70, 80, 90, 20: Say "Insert a curve", Dots(p)
    Err.Clear: p.Nodes.SetPosition 3, 80, 90: Say "SetPosition of a handle", Dots(p)
    Err.Clear: p.Nodes.Delete 4: Say "Delete a node of a curve", Dots(p)
    Set p = Polygon(s, False)
    Err.Clear: p.Nodes.Insert 1, 5, 0, 1, 1: Say "Insert of an unknown kind", Dots(p)
    Set p = Polygon(s, True): p.Width = p.Width * 2: Say "Twice as wide", Dots(p)
    Err.Clear: p.Nodes.SetPosition 2, 150, 20: Say "SetPosition then", Dots(p)
    p.Top = 200: p.Rotation = 90: Err.Clear: p.Nodes.SetPosition 2, 100, 230: Say "SetPosition turned", Dots(p)
    Err.Clear: Set q = s.Shapes.AddShape(1, 10, 10, 40, 40): told = "": told = q.Nodes.Count: Say "Nodes of a rectangle", told
    b.Close False
End Sub

Private Sub AskCheckboxes()
    Dim b As Workbook, s As Worksheet, k As Object, r As Object
    Set b = Workbooks.Add: Set s = b.Worksheets(1)
    On Error Resume Next
    Set r = s.Range("B2:B4")
    Err.Clear: Set k = Nothing: Set k = r.CellControl: Say "CellControl", TypeName(k) & " " & TypeName(k.Parent)
    Err.Clear: told = "": told = Plain(k.Type): Say "Type of none", told
    s.Range("B3").Value = "x": s.Range("B4").Value = True
    Err.Clear: k.SetCheckbox: told = "": told = Plain(k.Type): Say "SetCheckbox", told
    told = Cells3(s): Say "The values then", told
    Err.Clear: told = "": told = Plain(s.Range("B1:B4").CellControl.Type): Say "Type of some", told
    Err.Clear: told = "": told = Plain(s.Range("B2").NumberFormat) & " " & s.Range("B2").Text: Say "Format and text", told
    s.Range("B2").Value = True: s.Range("B2").ClearContents: told = "": told = Plain(s.Range("B2").CellControl.Type) & " " & Plain(s.Range("B2").Value): Say "ClearContents", told
    s.Range("B3").Value = False
    Err.Clear: r.RemoveControls: told = "": told = Plain(k.Type) & " " & Cells3(s): Say "RemoveControls", told
    Err.Clear: k.SetCheckbox: s.Range("B2:B4").ClearFormats: told = "": told = Plain(k.Type) & " " & Cells3(s): Say "ClearFormats", told
    Err.Clear: k.SetCheckbox: s.Range("B2:B4").Clear: told = "": told = Plain(k.Type) & " " & Cells3(s): Say "Clear", told
    k.SetCheckbox: s.Range("B2").Copy s.Range("D2"): told = "": told = Plain(s.Range("D2").CellControl.Type) & " " & Plain(s.Range("D2").Value): Say "Copy", told
    s.Protect
    Err.Clear: s.Range("F1").CellControl.SetCheckbox: told = "": told = Plain(s.Range("F1").CellControl.Type): Say "SetCheckbox on a protected sheet", told
    Err.Clear: s.Range("B2").RemoveControls: told = "": told = Plain(s.Range("B2").CellControl.Type): Say "RemoveControls on a protected sheet", told
    b.Close False
End Sub

Private Sub AskShown()
    Dim b As Workbook, s As Worksheet, d As DisplayFormat
    Set b = Workbooks.Add: Set s = b.Worksheets(1)
    On Error Resume Next
    s.Range("A1").Value = 1.5: s.Range("A1").NumberFormat = "0.00": s.Range("A1").HorizontalAlignment = -4131: s.Range("A1").IndentLevel = 2
    s.Range("A1").Orientation = 45: s.Range("A1").ShrinkToFit = True: s.Range("A1").FormulaHidden = True
    s.Range("B1:C1").Merge
    Set d = s.Range("A1").DisplayFormat
    told = "": told = Plain(d.IndentLevel) & " " & Plain(d.Orientation) & " " & Plain(d.ShrinkToFit) & " " & Plain(d.FormulaHidden) & " " & Plain(d.AddIndent) & " " & Plain(d.ReadingOrder) & " " & Plain(d.MergeCells) & " " & Plain(d.NumberFormatLocal): Say "DisplayFormat", told
    told = "": told = Plain(s.Range("B1").DisplayFormat.MergeCells) & " " & Plain(s.Range("A1:B1").DisplayFormat.MergeCells) & " " & Plain(s.Range("A1:B1").DisplayFormat.IndentLevel): Say "Of merged and mixed cells", told
    Err.Clear: told = "": told = d.Characters.Text & " " & d.Characters(1, 1).Font.Bold: Say "Characters", told
    s.Range("A3").FormatConditions.Add(2, , "=TRUE").Font.Bold = True
    told = "": told = Plain(s.Range("A3").DisplayFormat.Font.Bold) & " " & Plain(s.Range("A3").FormatConditions(1).Font.Bold) & " " & Plain(s.Range("A3").FormatConditions(1).Font.FontStyle): Say "A bold rule", told
    s.Range("A3").FormatConditions(1).Font.Italic = False
    told = "": told = Plain(s.Range("A3").DisplayFormat.Font.Bold) & " " & Plain(s.Range("A3").FormatConditions(1).Font.Bold) & " " & Plain(s.Range("A3").FormatConditions(1).Font.Italic): Say "A bold rule, not italic", told
    s.Range("A3").FormatConditions(1).Font.FontStyle = "Bold Italic"
    told = "": told = Plain(s.Range("A3").DisplayFormat.Font.Italic) & " " & Plain(s.Range("A3").FormatConditions(1).Font.Bold) & " " & Plain(s.Range("A3").FormatConditions(1).Font.Italic): Say "A bold italic rule", told
    b.Close False
End Sub

Private Sub AskStyleNames()
    Dim b As Workbook, i As Long, t As TableStyle, e As TableStyleElement
    Set b = Workbooks.Add
    On Error Resume Next
    For i = 144 To b.TableStyles.Count
        told = "": told = b.TableStyles(i).Name: Say "Style " & i, told
    Next i
    Set t = b.TableStyles.Add("Own"): Set e = t.TableStyleElements(5)
    Err.Clear: told = "": told = e.StripeSize: Say "StripeSize without a format", told
    e.Interior.Color = 255
    For i = 0 To 10
        Err.Clear: e.StripeSize = i: told = "": told = e.StripeSize: Say "StripeSize = " & i, told
    Next i
    Err.Clear: e.Clear: told = "": told = e.HasFormat: Say "Clear", told
    Err.Clear: e.Font.Bold = True: told = "": told = e.HasFormat & " " & Plain(e.Font.Bold): Say "Font.Bold of a part without a format", told
    Err.Clear: t.TableStyleElements(0).Borders(8).LineStyle = 1: told = "": told = Plain(t.TableStyleElements(0).Borders(8).LineStyle): Say "A border of a part without a format", told
    Err.Clear: Set t = Nothing: Set t = b.TableStyles("Own").Duplicate: told = "": told = t.Name: Say "Duplicate without a name", told
    Say "Its error", Trouble(b)
    b.DefaultTableStyle = "None such": b.Worksheets(1).Range("A1:B3").Value = 1
    told = "": told = "[" & b.Worksheets(1).ListObjects.Add(1, b.Worksheets(1).Range("A1:B3"), , 1).TableStyle & "]": Say "A table where the default is none", told
    b.Close False
End Sub

Private Function Trouble(ByVal b As Workbook) As String
    Dim t As TableStyle
    On Error Resume Next
    Set t = b.TableStyles("Own").Duplicate
    Trouble = Err.Number & " " & Err.Description
    Err.Clear
End Function

Private Function Polygon(ByVal s As Worksheet, ByVal closed As Boolean) As Shape
    Dim f As FreeformBuilder
    Set f = s.Shapes.BuildFreeform(0, 20, 30)
    f.AddNodes 0, 0, 100, 30
    f.AddNodes 0, 0, 100, 80
    f.AddNodes 0, 0, 50, 110
    If closed Then f.AddNodes 0, 0, 20, 30
    Set Polygon = f.ConvertToShape
End Function

Private Function Dots(ByVal p As Shape) As String
    Dim i As Long, v As Variant
    Caught
    On Error Resume Next
    Dots = p.Nodes.Count & ":"
    For i = 1 To p.Nodes.Count
        v = p.Nodes(i).Points
        Dots = Dots & " " & Round(v(1, 1), 1) & "," & Round(v(1, 2), 1) & IIf(p.Nodes(i).SegmentType = 1, "c", "")
    Next i
    Dots = Dots & " | " & Place(p)
    Err.Clear
End Function

Private Function Place(ByVal c As Shape) As String
    Caught
    On Error Resume Next
    Place = Round(c.Left, 1) & "," & Round(c.Top, 1) & " " & Round(c.Width, 1) & "x" & Round(c.Height, 1) & IIf(c.HorizontalFlip, " h", "") & IIf(c.VerticalFlip, " v", "")
    Err.Clear
End Function

Private Function Ends(ByVal c As Shape) As String
    Dim v As Variant
    Caught
    On Error Resume Next
    v = "-": v = c.ConnectorFormat.BeginConnected: Ends = v
    v = "-": v = c.ConnectorFormat.BeginConnectionSite: Ends = Ends & " " & v
    v = "-": v = c.ConnectorFormat.EndConnected: Ends = Ends & " " & v
    v = "-": v = c.ConnectorFormat.EndConnectionSite: Ends = Ends & " " & v
    Err.Clear
End Function

Private Function Cells3(ByVal s As Worksheet) As String
    Dim i As Long
    Caught
    On Error Resume Next
    For i = 2 To 4
        Cells3 = Cells3 & "[" & Plain(s.Cells(i, 2).Value) & "]"
    Next i
    Err.Clear
End Function

Private Function Plain(ByVal v As Variant) As String
    If IsNull(v) Then
        Plain = "Null"
    ElseIf IsEmpty(v) Then
        Plain = "Empty"
    Else
        Plain = CStr(v)
    End If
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
