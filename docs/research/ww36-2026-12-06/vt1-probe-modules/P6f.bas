Option Explicit
Public Depth As Long
Public MaxD As Long
Public Calls As Long
Public Cap As Long
Public Function Run() As String
    Dim ws As Worksheet, cm As Object, r As String
    Set ws = ThisWorkbook.Worksheets(1)
    Set cm = ThisWorkbook.VBProject.VBComponents(ws.CodeName).CodeModule
    cm.AddFromString "Private Sub Worksheet_Change(ByVal Target As Range)" & vbCrLf & _
        "P6f.Calls = P6f.Calls + 1" & vbCrLf & "P6f.Depth = P6f.Depth + 1" & vbCrLf & _
        "If P6f.Depth > P6f.MaxD Then P6f.MaxD = P6f.Depth" & vbCrLf & _
        "If P6f.Depth < P6f.Cap Then Cells(2, 3).Value = P6f.Depth" & vbCrLf & _
        "P6f.Depth = P6f.Depth - 1" & vbCrLf & "End Sub"
    Depth = 0: MaxD = 0: Calls = 0: Cap = 200
    Application.EnableEvents = True
    On Error Resume Next
    ws.Range("A1").Value = 1
    If Err.Number <> 0 Then r = "ERR " & Err.Number & " " & Err.Description: Err.Clear
    Application.EnableEvents = False
    Run = "cap=" & Cap & " maxdepth=" & MaxD & " calls=" & Calls & " " & r
End Function
