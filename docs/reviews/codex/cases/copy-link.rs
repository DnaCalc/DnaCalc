mod copied_control;

const CODE: &str = r#"
Option Explicit
Public Sub Build()
    Worksheets("Results").Range("C5").Value2 = False
    Worksheets("Results").Range("C6").Formula = "=30+5"
    With Me.OLEObjects.Add("Forms.CheckBox.1", Left:=10, Top:=60, Width:=80, Height:=20)
        .LinkedCell = "Results!C5"
    End With
End Sub
Public Sub Shift()
    Worksheets("Results").Rows(1).Insert
End Sub
Public Sub Duplicate()
    Me.Copy After:=Me
End Sub
Public Function Observe() As String
    Dim w As Worksheet, box As Object, link As String
    For Each w In Worksheets
        For Each box In w.OLEObjects
            link = box.LinkedCell
            Observe = Observe & link & ":" & Application.Range(link).Value2 & ";"
        Next
    Next
End Function
"#;

fn main() {
    copied_control::check(
        &["Month", "Results"],
        CODE,
        "Results!C6:False;Results!C6:False;",
    );
}
