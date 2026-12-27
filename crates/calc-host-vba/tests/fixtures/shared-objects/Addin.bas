Private Made As Long
Private Heard As Object

Public Function NewThing(ByVal Name As String) As Object
    Dim T As New Thing
    T.Name = Name
    Made = Made + 1
    Set NewThing = T
End Function

Public Function TwoThings() As Collection
    Set TwoThings = New Collection
    TwoThings.Add NewThing("left"), "L"
    TwoThings.Add NewThing("right"), "R"
End Function

Public Function MadeSoFar() As Long
    MadeSoFar = Made
End Function

Public Sub Listen(ByVal To_ As Object)
    Set Heard = To_
End Sub

Public Function Tell(ByVal What As String) As String
    Tell = Heard.Hear(What) & " " & Heard.Count
End Function

Public Function IsHeard(ByVal O As Object) As Boolean
    IsHeard = Heard Is O
End Function

Public Function Book() As Object
    Set Book = ThisWorkbook
End Function

Public Function Cells_() As Object
    Set Cells_ = ThisWorkbook.Worksheets(1).Range("B2:B3")
End Function

Public Function SomeCells() As Collection
    Set SomeCells = New Collection
    SomeCells.Add ThisWorkbook.Worksheets(1).Range("B2")
End Function

Public Function Fill(ByVal R As Range) As String
    R.Value = "'filled"
    Fill = R.Address(External:=True) & " " & R.Worksheet.Parent.Name
End Function
