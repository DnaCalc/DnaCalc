Option Explicit
' Notes what the person does with one control, for the host to read after each input.
Private WithEvents T As MSForms.TextBox
Private WithEvents C As MSForms.CheckBox
Private WithEvents O As MSForms.OptionButton
Private WithEvents B As MSForms.CommandButton
Private WithEvents G As MSForms.ToggleButton
Private WithEvents L As MSForms.ListBox
Private WithEvents D As MSForms.ComboBox
Private WithEvents S As MSForms.SpinButton
Private WithEvents P As MSForms.TabStrip
Private WithEvents K As CalcFormsExtra.ColorPalette
Private WithEvents F As CalcFormsExtra.RibbonButton
Private WithEvents M As CalcFormsExtra.MenuList
Private WithEvents Y As CalcFormsExtra.Gallery
Private WithEvents R As CalcFormsExtra.TreeList
Private WithEvents H As CalcFormsExtra.SheetTabs
Private WithEvents N As CalcFormsExtra.Slider
Private WithEvents E As RefEdit.RefEdit

' The form is closed for good.
Public Sub LetGo()
    Set T = Nothing
    Set C = Nothing
    Set O = Nothing
    Set B = Nothing
    Set G = Nothing
    Set L = Nothing
    Set D = Nothing
    Set S = Nothing
    Set P = Nothing
    Set K = Nothing
    Set F = Nothing
    Set M = Nothing
    Set Y = Nothing
    Set R = Nothing
    Set H = Nothing
    Set N = Nothing
    Set E = Nothing
End Sub

Public Sub OnText(ByVal X As MSForms.TextBox)
    Set T = X
End Sub
Public Sub OnReference(ByVal X As RefEdit.RefEdit)
    Set E = X
End Sub
Public Sub OnCheck(ByVal X As MSForms.CheckBox)
    Set C = X
End Sub
Public Sub OnOption(ByVal X As MSForms.OptionButton)
    Set O = X
End Sub
Public Sub OnButton(ByVal X As MSForms.CommandButton)
    Set B = X
End Sub
Public Sub OnToggle(ByVal X As MSForms.ToggleButton)
    Set G = X
End Sub
Public Sub OnList(ByVal X As MSForms.ListBox)
    Set L = X
End Sub
Public Sub OnDrop(ByVal X As MSForms.ComboBox)
    Set D = X
End Sub
Public Sub OnArrows(ByVal X As MSForms.SpinButton)
    Set S = X
End Sub
Public Sub OnStrip(ByVal X As MSForms.TabStrip)
    Set P = X
End Sub
Public Sub OnMenu(ByVal X As CalcFormsExtra.MenuList)
    Set M = X
End Sub
Public Sub OnGallery(ByVal X As CalcFormsExtra.Gallery)
    Set Y = X
End Sub
Public Sub OnTree(ByVal X As CalcFormsExtra.TreeList)
    Set R = X
End Sub
Public Sub OnSheets(ByVal X As CalcFormsExtra.SheetTabs)
    Set H = X
End Sub
Public Sub OnSlider(ByVal X As CalcFormsExtra.Slider)
    Set N = X
End Sub
Public Sub OnPalette(ByVal X As CalcFormsExtra.ColorPalette)
    Set K = X
End Sub
Public Sub OnFace(ByVal X As CalcFormsExtra.RibbonButton)
    Set F = X
End Sub

Private Sub T_Change()
    Note T.Name, "text", T.Text
End Sub
Private Sub E_Change()
    Note E.Name, "text", E.Text
End Sub
Private Sub E_DropButtonClick()
    Note E.Name, "unfold", ""
End Sub
Private Sub C_Change()
    If IsNull(C.Value) Then Note C.Name, "flag", "" Else Note C.Name, "flag", IIf(C.Value, "1", "0")
End Sub
Private Sub O_Change()
    If O.Value Then Note O.Name, "flag", "1"
End Sub
Private Sub B_Click()
    Note B.Name, "press", ""
End Sub
Private Sub G_Change()
    Note G.Name, "flag", IIf(G.Value, "1", "0")
End Sub
Private Sub L_Change()
    Dim At As Long, Rows As String
    If L.MultiSelect = fmMultiSelectSingle Then
        Note L.Name, "rows", CStr(L.ListIndex)
    Else
        For At = 0 To L.ListCount - 1
            If L.Selected(At) Then Rows = Rows & "," & CStr(At)
        Next At
        Note L.Name, "rows", Mid$(Rows, 2)
    End If
End Sub
Private Sub L_DblClick(ByVal Cancel As MSForms.ReturnBoolean)
    Note L.Name, "open", CStr(L.ListIndex)
End Sub
Private Sub D_Change()
    If D.Style = 2 Then Note D.Name, "rows", CStr(D.ListIndex) Else Note D.Name, "text", D.Text
End Sub
Private Sub S_SpinUp()
    Note S.Name, "step", "1"
End Sub
Private Sub S_SpinDown()
    Note S.Name, "step", "-1"
End Sub
Private Sub P_Change()
    Note P.Name, "rows", CStr(P.Value)
End Sub
Private Sub K_Change()
    If K.Value <> -4 Then Note K.Name, "color", CStr(K.Value)
End Sub
Private Sub K_MoreClick()
    Note K.Name, "press", ""
End Sub
Private Sub F_Click()
    Note F.Name, "press", ""
End Sub
Private Sub F_ArrowClick()
    Note F.Name, "unfold", ""
End Sub
Private Sub M_Chosen(ByVal Key As String)
    Note M.Name, "chosen", Key
End Sub
Private Sub M_Submenu(ByVal Key As String, ByVal Top As Single, ByVal ByPointer As Boolean)
    Note M.Name, "submenu", IIf(ByPointer, "1", "0") & "," & CStr(CLng(Top * 100)) & "," & Key
End Sub
Private Sub M_SubmenuLeft()
    Note M.Name, "submenuleft", ""
End Sub
Private Sub M_Leave(ByVal Way As Long)
    Note M.Name, "leave", CStr(Way)
End Sub
Private Sub Y_Chosen(ByVal Key As String)
    Note Y.Name, "chosen", Key
End Sub
Private Sub Y_Leave(ByVal Way As exMenuWay)
    Note Y.Name, "leave", CStr(Way)
End Sub
' The rows of a tree have numbers: the host knows their names.
Private Sub R_Change()
    Note R.Name, "rows", CStr(R.ListIndex)
End Sub
Private Sub R_Click(ByVal Index As Long)
    Note R.Name, "row", CStr(Index)
End Sub
Private Sub R_Expand(ByVal Index As Long, ByVal Opened As Boolean)
    Note R.Name, "expand", CStr(Index) & IIf(Opened, ",1", ",0")
End Sub
Private Sub R_Check(ByVal Index As Long, ByVal Value As Boolean)
    Note R.Name, "check", CStr(Index) & IIf(Value, ",1", ",0")
End Sub
Private Sub H_Move(ByVal Index As Long, ByVal Before As Long, ByVal Copies As Boolean)
    Note H.Name, "dropped", CStr(Index) & "," & CStr(Before) & IIf(Copies, ",1", ",0")
End Sub
' The owner hears of the value once the thumb is let go, or a key was used.
Private Sub N_Accepted()
    Note N.Name, "number", CStr(CLng(N.Value * 1000))
End Sub
