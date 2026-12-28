Option Explicit
' ListBox and ComboBox on a sheet over cells that hold numbers, a text, a date and nothing (part of the questions of
' 28 December 2026, dc-3zb90).
Private Sub Say(ByVal what As String, ByVal answer As String)
 Print #8, what & vbTab & Replace(Replace(answer, vbLf, "|"), vbCr, "^")
End Sub
Private Function Caught() As String
 If Err.Number = 0 Then Caught = "done" Else Caught = "error " & Err.Number & " " & Err.Description
End Function
Private Function Text(ByVal v As Variant) As String
 If IsNull(v) Then Text = "Null" Else Text = TypeName(v) & " " & v
End Function
Private Sub Listed(ByVal w As Worksheet, ByVal kind As String)
 Dim o As OLEObject
 On Error Resume Next
 Set o = w.OLEObjects.Add("Forms." & kind & ".1", Left:=300, Top:=10, Width:=80, Height:=40)
 If Err.Number <> 0 Then Say kind, Caught(): Exit Sub
 w.Range("H1").Value = 1: w.Range("H2").Value = "b": w.Range("H3").Value = #1/1/2000#: w.Range("H4").Value = 2.5
 o.ListFillRange = "H1:H5"
 Dim i As Long
 For i = 0 To 4: Say kind & ".List " & i, Text(o.Object.List(i)): Next
 For i = 0 To 4: Err.Clear: o.Object.ListIndex = i: Say kind & ".Value " & i, Text(o.Object.Value) & " " & Caught(): Next
 Err.Clear: o.Object.Value = w.Range("H1"): Say kind & ".Value = cell", Caught() & " " & Text(o.Object.Value)
 Err.Clear: o.Object.Value = 2.5: Say kind & ".Value = 2.5", Caught() & " " & Text(o.Object.Value)
 Err.Clear: o.Object.Value = w.Range("H9"): Say kind & ".Value = empty cell", Caught() & " " & Text(o.Object.Value)
 Err.Clear: w.Range("J1") = o.Object: Say "cell = " & kind, Caught() & " " & Text(w.Range("J1").Value)
 o.ListFillRange = "": o.Delete
End Sub
Public Sub AskControlLists()
 Open ThisWorkbook.Path & Application.PathSeparator & "control-lists.tsv" For Output As #8
 Listed ThisWorkbook.Worksheets(1), "ListBox": Listed ThisWorkbook.Worksheets(1), "ComboBox"
 Close #8
End Sub
