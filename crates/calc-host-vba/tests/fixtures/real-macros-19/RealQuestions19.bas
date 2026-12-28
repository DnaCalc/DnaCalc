Attribute VB_Name = "RealQuestions19"
Option Explicit
' What goes along with the rows of a sort, and what stays: notes, links, conditional rules, validation, looks, heights, names,
' shapes; with Range.Sort, the Sort object, a table and RemoveDuplicates (dc-3zb90).
' Run AskReal19 in a new macro-enabled workbook that is saved in a folder; the answers go to real-macros-19.tsv beside it.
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
    Dim i As Long
    If Not s Is Nothing Then s.Delete
    Set s = ThisWorkbook.Worksheets.Add(After:=ThisWorkbook.Worksheets(1))
    s.Range("A1:C1").Value = Array("key", "text", "sum")
    For i = 2 To 6: s.Cells(i, 1).Value = 7 - i: s.Cells(i, 2).Value = "t" & i: s.Cells(i, 3).Formula = "=A" & i & "*2": Next i
End Sub

Private Sub Dress()
    s.Range("B2").AddComment "note 2"
    s.Hyperlinks.Add s.Range("B3"), "", "A1", "tip"
    s.Range("B3").FormatConditions.Add xlExpression, , "=1=1": s.Range("B3").FormatConditions(1).Interior.ColorIndex = 6
    s.Range("A2:A6").FormatConditions.Add xlExpression, , "=$A2=5": s.Range("A2").FormatConditions(1).Interior.ColorIndex = 4
    s.Range("B5").Validation.Add xlValidateList, , , "a,b": s.Range("B5").Validation.InputTitle = "list"
    s.Range("B6").Interior.ColorIndex = 3: s.Range("B6").Font.Bold = True: s.Range("B6").NumberFormat = "@"
    s.Rows(3).RowHeight = 30: s.Range("B2").Name = "held"
    s.Shapes.AddShape(1, s.Range("B2").Left + 2, s.Range("B2").Top + 2, 10, 8).Name = "box"
    s.Range("A2").Borders(xlEdgeBottom).LineStyle = xlContinuous
End Sub

Private Function Rules(ByVal first As Range) As String
    Dim i As Long
    For i = 1 To first.FormatConditions.Count
        Rules = Rules & first.FormatConditions(i).AppliesTo.Address(False, False) & " " & first.FormatConditions(i).Formula1 & ";"
    Next i
End Function

Private Sub Look(ByVal label As String)
    Dim one As Range, i As Long, text As String, kind As Variant
    text = Caught()
    On Error Resume Next
    For Each one In s.Range("A2:A6").Cells: text = text & " " & one.Text & one.Offset(0, 1).Text & one.Offset(0, 2).Formula: Next one
    Say label & ", cells", text
    text = "": For i = 1 To s.Comments.Count: text = text & s.Comments(i).Parent.Address(False, False) & " " & s.Comments(i).Text & ";": Next i
    Say label & ", notes", text & Caught()
    text = "": For i = 1 To s.Hyperlinks.Count: text = text & s.Hyperlinks(i).Range.Address(False, False) & " " & s.Hyperlinks(i).ScreenTip & ";": Next i
    Say label & ", links", text & Caught()
    text = "": For Each one In s.Range("B2:B6").Cells: text = text & one.FormatConditions.Count & "[" & Rules(one) & "]": Next one
    Say label & ", rules of B", text & Caught()
    text = "": For Each one In s.Range("A2:A6").Cells: text = text & one.FormatConditions.Count & "[" & Rules(one) & "]": Next one
    Say label & ", rules of A", text & Caught()
    text = "": For Each one In s.Range("B2:B6").Cells
        kind = "-": kind = one.Validation.Type: Err.Clear: text = text & kind & ","
    Next one
    Say label & ", validation", text & Caught()
    text = "": For Each one In s.Range("B2:B6").Cells: text = text & one.Interior.ColorIndex & " " & one.Font.Bold & " " & one.NumberFormat & ",": Next one
    Say label & ", looks", text & Caught()
    text = "": For Each one In s.Range("A2:A6").Cells: text = text & one.Borders(xlEdgeBottom).LineStyle & " " & one.RowHeight & ",": Next one
    Say label & ", borders and heights", text & Caught()
    Say label & ", name and shape", ThisWorkbook.Names("held").RefersTo & " " & s.Shapes("box").TopLeftCell.Address(False, False) & " " & Caught()
    Err.Clear
End Sub

Public Sub AskReal19()
    Dim list As ListObject
    Open ThisWorkbook.Path & Application.PathSeparator & "real-macros-19.tsv" For Output As #9
    Application.DisplayAlerts = False
    On Error Resume Next
    Say "version", Application.Version & "." & Application.Build & " " & Application.Calculation
    Call Fresh: Call Dress: Call Look("before")
    s.Range("A1:C6").Sort s.Range("A1"), xlAscending, Header:=xlYes: Call Look("Range.Sort")
    Call Fresh: Call Dress
    s.Sort.SortFields.Clear: s.Sort.SortFields.Add s.Range("A2:A6"), xlSortOnValues, xlAscending
    s.Sort.SetRange s.Range("A1:C6"): s.Sort.Header = xlYes: s.Sort.Apply: Call Look("Sort.Apply")
    Call Fresh: Call Dress
    Set list = s.ListObjects.Add(xlSrcRange, s.Range("A1:C6"), , xlYes): list.TableStyle = ""
    list.Sort.SortFields.Add list.ListColumns(1).DataBodyRange, xlSortOnValues, xlAscending
    list.Sort.Header = xlYes: list.Sort.Apply: Call Look("table")
    Call Fresh: Call Dress
    s.Range("A1:C6").AutoFilter: s.AutoFilter.Sort.SortFields.Add s.Range("A1:A6"), xlSortOnValues, xlAscending
    s.AutoFilter.Sort.Header = xlYes: s.AutoFilter.Sort.Apply: Call Look("AutoFilter.Sort")
    Call Fresh: Call Dress
    s.Range("A1:C6").Sort s.Range("A6"), xlAscending, Header:=xlYes, Orientation:=xlLeftToRight: Call Look("left to right")
    Call Fresh: s.Range("A3").Value = 5: s.Range("A5").Value = 5: Call Dress
    s.Range("A1:C6").RemoveDuplicates 1, xlYes: Call Look("RemoveDuplicates")
    Application.DisplayAlerts = True
    Close #9
End Sub
