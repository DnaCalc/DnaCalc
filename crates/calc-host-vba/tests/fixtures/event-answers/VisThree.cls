VERSION 1.0 CLASS
BEGIN
  MultiUse = -1
END
Attribute VB_Name = "VisThree"
Attribute VB_GlobalNameSpace = False
Attribute VB_Creatable = False
Attribute VB_PredeclaredId = False
Attribute VB_Exposed = False
Option Explicit
Public WithEvents One As Worksheet
Public WithEvents Two As Worksheet
Public WithEvents Three As Worksheet
Public Act As String
Private Sub Heard(ByVal who As String)
    Note who
    If who <> "two" Then Exit Sub
    Select Case Act
        Case "clear one": Set One = Nothing
        Case "clear two": Set Two = Nothing
        Case "clear three": Set Three = Nothing
        Case "set one": Set One = ThisWorkbook.Worksheets(1)
        Case "set three": Set Three = ThisWorkbook.Worksheets(1)
    End Select
    Act = ""
End Sub
Private Sub One_Change(ByVal Target As Range)
    Heard "one"
End Sub
Private Sub Two_Change(ByVal Target As Range)
    Heard "two"
End Sub
Private Sub Three_Change(ByVal Target As Range)
    Heard "three"
End Sub
