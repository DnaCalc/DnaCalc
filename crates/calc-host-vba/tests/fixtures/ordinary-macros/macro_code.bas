Option Explicit
' A new workbook's code module Module1 with this code.
Private Function Written(ByVal code As String) As Workbook
 Set Written = Workbooks.Add
 Written.VBProject.VBComponents.Add(1).CodeModule.AddFromString code
End Function
Private Function Lines(ParamArray parts() As Variant) As String
 Dim part As Variant
 For Each part In parts: Lines = Lines & part & vbCrLf: Next
End Function
