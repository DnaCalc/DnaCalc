Private Row As Long

Private Sub Say(ByVal What As String)
    Row = Row + 1
    ThisWorkbook.Worksheets(1).Cells(Row, 1).Value = "'" & What
End Sub

Public Sub Ask()
    Dim T As Object, V As Variant, C As Collection, L As Listener, Own As Thing, N As Variant, R As Range
    Say TypeOf ThisWorkbook Is Excel.Workbook
    Workbooks.Open "Addin.xlsm"
    Set T = Application.Run("Addin.xlsm!NewThing", "first")
    Say TypeName(T) & " " & T.Name & " " & (T Is Nothing)
    Say T.Describe
    T.Name = "changed"
    Say T.Name & ", " & T & ", " & T.Value
    N = 21: T.Double N
    Say N & " " & T.Sum(1, 2) & " " & T.Sum(1)
    Say T.Twin.Name & ", " & T.Twin.Twin.Describe
    N = "": For Each V In T: N = N & V & ";": Next V
    Say N
    With T
        .Name = "with"
        Say .Name & " " & CallByName(T, "Describe", vbMethod)
    End With
    Set C = Application.Run("Addin.xlsm!TwoThings")
    N = "": For Each V In C: N = N & V.Name & ";": Next V
    Say N & C("R").Name & " " & C.Count
    On Error Resume Next
    T.Fail
    Say Err.Number - vbObjectError & " " & Err.Description
    Err.Clear: T.Missing
    Say Err.Number & " " & Err.Description
    Err.Clear: Workbooks("Addin.xlsm").Missing
    Say Err.Number & " " & Err.Description
    Err.Clear: Set Own = T
    Say Err.Number & " " & (TypeOf T Is Thing) & " " & (TypeOf T Is Object)
    On Error GoTo 0
    Set L = New Listener
    Application.Run "Addin.xlsm!Listen", L
    Say Application.Run("Addin.xlsm!Tell", "a word") & " " & L.Count
    Say Application.Run("Addin.xlsm!IsHeard", L) & " " & Application.Run("Addin.xlsm!IsHeard", T)
    Set V = Application.Run("Addin.xlsm!Book")
    Say V.Name & " " & V.Greets("you") & " " & V.Worksheets.Count
    Say Workbooks("Addin.xlsm").Greets("me")
    Workbooks("Caller.xlsm").Counted = 5
    Workbooks("Caller.xlsm").Counted = Workbooks("Caller.xlsm").Counted + 1
    Say Workbooks("Caller.xlsm").Counted & " " & ThisWorkbook.Counted
    Set V = Application.Run("Addin.xlsm!Cells_")
    V.Value = "'by the caller"
    N = "": For Each R In V: N = N & R.Value & R.Row & ";": Next R
    Set C = Application.Run("Addin.xlsm!SomeCells")
    Say N & " " & C(1).Address(External:=True) & " " & C(1)
    Say Application.Run("Addin.xlsm!Fill", ThisWorkbook.Worksheets(1).Range("D1:D2")) & " " & ThisWorkbook.Worksheets(1).Range("D2").Value
    Workbooks("Addin.xlsm").Close False
    On Error Resume Next
    Err.Clear: V = T.Name
    Say Err.Number
End Sub
