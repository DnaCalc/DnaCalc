VERSION 1.0 CLASS
BEGIN
  MultiUse = -1
END
Attribute VB_Name = "VisWatcher"
Attribute VB_GlobalNameSpace = False
Attribute VB_Creatable = False
Attribute VB_PredeclaredId = False
Attribute VB_Exposed = False
Option Explicit
Public WithEvents Page As Worksheet
Public WithEvents Bell As VisSource
Private Sub Page_Change(ByVal Target As Range)
    Note "page"
End Sub
Private Sub Bell_Rang()
    Note "bell"
End Sub
Private Sub Class_Terminate()
    Note "terminate"
End Sub
