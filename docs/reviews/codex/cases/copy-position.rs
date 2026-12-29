mod copied_control;

const CODE: &str = r#"
Option Explicit
Public Sub Build()
    Me.Rows("1:10").RowHeight = 15
    Me.Range("C3").Value2 = "Due"
    Me.Range("C4").Value2 = "Paid"
    With Me.OLEObjects.Add("Forms.CheckBox.1", Left:=15, Top:=45, Width:=72, Height:=20)
        .Placement = xlMove
    End With
End Sub
Public Sub Shift()
    Me.Rows(1).Insert
End Sub
Public Sub Duplicate()
    Me.Copy After:=Me
End Sub
Public Function Observe() As String
    Dim w As Worksheet, box As Object, corner As Range
    For Each w In Worksheets
        For Each box In w.OLEObjects
            Set corner = box.TopLeftCell
            Observe = Observe & corner.Address & ":" & w.Cells(corner.Row, 3).Value2 & ";"
        Next
    Next
End Function
"#;

fn main() {
    copied_control::check(&["Month"], CODE, "$A$5:Paid;$A$5:Paid;");
}
