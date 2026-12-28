Attribute VB_Name = "RealQuestions10"
Option Explicit
' Objects in brackets as arguments, several check boxes as one, formulas in row and column notation in rules, colours of old kinds.
' Run AskReal10 in a new macro-enabled workbook that is saved in a folder; the answers go to real-macros-10.tsv beside it.
' Nothing is printed, no window needs an answer. The workbook can be thrown away afterwards.
Private told As String

Private Sub Say(ByVal label As String, ByVal answer As String)
    Print #9, label & vbTab & Replace(Replace(answer, vbCr, " "), vbLf, " ")
End Sub

Private Function Caught() As String
    If Err.Number = 0 Then Caught = "done" Else Caught = "error " & Err.Number & " " & Err.Description
    Err.Clear
End Function

Private Function Kind(ByVal v As Variant) As String
    Kind = TypeName(v)
End Function

Private Function KindOfRange(ByVal r As Range) As String
    KindOfRange = TypeName(r)
End Function

Private Function KindOfText(ByVal t As String) As String
    KindOfText = TypeName(t) & t
End Function

Private Sub Brackets(ByVal w As Worksheet)
    Dim v As Variant, r As Range, o As Object, c As New Collection
    w.Range("A1").Value = 1: w.Range("A2").Value = "Asked"
    Set r = w.Range("A1"): Set v = r: Set o = r
    On Error Resume Next
    told = "": told = TypeName((r)): Say "TypeName range variable", told & " " & Caught()
    told = "": told = TypeName((v)): Say "TypeName variant variable", told & " " & Caught()
    told = "": told = TypeName((o)): Say "TypeName object variable", told & " " & Caught()
    told = "": told = TypeName((w.Range("A1"))): Say "TypeName Range", told & " " & Caught()
    told = "": told = TypeName((w.Cells(1, 1))): Say "TypeName Cells", told & " " & Caught()
    told = "": told = TypeName((w.Range("A1:A2"))): Say "TypeName two cells", told & " " & Caught()
    told = "": told = TypeName((w)): Say "TypeName sheet", told & " " & Caught()
    told = "": told = TypeName((Application)): Say "TypeName application", told & " " & Caught()
    told = "": told = Kind((r)): Say "Kind range variable", told & " " & Caught()
    told = "": told = Kind((v)): Say "Kind variant variable", told & " " & Caught()
    told = "": told = Kind((w.Cells(1, 1))): Say "Kind Cells", told & " " & Caught()
    told = "": told = Kind(v:=(r)): Say "Kind by name", told & " " & Caught()
    told = "": told = KindOfText((w.Range("A2"))): Say "Text of a cell", told & " " & Caught()
    told = "": told = CallByName(w, "Range", VbGet, (r)).Address: Say "CallByName Range", told & " " & Caught()
    c.Add (r): Say "Collection.Add", TypeName(c(1)) & " " & Caught()
    c.Add Item:=(r): Say "Collection.Add by name", TypeName(c(2)) & " " & Caught()
    c.Add Array((r)): Say "Array", TypeName(c(3)(0)) & " " & Caught()
    told = "": told = w.Parent.Worksheets((w.Range("A2"))).Name: Say "Worksheets", told & " " & Caught()
    told = "": told = w.Parent.Worksheets(Index:=(w.Range("A2"))).Name: Say "Worksheets by name", told & " " & Caught()
    told = "": told = Application.WorksheetFunction.Sum((w.Range("A1"))): Say "WorksheetFunction.Sum", told & " " & Caught()
    told = "": told = Application.Union((r), w.Range("C1")).Address: Say "Union", told & " " & Caught()
    told = "": Application.Goto (r): Say "Goto", Caught()
    w.Range("B2").Value = "D4"
    told = "": told = w.Range("B2:C3").Range(w.Range("F6")).Address: Say "Range.Range empty cell", told & " " & Caught()
    told = "": told = w.Range("B2:C3").Range(w.Range("B2")).Address: Say "Range.Range cell with an address", told & " " & Caught()
    told = "": told = w.Range("B2:C3").Range(w.Range("B2"), w.Range("F6")).Address: Say "Range.Range two cells", told & " " & Caught()
    w.Range("B2").ClearContents
    w.Range("C1").Value = (r): Say "Value put", TypeName(w.Range("C1").Value) & " " & Caught()
    v = Empty: v = (r): Say "Assignment", TypeName(v) & " " & Caught()
End Sub

Private Sub Boxes(ByVal w As Worksheet)
    Dim i As Long, all As Object, two As Object, v As Variant
    For i = 1 To 3: w.CheckBoxes.Add(10, 30 * i, 80, 20).Name = "cb" & i: Next i
    w.Buttons.Add(200, 10, 40, 20).Name = "bt1": w.Buttons.Add(200, 50, 40, 20).Name = "bt2"
    On Error Resume Next
    Set all = w.CheckBoxes
    For Each v In Array(1, 2, 3, 4, 0, "cb2", "nothere")
        told = "": told = all(v).Name: Say "all " & v, told & " " & Caught()
        told = "": told = all.Item(v).Name: Say "all.Item " & v, told & " " & Caught()
    Next v
    Set two = w.CheckBoxes(Array("cb2", "cb3"))
    For Each v In Array(1, 2, 3, "cb1", "cb2", "cb3")
        told = "": told = two(v).Name: Say "two " & v, told & " " & Caught()
        told = "": told = two.Item(v).Name: Say "two.Item " & v, told & " " & Caught()
    Next v
    told = "": told = two.ShapeRange.Count & " " & two.ShapeRange(1).Name: Say "two.ShapeRange", told & " " & Caught()
    told = "": For Each v In two: told = told & v.Name & ",": Next v: Say "each of two", told & " " & Caught()
    told = "": For Each v In all: told = told & v.Name & ",": Next v: Say "each of all", told & " " & Caught()
    two.Caption = "Both": Say "two.Caption", w.CheckBoxes(1).Caption & "," & w.CheckBoxes(2).Caption & "," & w.CheckBoxes(3).Caption & " " & Caught()
    two.Visible = False: Say "two.Visible", w.CheckBoxes(1).Visible & "," & w.CheckBoxes(2).Visible & "," & w.CheckBoxes(3).Visible & " " & Caught()
    two.Delete: Say "two.Delete", w.CheckBoxes.Count & " " & Caught()
    w.Buttons(Array("bt1", "bt2")).Enabled = False: Say "Buttons.Enabled", w.Buttons(1).Enabled & "," & w.Buttons(2).Enabled & " " & Caught()
End Sub

Private Sub Rules(ByVal w As Worksheet)
    Dim v As Variant, k As Variant
    On Error Resume Next
    For Each k In Array("A1", "C7", "E7")
        w.Activate: w.Range(k).Select
        For Each v In Array("=RC[-1]>1", "=R7C4>1", "=D7>1", "=RC4>1", "=R[-1]C>1")
            w.Range("E7:E9").FormatConditions.Delete: w.Range("E7:E9").Validation.Delete: Err.Clear
            w.Range("E7:E9").FormatConditions.Add xlExpression, , v
            Say "rule " & k & " " & v, Caught() & " " & w.Range("E7").FormatConditions(1).Formula1
            w.Range("E8").Select: Say "rule " & k & " " & v & " from E8", w.Range("E7").FormatConditions(1).Formula1 & " " & Caught()
            w.Range(k).Select
            w.Range("E7:E9").Validation.Add xlValidateCustom, , , v
            Say "validation " & k & " " & v, Caught() & " " & w.Range("E7").Validation.Formula1 & " " & Caught()
        Next v
    Next k
    w.Range("E7:E9").FormatConditions.Delete: w.Range("E7:E9").Validation.Delete
End Sub

Private Sub Colours(ByVal w As Worksheet)
    Dim v As Variant, r As Range
    Set r = w.Range("H1"): r.Value = "text"
    On Error Resume Next
    For Each v In Array(-1, -2, -4105, -4142, 0, 16777215, 16777216, 33554432, 1E+10, "255", "red", True, 255.6)
        r.Clear: Err.Clear: r.Font.Color = v: Say "Font.Color " & v, Caught() & " " & r.Font.Color & " " & r.Font.ColorIndex
        r.Clear: Err.Clear: r.Borders(xlEdgeTop).Color = v: Say "Border.Color " & v, Caught() & " " & r.Borders(xlEdgeTop).Color & " " & r.Borders(xlEdgeTop).LineStyle
        r.Clear: Err.Clear: w.Tab.Color = v: Say "Tab.Color " & v, Caught() & " " & w.Tab.Color & " " & w.Tab.ColorIndex
        w.Tab.ColorIndex = xlNone
    Next v
    For Each v In Array(-4105, -4142, 0, 1, 56, 57, -1, 2.5, "3", 105)
        r.Clear: Err.Clear: r.Font.ColorIndex = v: Say "Font.ColorIndex " & v, Caught() & " " & r.Font.Color & " " & r.Font.ColorIndex
        r.Clear: Err.Clear: r.Interior.ColorIndex = v: Say "Interior.ColorIndex " & v, Caught() & " " & r.Interior.Color & " " & r.Interior.ColorIndex
        r.Clear: Err.Clear: r.Borders.ColorIndex = v: Say "Borders.ColorIndex " & v, Caught() & " " & r.Borders.Color & " " & r.Borders.ColorIndex
    Next v
    For Each v In Array(0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 12, 13, 14, -4115, -4118, -4119, -4142, True, False)
        r.Clear: Err.Clear: r.Borders(xlEdgeBottom).LineStyle = v
        Say "LineStyle " & v, Caught() & " " & r.Borders(xlEdgeBottom).LineStyle & " " & r.Borders(xlEdgeBottom).Weight
    Next v
    r.Clear
End Sub

Private Sub Filters(ByVal w As Worksheet)
    Dim v As Variant, e As Variant
    On Error Resume Next
    w.Range("J1:K4").Value = Application.Evaluate("{""a"",""b"";1,2;3,4;1,6}")
    For Each v In Array("Empty", "0", "3", "1", "text", "decimal")
        w.AutoFilterMode = False: Err.Clear
        Select Case v
            Case "Empty": w.Range("J1:K4").AutoFilter e, "1"
            Case "text": w.Range("J1:K4").AutoFilter "1", "1"
            Case "decimal": w.Range("J1:K4").AutoFilter 1.6, "4"
            Case Else: w.Range("J1:K4").AutoFilter CLng(v), "1"
        End Select
        Say "AutoFilter field " & v, Caught() & " " & w.AutoFilterMode & " " & w.Rows(2).Hidden & w.Rows(3).Hidden & w.Rows(4).Hidden
    Next v
    w.AutoFilterMode = False
End Sub

Public Sub AskReal10()
    Dim w As Worksheet
    Application.DisplayAlerts = False
    Set w = ThisWorkbook.Worksheets.Add
    w.Name = "Asked"
    Open ThisWorkbook.Path & Application.PathSeparator & "real-macros-10.tsv" For Output As #9
    Print #9, "version" & vbTab & Application.Version & " " & Application.Build & " " & Application.International(xlCountrySetting)
    Brackets w
    Boxes w
    Rules w
    Colours w
    Filters w
    Close #9
    Application.DisplayAlerts = True
End Sub
