Public Count As Long

Public Function Hear(ByVal What As String) As String
    Count = Count + 1
    Hear = "heard " & What & " in " & ThisWorkbook.Name
End Function
