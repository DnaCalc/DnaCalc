Public Name As String
Private Parts As New Collection

Private Sub Class_Initialize()
    Parts.Add 10
    Parts.Add 20
End Sub

Public Function Describe() As String
    Describe = Name & " of " & MadeSoFar() & " in " & ThisWorkbook.Name & ThisWorkbook.Worksheets(1).Range("A1").Text
End Function

Public Sub Double(ByRef N As Variant)
    N = N * 2
End Sub

Public Property Get Value() As Variant
Attribute Value.VB_UserMemId = 0
    Value = "I am " & Name
End Property

Public Property Get Sum(ByVal A As Long, Optional ByVal B As Long = 5) As Long
    Sum = A + B
End Property

Public Property Get Twin() As Thing
    Set Twin = NewThing(Name & "'s twin")
End Property

Public Sub Fail()
    Err.Raise vbObjectError + 7, "Thing", "no such luck"
End Sub

Public Property Get NewEnum() As IUnknown
Attribute NewEnum.VB_UserMemId = -4
    Set NewEnum = Parts.[_NewEnum]
End Property
