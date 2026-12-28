Attribute VB_Name = "ShapeTextQuestions"
Option Explicit
' The text of shapes in parts: fonts, paragraphs, characters and runs (dc-3zb90).
' Save a new macro workbook in a folder of its own, import this module and run AskShapeText. Each question catches its own
' error. The answers go to shape-text-questions.tsv beside the workbook. shape-text-by-excel.xlsx is written, opened again
' and closed. No window needs an answer.
Private Sub Say(ByVal what As String, ByVal answer As String)
 Print #8, what & vbTab & Replace(Replace(Replace(answer, vbLf, "|"), vbCr, "^"), vbVerticalTab, "~")
End Sub

Private Function Caught() As String
 Caught = "error " & Err.Number & " " & Err.Description
End Function

Private Function Told(ByVal o As Object, ByVal member As String) As String
 Dim v: On Error Resume Next
 v = CallByName(o, member, VbGet)
 If Err.Number <> 0 Then
  Told = Caught()
 ElseIf IsNull(v) Then
  Told = "Null"
 Else
  Told = TypeName(v) & " " & CStr(v)
 End If
End Function

Private Sub Fonts(ByVal what As String, ByVal f As Object)
 Dim m, all As String
 For Each m In Array("Bold", "Italic", "Size", "Name", "NameAscii", "NameFarEast", "NameComplexScript", "NameOther", "UnderlineStyle", "Strike", "StrikeThrough", "DoubleStrikeThrough", "Caps", "Allcaps", "Smallcaps", "BaselineOffset", "Superscript", "Subscript", "Spacing", "Kerning")
  all = all & m & "=" & Told(f, CStr(m)) & "; "
 Next
 On Error Resume Next
 all = all & "RGB=" & f.Fill.ForeColor.RGB
 If Err.Number <> 0 Then all = all & Caught()
 Say what, all
End Sub

Private Sub Older(ByVal what As String, ByVal f As Object)
 Dim m, all As String
 For Each m In Array("Bold", "Italic", "Size", "Name", "Underline", "Strikethrough", "Superscript", "Subscript", "FontStyle", "Color")
  all = all & m & "=" & Told(f, CStr(m)) & "; "
 Next
 Say what, all
End Sub

Private Sub Paragraph(ByVal what As String, ByVal p As Object)
 Dim m, all As String
 For Each m In Array("Alignment", "BaselineAlignment", "FirstLineIndent", "LeftIndent", "RightIndent", "IndentLevel", "HangingPunctuation", "TextDirection", "SpaceWithin", "LineRuleWithin", "SpaceBefore", "LineRuleBefore", "SpaceAfter", "LineRuleAfter")
  all = all & m & "=" & Told(p, CStr(m)) & "; "
 Next
 Say what, all
End Sub

Private Sub Change(ByVal what As String, ByVal o As Object, ByVal member As String, ByVal value)
 Dim answer As String
 On Error Resume Next
 CallByName o, member, VbLet, value
 If Err.Number <> 0 Then answer = Caught() Else answer = "taken"
 Err.Clear
 Say what & "." & member & " = " & CStr(value), answer & ", then " & Told(o, member)
End Sub

Private Sub Part(ByVal what As String, ByVal r As Object)
 Say what, "Text=" & Told(r, "Text") & "; Start=" & Told(r, "Start") & "; Length=" & Told(r, "Length") & "; Count=" & Told(r, "Count")
End Sub

Private Function Box(ByVal w As Worksheet, ByVal text As String, ByVal top As Double) As Shape
 Set Box = w.Shapes.AddTextbox(msoTextOrientationHorizontal, 20, top, 260, 60)
 Box.TextFrame2.TextRange.Text = text
End Function

Public Sub AskShapeText()
 Dim b As Workbook, w As Worksheet, s As Shape, r As Object, t As Object, folder As String, v, i As Long
 folder = ThisWorkbook.Path & Application.PathSeparator
 Open folder & "shape-text-questions.tsv" For Output As #8 Len = 1
 On Error GoTo Trap
 Set b = Workbooks.Add(xlWBATWorksheet): Set w = b.Worksheets(1)
 Say "program", Application.Name & " " & Application.Version & " " & Application.Build

 ' --- a new shape and a new text box
 Set s = w.Shapes.AddShape(msoShapeRectangle, 20, 10, 200, 60)
 Fonts "empty shape", s.TextFrame2.TextRange.Font
 Paragraph "empty shape paragraph", s.TextFrame2.TextRange.ParagraphFormat
 Part "empty shape range", s.TextFrame2.TextRange
 s.TextFrame2.TextRange.Text = "Shape"
 Fonts "shape", s.TextFrame2.TextRange.Font
 Set s = Box(w, "Alpha beta gamma", 80): s.Name = "Box"
 Set t = s.TextFrame2.TextRange
 Fonts "box", t.Font
 Paragraph "box paragraph", t.ParagraphFormat

 ' --- parts by number
 Part "all", t
 Part "Characters()", t.Characters
 On Error Resume Next
 For Each v In Array(1, 7, 16, 17, 40, 0, -1, -2)
  Err.Clear: Set r = Nothing: Set r = t.Characters(v)
  If Err.Number <> 0 Then Say "Characters(" & v & ")", Caught() Else Part "Characters(" & v & ")", r
 Next
 For Each v In Array("1,5", "7,4", "12,50", "17,1", "0,3", "3,0", "3,-1", "-1,3", "20,2")
  Err.Clear: Set r = Nothing: Set r = t.Characters(CLng(Split(v, ",")(0)), CLng(Split(v, ",")(1)))
  If Err.Number <> 0 Then Say "Characters(" & v & ")", Caught() Else Part "Characters(" & v & ")", r
 Next
 Err.Clear: Part "Characters(7,4).Characters(2,2)", t.Characters(7, 4).Characters(2, 2)
 If Err.Number <> 0 Then Say "inner", Caught()
 Err.Clear: Part "Characters(7,4).Characters(3,9)", t.Characters(7, 4).Characters(3, 9)
 Err.Clear: Part "Characters(7,4).Item(2)", t.Characters(7, 4).Item(2)
 If Err.Number <> 0 Then Say "Item(2)", Caught()
 Err.Clear: Part "all.Item(1)", t.Item(1)
 If Err.Number <> 0 Then Say "all.Item(1)", Caught()
 Err.Clear: Part "all.Item(2)", t.Item(2)
 If Err.Number <> 0 Then Say "all.Item(2)", Caught()
 Err.Clear
 On Error GoTo Trap

 ' --- fonts of a part
 Change "Characters(1,5).Font", t.Characters(1, 5).Font, "Bold", msoTrue
 Fonts "bold part", t.Characters(1, 5).Font
 Fonts "part not bold", t.Characters(7, 4).Font
 Fonts "all, bold differs", t.Font
 Part "Runs", t.Runs
 For i = 1 To 3
  On Error Resume Next: Err.Clear
  Part "Runs(" & i & ")", t.Runs(i)
  If Err.Number <> 0 Then Say "Runs(" & i & ") failed", Caught()
  On Error GoTo Trap
 Next
 Change "Characters(7,4).Font", t.Characters(7, 4).Font, "Size", 18
 Change "Characters(7,4).Font", t.Characters(7, 4).Font, "Name", "Arial"
 Change "Characters(7,4).Font", t.Characters(7, 4).Font, "Italic", msoTrue
 t.Characters(7, 4).Font.Fill.ForeColor.RGB = RGB(255, 0, 0)
 Fonts "red part", t.Characters(7, 4).Font
 Fonts "all, much differs", t.Font
 Older "older, all", s.TextFrame.Characters.Font
 Older "older, part", s.TextFrame.Characters(7, 4).Font
 Older "older, two parts", s.TextFrame.Characters(4, 5).Font
 Say "older Characters(7).Text", Told(s.TextFrame.Characters(7), "Text") & "; Count=" & Told(s.TextFrame.Characters(7), "Count")
 Say "older Characters(7,4).Text", Told(s.TextFrame.Characters(7, 4), "Text") & "; Count=" & Told(s.TextFrame.Characters(7, 4), "Count")
 Say "older Characters(40,4).Text", Told(s.TextFrame.Characters(40, 4), "Text") & "; Count=" & Told(s.TextFrame.Characters(40, 4), "Count")
 Change "all.Font", t.Font, "Bold", msoTrue
 Fonts "all bold, the rest stays", t.Characters(7, 4).Font
 Change "all.Font", t.Font, "Size", 12
 Fonts "all 12 points, the rest stays", t.Characters(7, 4).Font
 For Each v In Array("Bold", "Italic", "Underline", "Strikethrough", "Superscript", "Subscript")
  Change "older Characters(12,5).Font", s.TextFrame.Characters(12, 5).Font, CStr(v), True
 Next
 Older "older last part", s.TextFrame.Characters(12, 5).Font
 Fonts "last part", t.Characters(12, 5).Font

 ' --- every setting of a font
 Set s = Box(w, "One two three", 160): s.Name = "Settings": Set t = s.TextFrame2.TextRange
 Set r = t.Characters(5, 3).Font
 For Each v In Array("Strike:1", "Strike:2", "Strike:0", "Strike:3", "StrikeThrough:-1", "DoubleStrikeThrough:-1", "DoubleStrikeThrough:0", "Caps:1", "Caps:2", "Caps:0", "Allcaps:-1", "Smallcaps:-1", "Smallcaps:0", "BaselineOffset:0.3", "BaselineOffset:-0.25", "BaselineOffset:2", "BaselineOffset:0", "Superscript:-1", "Subscript:-1", "Subscript:0", "Spacing:2", "Spacing:-1.5", "Spacing:2000", "Kerning:12", "Kerning:0", "Kerning:-1", "UnderlineStyle:3", "UnderlineStyle:15", "UnderlineStyle:1", "UnderlineStyle:18", "UnderlineStyle:0", "Size:0", "Size:0.5", "Size:10.55", "Size:5000")
  Change "Font", r, CStr(Split(v, ":")(0)), Val(Split(v, ":")(1))
 Next
 For Each v In Array("Name:+mn-lt", "Name:Courier New", "NameFarEast:+mn-ea", "NameFarEast:MS Gothic", "NameComplexScript:+mn-cs", "NameComplexScript:Tahoma", "NameAscii:Georgia", "NameOther:Verdana", "Name:", "Name:+mj-lt")
  Change "Font", r, CStr(Split(v, ":")(0)), CStr(Split(v, ":")(1))
  Fonts "after " & v, r
 Next
 t.Font.Superscript = msoTrue
 Fonts "raised", t.Font
 t.Font.BaselineOffset = 0
 t.Font.Smallcaps = msoTrue: t.Font.Spacing = 3
 t.Text = "New words"
 Fonts "a new text keeps the font", t.Font

 ' --- paragraphs
 Set s = Box(w, "First line" & vbCr & "Second" & vbCr & vbCr & "Fourth", 240): s.Name = "Paragraphs": Set t = s.TextFrame2.TextRange
 Part "paragraph text", t
 Part "Paragraphs", t.Paragraphs
 For i = 1 To 5
  On Error Resume Next: Err.Clear
  Part "Paragraphs(" & i & ")", t.Paragraphs(i)
  If Err.Number <> 0 Then Say "Paragraphs(" & i & ") failed", Caught()
  On Error GoTo Trap
 Next
 Part "Paragraphs(2,3)", t.Paragraphs(2, 3)
 Part "Characters(9,5)", t.Characters(9, 5)
 Part "Runs of paragraphs", t.Runs
 Part "Runs(1) of paragraphs", t.Runs(1)
 Set r = t.Paragraphs(2).ParagraphFormat
 For Each v In Array("Alignment:2", "Alignment:6", "BaselineAlignment:2", "BaselineAlignment:4", "BaselineAlignment:9", "FirstLineIndent:18", "FirstLineIndent:-9", "FirstLineIndent:5000", "LeftIndent:36", "LeftIndent:-1", "RightIndent:12", "IndentLevel:2", "IndentLevel:9", "IndentLevel:10", "IndentLevel:0", "HangingPunctuation:0", "HangingPunctuation:-1", "TextDirection:2", "TextDirection:1", "SpaceWithin:1.5", "SpaceWithin:-1", "LineRuleWithin:0", "SpaceWithin:20", "LineRuleWithin:-1", "SpaceBefore:6", "LineRuleBefore:-1", "SpaceBefore:0.5", "LineRuleBefore:0", "SpaceAfter:3", "SpaceAfter:-1", "LineRuleAfter:-1")
  Change "Paragraph 2", r, CStr(Split(v, ":")(0)), Val(Split(v, ":")(1))
 Next
 Paragraph "paragraph 2", r
 Paragraph "paragraph 1", t.Paragraphs(1).ParagraphFormat
 Paragraph "all paragraphs", t.ParagraphFormat
 Paragraph "within paragraph 2", t.Characters(13, 2).ParagraphFormat
 Say "older alignment, mixed", Told(s.TextFrame, "HorizontalAlignment")

 ' --- text put in and taken out
 Set s = Box(w, "red green blue", 320): s.Name = "Edits": Set t = s.TextFrame2.TextRange
 t.Characters(1, 3).Font.Bold = msoTrue: t.Characters(5, 5).Font.Italic = msoTrue
 On Error Resume Next
 Err.Clear: Set r = t.Characters(1, 3).InsertAfter("dish"): If Err.Number <> 0 Then Say "InsertAfter", Caught() Else Part "InsertAfter", r
 Fonts "inserted after", r.Font
 Err.Clear: Set r = t.Characters(9, 5).InsertBefore("very "): If Err.Number <> 0 Then Say "InsertBefore", Caught() Else Part "InsertBefore", r
 Fonts "inserted before", r.Font
 Part "text then", t
 Err.Clear: t.Characters(1, 3).Text = "blu": If Err.Number <> 0 Then Say "part text", Caught()
 Part "part text then", t
 Fonts "part text font", t.Characters(1, 3).Font
 Err.Clear: t.Characters(1, 8).Delete: If Err.Number <> 0 Then Say "Delete", Caught()
 Part "deleted then", t
 Err.Clear: Set r = t.InsertAfter(vbCr & "next " & vbLf & "last  "): If Err.Number <> 0 Then Say "InsertAfter lines", Caught() Else Part "InsertAfter lines", r
 Part "lines then", t
 Part "lines paragraphs", t.Paragraphs
 Err.Clear: Part "TrimText", t.TrimText: If Err.Number <> 0 Then Say "TrimText failed", Caught()
 Err.Clear: s.TextFrame.Characters(1, 4).Text = "slow": If Err.Number <> 0 Then Say "older part text", Caught()
 Part "older part text then", t
 Err.Clear: s.TextFrame.Characters(5, 0).Insert "ly": If Err.Number <> 0 Then Say "older Insert", Caught()
 Part "older Insert then", t
 Err.Clear: s.TextFrame.Characters(1, 6).Delete: If Err.Number <> 0 Then Say "older Delete", Caught()
 Part "older Delete then", t
 On Error GoTo Trap

 ' --- text with a line break in a paragraph
 Set s = Box(w, "up" & vbLf & "down" & vbVerticalTab & "side", 400): s.Name = "Breaks": Set t = s.TextFrame2.TextRange
 Part "breaks", t
 Part "breaks paragraphs", t.Paragraphs
 On Error Resume Next
 Err.Clear: t.Characters(1, 2).Font.Bold = msoTrue: If Err.Number <> 0 Then Say "bold before a break", Caught()
 Fonts "bold before a break then", t.Characters(1, 2).Font
 On Error GoTo Trap

 ' --- owners
 On Error Resume Next
 Set t = w.Shapes("Box").TextFrame2.TextRange
 Err.Clear: Say "Characters.Parent", TypeName(t.Characters(1, 2).Parent): If Err.Number <> 0 Then Say "Characters.Parent failed", Caught()
 Err.Clear: Say "Characters.Font.Parent", TypeName(t.Characters(1, 2).Font.Parent): If Err.Number <> 0 Then Say "Font.Parent failed", Caught()
 Err.Clear: Say "Paragraphs.ParagraphFormat.Parent", TypeName(t.Paragraphs(1).ParagraphFormat.Parent): If Err.Number <> 0 Then Say "ParagraphFormat.Parent failed", Caught()
 Err.Clear: Say "older Characters.Parent", TypeName(w.Shapes("Box").TextFrame.Characters(1, 2).Parent): If Err.Number <> 0 Then Say "older Parent failed", Caught()
 On Error GoTo Trap

 ' --- the file
 Application.DisplayAlerts = False
 b.SaveAs folder & "shape-text-by-excel.xlsx", xlOpenXMLWorkbook
 b.Close False
 Set b = Workbooks.Open(folder & "shape-text-by-excel.xlsx"): Set w = b.Worksheets(1)
 For Each v In Array("Box", "Settings", "Paragraphs", "Edits")
  Set t = w.Shapes(v).TextFrame2.TextRange
  Part "opened " & v, t
  Fonts "opened " & v & " font", t.Font
  ' Read from the file, Excel parts the runs at the ends of paragraphs too, which DNA Calc doesn't.
  If v <> "Paragraphs" Then
  For i = 1 To t.Runs.Count
   Part "opened " & v & " run " & i, t.Runs(i)
   Fonts "opened " & v & " run " & i & " font", t.Runs(i).Font
  Next
  End If
  For i = 1 To t.Paragraphs.Count
   Paragraph "opened " & v & " paragraph " & i, t.Paragraphs(i).ParagraphFormat
  Next
 Next
 b.Close False
 Application.DisplayAlerts = True

 Say "end", "done"
 Close #8
 Exit Sub
Trap:
 Say "NOT CAUGHT BY THE QUESTION", Caught()
 Resume Next
End Sub
