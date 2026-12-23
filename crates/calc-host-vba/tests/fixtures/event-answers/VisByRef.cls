VERSION 1.0 CLASS
BEGIN
  MultiUse = -1
END
Attribute VB_Name = "VisByRef"
Attribute VB_GlobalNameSpace = False
Attribute VB_Creatable = False
Attribute VB_PredeclaredId = False
Attribute VB_Exposed = False
Option Explicit
Public Sub Both(ByRef a As Integer, ByRef b As Integer)
    a = 1
    b = 2
End Sub
Public Sub BackToFront(ByRef a As Integer, ByRef b As Integer)
    b = 2
    a = 1
End Sub
Public Sub Loose(ByRef a As Variant, ByRef b As Variant)
    a = 1
    b = 2
End Sub
