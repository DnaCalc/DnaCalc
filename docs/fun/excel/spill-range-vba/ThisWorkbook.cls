Option Explicit

Private Sub Workbook_Open()
    SpillRange.SpillOpen
End Sub

Private Sub Workbook_Activate()
    SpillRange.BindKeys
End Sub

Private Sub Workbook_Deactivate()
    SpillRange.UnbindKeys
End Sub

Private Sub Workbook_BeforeClose(Cancel As Boolean)
    SpillRange.SpillClose
End Sub
