VERSION 1.0 CLASS
BEGIN
  MultiUse = -1
END
Attribute VB_Name = "VisPair"
Attribute VB_GlobalNameSpace = False
Attribute VB_Creatable = False
Attribute VB_PredeclaredId = False
Attribute VB_Exposed = False
Option Explicit
Public WithEvents BookOne As Workbook
Public WithEvents BookTwo As Workbook
Public WithEvents AppOne As Application
Public WithEvents AppTwo As Application
Public WithEvents BellOne As VisSource
Public WithEvents BellTwo As VisSource
Private Sub BookOne_SheetChange(ByVal Sh As Object, ByVal Target As Range)
    Note "one"
End Sub
Private Sub BookTwo_SheetChange(ByVal Sh As Object, ByVal Target As Range)
    Note "two"
End Sub
Private Sub AppOne_SheetChange(ByVal Sh As Object, ByVal Target As Range)
    Note "one"
End Sub
Private Sub AppTwo_SheetChange(ByVal Sh As Object, ByVal Target As Range)
    Note "two"
End Sub
Private Sub BellOne_Rang()
    Note "one"
End Sub
Private Sub BellTwo_Rang()
    Note "two"
End Sub
