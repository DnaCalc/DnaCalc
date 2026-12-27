VERSION 1.0 CLASS
BEGIN
  MultiUse = -1  'True
END
Attribute VB_Name = "QueryListener"
Attribute VB_GlobalNameSpace = False
Attribute VB_Creatable = False
Attribute VB_PredeclaredId = False
Attribute VB_Exposed = False
Option Explicit
Public Tag As String
Public Refuse As Boolean
Public Later As String
Public WithEvents Q As QueryTable
Public WithEvents Sh As Worksheet

Private Sub Q_BeforeRefresh(Cancel As Boolean)
 Hear Tag & ".Before " & Cancel & " " & Seen() & IIf(Q.Refreshing, " refreshing", "")
 If Refuse Then Cancel = True
 If Later <> "" Then Q.Connection = "TEXT;" & Later: Later = ""
End Sub
Private Sub Q_AfterRefresh(ByVal Success As Boolean)
 Hear Tag & ".After " & Success & " " & Seen() & IIf(Q.Refreshing, " refreshing", "")
End Sub
Private Sub Sh_Change(ByVal Target As Range)
 Hear "Sh.Change " & Target.Address(0, 0)
End Sub
