Option Explicit
' What conditional formats answer and what changing one of their parts does to the others (dc-3zb90). Save a new macro
' workbook in a folder of its own, import this module and run AskConditions. Every line catches its own error. The
' answers go to cond-format-questions.tsv beside the workbook; the dna_chart files there, PDF pages of
' charts, are part of the answers.
Private w As Worksheet, b As Workbook, d As Object, story As String, r As String

Private Sub Say(ByVal what As String, ByVal value As String)
 Print #8, story & vbTab & what & vbTab & value
End Sub
Private Function Get1(ByVal o As Object, ByVal member As String) As String
 Dim v
 On Error GoTo No
 If TypeName(o) = "Nothing" Then Get1 = "nothing": Exit Function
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
Private Function Paint(ByVal o As Object) As String
 Paint = Many(o, "Color", "ColorIndex", "ThemeColor", "TintAndShade")
End Function
Private Sub Bar(ByVal when_ As String)
 Say when_ & " bar", Many(d, "BarFillType", "AxisPosition", "Direction", "PercentMin", "PercentMax", "ShowValue", "Formula", "Priority", "StopIfTrue", "PTCondition", "ScopeType")
 Say when_ & " ends", Many(Part(d, "MinPoint"), "Type", "Value") & Many(Part(d, "MaxPoint"), "Type", "Value")
 Say when_ & " BarColor", Paint(Part(d, "BarColor"))
 Say when_ & " AxisColor", Paint(Part(d, "AxisColor"))
 Say when_ & " border", Get1(Part(d, "BarBorder"), "Type") & " " & Paint(Part(Part(d, "BarBorder"), "Color"))
 Say when_ & " negative", Many(Part(d, "NegativeBarFormat"), "ColorType", "BorderColorType") & Paint(Part(Part(d, "NegativeBarFormat"), "Color")) & " line " & Paint(Part(Part(d, "NegativeBarFormat"), "BorderColor"))
End Sub
Private Sub Do1(ByVal o As Object, ByVal member As String, ByVal value)
 On Error Resume Next
 CallByName o, member, VbLet, value
 Say member & " = " & value, IIf(Err.Number = 0, "ok", "error " & Err.Number & " " & Err.Description)
End Sub
Private Sub Fresh(ByVal name As String)
 story = name
 If Not b Is Nothing Then Application.DisplayAlerts = False: b.Close False: Application.DisplayAlerts = True
 Set b = Workbooks.Add(xlWBATWorksheet): Set w = b.Worksheets(1): w.Name = "Data"
 w.Range("A1:A6").Value = Application.Transpose(Array(-4, 1, 3, 5, 9, 12)): w.Range("F1").Value = 2: w.Range("F2").Value = 9
End Sub
Private Sub FreshBar(ByVal name As String)
 Fresh name: Set d = w.Range("A1:A6").FormatConditions.AddDatabar
End Sub

Public Sub AskConditions()
 Dim v, c As Object, i, p As String
 If ThisWorkbook.Path = "" Then Err.Raise 5, , "Save this workbook in a folder of its own first."
 On Error Resume Next
 Open ThisWorkbook.Path & "\cond-format-questions.tsv" For Output As #8
 Print #8, "story" & vbTab & "what" & vbTab & "Excel " & Application.Version & "." & Application.Build & " " & Application.International(xlCountrySetting)
 FreshBar "new": Bar "new"
 For Each v In Array(0, 1, 2): FreshBar "fill " & v: Do1 d, "BarFillType", v: Bar "then": Next
 For Each v In Array(0, 1, 2, 3): FreshBar "axis " & v: Do1 d, "AxisPosition", v: Bar "then": Next
 For Each v In Array(0, 1): FreshBar "border " & v: Do1 d.BarBorder, "Type", v: Bar "then": Do1 d.BarBorder, "Type", 0: Bar "off": Next
 For Each v In Array(0, 1): FreshBar "negative " & v: Do1 d.NegativeBarFormat, "ColorType", v: Bar "then": Next
 For Each v In Array(0, 1): FreshBar "negative line " & v: Do1 d.NegativeBarFormat, "BorderColorType", v: Bar "then": Next
 FreshBar "negative line with border": Do1 d.BarBorder, "Type", 1: Do1 d.NegativeBarFormat, "BorderColorType", 0: Bar "then"
 FreshBar "axis color": Do1 Part(d, "AxisColor"), "Color", 255: Bar "then"
 FreshBar "negative color": Do1 Part(Part(d, "NegativeBarFormat"), "Color"), "Color", 65280: Bar "then"
 FreshBar "negative line color": Do1 Part(Part(d, "NegativeBarFormat"), "BorderColor"), "Color", 65280: Bar "then"
 FreshBar "border color": Do1 Part(Part(d, "BarBorder"), "Color"), "Color", 65280: Bar "then"
 For Each v In Array(-5002, -5003, -5004, 1): FreshBar "direction " & v: Do1 d, "Direction", v: Bar "then": Next
 FreshBar "lengths": Do1 d, "PercentMin", 20: Do1 d, "PercentMax", 80: Do1 d, "PercentMin", 90: Do1 d, "PercentMax", 101: Do1 d, "PercentMin", -1: Bar "then"
 FreshBar "bar theme": Do1 d.BarColor, "ThemeColor", 5: Do1 d.BarColor, "TintAndShade", 0.4: Bar "then": Do1 d.BarColor, "ThemeColor", 13: Do1 d.BarColor, "ThemeColor", 0: Do1 d.BarColor, "TintAndShade", 2: Do1 d.BarColor, "Color", 255: Bar "colored"
 FreshBar "bar index": Do1 d.BarColor, "ColorIndex", 3: Bar "then": Do1 d.BarColor, "ColorIndex", 57: Do1 d.BarColor, "ColorIndex", -4105
 For Each v In Array("0|5", "0|=$F$1", "0|=F1", "0|abc", "1|", "1|7", "2|", "3|30", "3|130", "3|=$F$1", "4|=$F$1", "4|=$F$1*2", "4|5", "5|10", "5|=$F$1", "6|", "7|", "8|", "-1|")
  FreshBar "low " & v
  On Error Resume Next
  If Split(v, "|")(1) = "" Then d.MinPoint.Modify CLng(Split(v, "|")(0)) Else d.MinPoint.Modify CLng(Split(v, "|")(0)), Split(v, "|")(1)
  Say "Modify", IIf(Err.Number = 0, "ok", "error " & Err.Number & " " & Err.Description)
  Err.Clear
  Bar "then"
 Next
 FreshBar "owners"
 Say "parents", TypeName(d.BarColor.Parent) & " " & TypeName(d.AxisColor.Parent) & " " & TypeName(d.BarBorder.Parent) & " " & TypeName(d.BarBorder.Color.Parent) & " " & TypeName(d.NegativeBarFormat.Parent) & " " & TypeName(d.MinPoint.Parent)
 ' Saved and opened again.
 p = ThisWorkbook.Path & "\dna_bars.xlsx"
 FreshBar "saved": d.BarFillType = 0: d.AxisPosition = 1: d.MinPoint.Modify 6: d.MaxPoint.Modify 4, "=$F$1": d.BarBorder.Type = 1: w.Rows("1:2").Insert
 Bar "before": Application.DisplayAlerts = False: b.SaveAs p, 51: b.Close False: Application.DisplayAlerts = True
 Set b = Workbooks.Open(p): Set w = b.Worksheets(1): Set d = w.Range("A3").FormatConditions(1): Bar "opened"
 ' Color scales.
 For Each i In Array(2, 3)
  Fresh "scale " & i: Set d = w.Range("A1:A6").FormatConditions.AddColorScale(i)
  For Each v In d.ColorScaleCriteria: Say "criterion " & v.Index, Many(v, "Type", "Value") & Paint(v.FormatColor): Next
  Say "scale", Many(d, "Formula", "Type", "Priority", "StopIfTrue", "PTCondition", "ScopeType")
  Do1 d.ColorScaleCriteria(1).FormatColor, "ThemeColor", 5: Do1 d.ColorScaleCriteria(1).FormatColor, "TintAndShade", -0.25: Say "themed", Paint(d.ColorScaleCriteria(1).FormatColor)
  Do1 d.ColorScaleCriteria(1), "Type", 4: Say "now", Many(d.ColorScaleCriteria(1), "Type", "Value"): Do1 d.ColorScaleCriteria(1), "Value", "=$F$1": Say "now", Many(d.ColorScaleCriteria(1), "Type", "Value")
  Do1 d.ColorScaleCriteria(2), "Type", 0: Do1 d.ColorScaleCriteria(2), "Value", "=$F$2": Say "now", Many(d.ColorScaleCriteria(2), "Type", "Value"): Do1 d.ColorScaleCriteria(2), "Value", 7: Say "now", Many(d.ColorScaleCriteria(2), "Type", "Value")
  Do1 d.ColorScaleCriteria(1), "Type", 6: Do1 d.ColorScaleCriteria(1), "Type", 2: Do1 d.ColorScaleCriteria(2), "Type", 1
 Next
 ' Icons.
 Fresh "icons": Set d = w.Range("A1:A6").FormatConditions.AddIconSetCondition
 For Each i In Array(0, 1, 5, 6, 17, 18, 20)
  On Error Resume Next
  If i > 0 Then d.IconSet = b.IconSets(i)
  If Err.Number <> 0 Then Say "set " & i, "error " & Err.Number & " " & Err.Description
  Err.Clear
  r = "": For Each v In d.IconCriteria: r = r & Many(v, "Index", "Type", "Value", "Operator", "Icon"): Next: Say "criteria of " & i, r
 Next
 Say "icons", Many(d, "Formula", "PercentileValues", "ReverseOrder", "ShowIconOnly", "Type")
 ' Dates.
 For Each i In Array(0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, -1)
  Fresh "period " & i
  On Error Resume Next
  Set d = Nothing: Set d = w.Range("B3:B9").FormatConditions.Add(Type:=11, DateOperator:=i)
  Say "Add", IIf(Err.Number = 0, "ok", "error " & Err.Number & " " & Err.Description): Err.Clear
  Err.Clear
  If Not d Is Nothing Then Say "rule", Many(d, "Type", "DateOperator", "Formula1", "Formula2", "Operator", "Text", "TextOperator", "ScopeType", "PTCondition")
 Next
 Fresh "period changed": Set d = w.Range("B3:B9").FormatConditions.Add(Type:=11, DateOperator:=0): d.Interior.Color = 255: Do1 d, "DateOperator", 6: Say "rule", Many(d, "Type", "DateOperator", "Formula1", "Priority") & Hex(d.Interior.Color): Do1 d, "DateOperator", 12: Do1 d, "Text", "a": Do1 d, "TextOperator", 1
 ' Text.
 For Each i In Array(0, 1, 2, 3)
  Fresh "text " & i: Set d = w.Range("B3:B9").FormatConditions.Add(Type:=9, String:="a""b", TextOperator:=i): d.Interior.Color = 255
  Say "rule", Many(d, "Type", "Text", "TextOperator", "Formula1", "Operator", "DateOperator")
  Do1 d, "Text", "zz": Say "then", Many(d, "Text", "TextOperator", "Formula1") & Hex(d.Interior.Color): Do1 d, "TextOperator", 3 - i: Say "then", Many(d, "Text", "TextOperator", "Formula1"): Do1 d, "Text", "": Say "then", Many(d, "Text", "Formula1"): Do1 d, "Text", "=B1": Say "then", Many(d, "Text", "Formula1"): Do1 d, "DateOperator", 1
 Next
 ' Modify.
 For Each i In Array(1, 2, 3, 4, 5, 6, 8, 9, 10, 11, 12, 13, 16, 17)
  Fresh "Modify to " & i
  w.Range("A1:A6").FormatConditions.Add 2, , "=A1>100"
  Set d = w.Range("A1:A6").FormatConditions.Add(2, , "=A1>1"): d.Interior.Color = 255: d.Font.Bold = True: d.StopIfTrue = False: d.SetFirstPriority
  On Error Resume Next
  If i = 1 Then
   d.Modify 1, 1, "=1", "=5"
  ElseIf i = 2 Then
   d.Modify 2, , "=A1<4"
  Else
   d.Modify i, 0, "=3", "=7"
  End If
  Say "Modify", IIf(Err.Number = 0, "ok", "error " & Err.Number & " " & Err.Description): Err.Clear
  Err.Clear
  Say "held", TypeName(d) & " " & Many(d, "Type", "Operator", "Formula1", "Formula2", "Priority", "StopIfTrue") & Get1(Part(d, "Interior"), "Color") & Get1(Part(d, "Font"), "Bold")
  Set c = w.Range("A1").FormatConditions(1): Say "first", TypeName(c) & " " & Many(c, "Type", "Priority") & Get1(Part(c, "Interior"), "Color") & " of " & w.Range("A1").FormatConditions.Count
 Next
 Fresh "scope": Set d = w.Range("A1:A6").FormatConditions.AddTop10
 Say "top", Many(d, "ScopeType", "PTCondition", "CalcFor", "Rank", "Percent", "TopBottom"): Do1 d, "ScopeType", 0: Do1 d, "ScopeType", 1: Do1 d, "ScopeType", 5: Do1 d, "CalcFor", 0
 Close #8
 Application.DisplayAlerts = False: b.Close False: Application.DisplayAlerts = True
End Sub
