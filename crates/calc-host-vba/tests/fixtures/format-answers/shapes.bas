Option Explicit
' What the style presets of shapes and lines are made of, and what glow, soft edges, reflections and 3-D settings answer
' (dc-3zb90). Save a new macro workbook in a folder of its own, import this module and run AskShapeStyles. The answers are
' two files beside the workbook: shape-style-questions.tsv and shape-styles.xlsx, which holds the shapes themselves.
Private w As Worksheet, b As Workbook, story As String

Private Sub Say(ByVal what As String, ByVal value As String)
 Print #8, story & vbTab & what & vbTab & value
End Sub
Private Function Get1(ByVal o As Object, ByVal member As String) As String
 Dim v
 On Error GoTo No
 If o Is Nothing Then Get1 = "nothing": Exit Function
 v = CallByName(o, member, VbGet)
 If IsNull(v) Then
  Get1 = "Null"
 ElseIf IsEmpty(v) Then
  Get1 = "Empty"
 Else
  Get1 = TypeName(v) & " " & v
 End If
 Exit Function
No: Get1 = "error " & Err.Number & " " & Err.Description
End Function
Private Function Part(ByVal o As Object, ByVal member As String) As Object
 On Error Resume Next
 Set Part = CallByName(o, member, VbGet)
 If Err.Number <> 0 Then Say member, "error " & Err.Number & " " & Err.Description
End Function
Private Function Many(ByVal o As Object, ParamArray members()) As String
 Dim m: For Each m In members: Many = Many & m & "=" & Get1(o, m) & "; ": Next
End Function
Private Sub Do1(ByVal o As Object, ByVal member As String, ByVal value)
 On Error Resume Next
 If o Is Nothing Then Say member & " = " & value, "nothing": Exit Sub
 CallByName o, member, VbLet, value
 Say member & " = " & value, IIf(Err.Number = 0, "ok", "error " & Err.Number & " " & Err.Description)
End Sub
Private Function Box(ByVal i As Long) As Shape
 Set Box = w.Shapes.AddShape(msoShapeRectangle, 10 + ((i - 1) Mod 7) * 90, 10 + ((i - 1) \ 7) * 45, 80, 35)
 Box.Name = story & " " & i: Box.TextFrame2.TextRange.Text = "" & i
End Function
Private Sub Looks(ByVal what As String, ByVal s As Shape)
 On Error Resume Next
 Say what & " style", Many(s, "ShapeStyle", "BackgroundStyle")
 Say what & " fill", Many(s.Fill, "Visible", "Type", "Transparency", "GradientColorType") & Many(s.Fill.ForeColor, "RGB", "ObjectThemeColor", "TintAndShade", "Brightness", "Type")
 Say what & " line", Many(s.Line, "Visible", "Weight", "DashStyle") & Many(s.Line.ForeColor, "RGB", "ObjectThemeColor", "TintAndShade", "Brightness")
 Say what & " text", Many(s.TextFrame2.TextRange.Font.Fill.ForeColor, "RGB", "ObjectThemeColor")
 Say what & " shadow", Many(s.Shadow, "Visible", "Type", "Style", "Blur", "OffsetX", "OffsetY", "Size", "Transparency") & Many(s.Shadow.ForeColor, "RGB")
 Say what & " effects", "glow " & Many(s.Glow, "Radius", "Transparency") & "edge " & Many(s.SoftEdge, "Type", "Radius") & "reflection " & Many(s.Reflection, "Type", "Transparency", "Size", "Offset", "Blur")
End Sub
Private Sub Deep(ByVal what As String, ByVal s As Shape)
 Say what & " 3-D", Many(s.ThreeD, "Visible", "BevelTopType", "BevelTopInset", "BevelTopDepth", "BevelBottomType", "BevelBottomInset", "BevelBottomDepth", "Depth", "ExtrusionColorType", "ContourWidth", "PresetMaterial", "PresetLighting", "PresetLightingDirection", "LightAngle", "PresetCamera", "Perspective", "FieldOfView", "RotationX", "RotationY", "RotationZ", "Z", "PresetThreeDFormat", "PresetExtrusionDirection", "ProjectText")
End Sub
Private Sub Sheet1(ByVal name As String)
 story = name: Set w = b.Worksheets.Add(After:=b.Worksheets(b.Worksheets.Count)): w.Name = name
End Sub

Public Sub AskShapeStyles()
 Dim i As Long, s As Shape, t As Shape, v
 If ThisWorkbook.Path = "" Then Err.Raise 5, , "Save this workbook in a folder of its own first."
 Open ThisWorkbook.Path & "\shape-style-questions.tsv" For Output As #8
 Print #8, "story" & vbTab & "what" & vbTab & "Excel " & Application.Version & "." & Application.Build & " " & Application.International(xlCountrySetting)
 On Error Resume Next
 Set b = Workbooks.Add(xlWBATWorksheet)
 Sheet1 "styles": For i = 1 To 77: Set s = Box(i): Do1 s, "ShapeStyle", i: Looks "" & i, s: Next
 Set s = Box(78): Looks "new", s: Do1 s, "ShapeStyle", 0: Do1 s, "ShapeStyle", 78: Do1 s, "ShapeStyle", -2: Do1 s, "ShapeStyle", 10001: Looks "after wrong numbers", s
 Sheet1 "own": Set s = Box(1): s.Fill.ForeColor.RGB = 255: Looks "own fill", s: Do1 s, "ShapeStyle", 9: Looks "own fill, then a style", s
 Set s = Box(2): Do1 s, "ShapeStyle", 9: s.Fill.ForeColor.RGB = 255: Looks "a style, then own fill", s
 Set s = Box(3): s.Shadow.Visible = msoTrue: Do1 s, "ShapeStyle", 9: Looks "own shadow, then a style", s
 Sheet1 "backgrounds": For i = 1 To 12: Set s = Box(i): Do1 s, "BackgroundStyle", i: Looks "" & i, s: Next
 Sheet1 "lines": For i = 1 To 42: Set s = w.Shapes.AddConnector(msoConnectorStraight, 10 + ((i - 1) Mod 7) * 90, 10 + ((i - 1) \ 7) * 45, 80 + ((i - 1) Mod 7) * 90, 30 + ((i - 1) \ 7) * 45): s.Name = "line " & i
  If i > 1 Then Do1 s, "ShapeStyle", 10000 + i - 1
  Say "" & i, Many(s, "ShapeStyle") & Many(s.Line, "Weight", "DashStyle", "BeginArrowheadStyle", "EndArrowheadStyle") & Many(s.Line.ForeColor, "RGB", "ObjectThemeColor", "Brightness") & Many(s.Shadow, "Visible", "Blur"): Next
 Sheet1 "glow": For i = 1 To 5: Set s = Box(i): Next
 Set s = w.Shapes(1): Looks "none", s: Say "color", Many(s.Glow.Color, "RGB", "ObjectThemeColor", "Type")
 Set s = w.Shapes(2): Do1 s.Glow, "Radius", 8: Looks "8", s: Say "color", Many(s.Glow.Color, "RGB", "ObjectThemeColor", "TintAndShade", "Brightness")
 Set s = w.Shapes(3): Do1 s.Glow.Color, "RGB", 255: Do1 s.Glow, "Transparency", 0.4: Looks "color first", s: Do1 s.Glow, "Radius", 11: Looks "color first, then 11", s: Say "color", Many(s.Glow.Color, "RGB", "ObjectThemeColor")
 Set s = w.Shapes(4): Do1 s.Glow, "Radius", 18: Do1 s.Glow.Color, "ObjectThemeColor", 6: Do1 s.Glow, "Transparency", 0.6: Looks "theme color", s: Do1 s.Glow, "Radius", 0: Looks "off", s
 Set s = w.Shapes(5): Do1 s.Glow, "Radius", -1: Do1 s.Glow, "Radius", 200: Do1 s.Glow, "Transparency", 2: Looks "wrong numbers", s
 Sheet1 "edges": For i = 1 To 7: Set s = Box(i): Do1 s.SoftEdge, "Type", i - 1: Looks "" & i - 1, s: Next
 Set s = Box(8): Do1 s.SoftEdge, "Radius", 7: Looks "radius 7", s: Do1 s.SoftEdge, "Radius", 0: Looks "radius 0", s: Do1 s.SoftEdge, "Type", 9: Do1 s.SoftEdge, "Radius", 200: Looks "wrong", s
 Sheet1 "reflections": For i = 1 To 10: Set s = Box(i): Do1 s.Reflection, "Type", i - 1: Looks "" & i - 1, s: Next
 Set s = Box(11): Do1 s.Reflection, "Size", 50: Do1 s.Reflection, "Transparency", 0.5: Do1 s.Reflection, "Offset", 4: Do1 s.Reflection, "Blur", 2: Looks "by numbers", s
 Sheet1 "picked up": Set s = Box(1): s.ShapeStyle = 12: s.Fill.ForeColor.RGB = 255: s.Line.Weight = 4: s.TextFrame2.TextRange.Font.Bold = msoTrue: Set t = Box(2)
 s.PickUp: Say "PickUp", "error " & Err.Number & " " & Err.Description: Err.Clear: t.Apply: Say "Apply", "error " & Err.Number & " " & Err.Description: Err.Clear: Looks "applied", t: Say "applied bold", Get1(t.TextFrame2.TextRange.Font, "Bold")
 b.Close False
 Close #8
End Sub
