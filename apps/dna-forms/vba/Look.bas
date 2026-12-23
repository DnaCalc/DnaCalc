' DNA Calc's own look of the controls: these procedures stand in for the ones of the same names in the
' CalcForms library's OxTheme module, in the runtime of DNA Calc's own windows only. The library's
' other procedures and all behaviour stay as they are.
Private mLook(0 To 9) As Long
' 0 ground, 1 field, 2 ink, 3 pale ink, 4 line, 5 accent, 6 ink on accent, 7 button, 8 pressed button, 9 corner radius in tenths

Public Sub OxLookUse(ByVal Colors As String)
    Dim Parts() As String, I As Long
    Parts = Split(Colors, ",")
    For I = 0 To UBound(Parts)
        mLook(I) = CLng(Parts(I))
    Next I
End Sub

Public Function OxThemeFaceColor( _
        ByVal Kind As OxControlKind, _
        ByVal IsPressed As Boolean, _
        ByVal IsEnabled As Boolean) As Long
    Select Case Kind
        Case oxControlTextBox, oxControlListBox, oxControlComboBox, oxControlCheckBox, oxControlOptionButton
            OxThemeFaceColor = mLook(IIf(IsEnabled, 1, 0))
        Case oxControlCommandButton, oxControlToggleButton, oxControlSpinButton, oxControlScrollBar
            OxThemeFaceColor = mLook(IIf(IsPressed, 8, 7))
        Case Else
            OxThemeFaceColor = mLook(0)
    End Select
End Function

Public Function OxThemeTextColor( _
        ByVal Kind As OxControlKind, _
        ByVal IsEnabled As Boolean) As Long
    OxThemeTextColor = mLook(IIf(IsEnabled, 2, 3))
End Function

Public Function OxThemeBorderColor() As Long
    OxThemeBorderColor = mLook(4)
End Function

Public Function OxThemeEdgeLight() As Long
    OxThemeEdgeLight = mLook(4)
End Function

Public Function OxThemeEdgeShadow() As Long
    OxThemeEdgeShadow = mLook(4)
End Function

Public Function OxThemeSelectionBackColor() As Long
    OxThemeSelectionBackColor = mLook(5)
End Function

Public Function OxThemeSelectionTextColor() As Long
    OxThemeSelectionTextColor = mLook(6)
End Function

Public Function OxThemeCaretColor() As Long
    OxThemeCaretColor = mLook(2)
End Function

Public Function OxThemeFocusAdornerColor() As Long
    OxThemeFocusAdornerColor = mLook(5)
End Function

Public Sub OxThemePaintControlFrame( _
        ByVal Core As OxControlCore, ByVal Surface As OxSceneBuilder, _
        Optional ByVal DefaultOutline As Boolean = False)
    Dim Line As Long, Radius As Single
    If Core.BackStyle = 0 Then Exit Sub
    Line = mLook(IIf(DefaultOutline, 5, 4))
    Radius = mLook(9) / 10
    Select Case Core.Kind
        Case oxControlLabel, oxControlImage, oxControlFrame
            Surface.FillRect Core.PaintLeft, Core.PaintTop, Core.Width, Core.Height, OxThemeResolveFace(Core), 255
        Case Else
            Surface.RoundRect Core.PaintLeft + 0.375, Core.PaintTop + 0.375, Core.Width - 0.75, Core.Height - 0.75, _
                Radius, OxThemeResolveFace(Core), 255, Line, 255, 0.75
    End Select
End Sub

Private Sub PaintBevel(ByVal Surface As OxSceneBuilder, _
        ByVal X As Single, ByVal Y As Single, ByVal W As Single, ByVal H As Single, _
        ByVal Effect As String)
    Surface.StrokeRect X, Y, W, H, mLook(IIf(Effect = "sunken", 5, 4)), 255, 0.75
End Sub

Private Sub PaintDropButtonEdge(ByVal Surface As OxSceneBuilder, _
        ByVal X As Single, ByVal Y As Single, ByVal W As Single, ByVal H As Single)
End Sub

Private Sub PaintCheckGlyph(ByVal Core As OxControlCore, ByVal Surface As OxSceneBuilder, _
        ByVal BoxX As Single, ByVal BoxY As Single, ByVal Checked As Boolean)
    Const SIDE As Single = 9
    If Checked Then
        Surface.RoundRect BoxX + 0.375, BoxY + 0.375, SIDE, SIDE, 1.5, mLook(IIf(Core.Enabled, 5, 3)), 255, mLook(IIf(Core.Enabled, 5, 3)), 255, 0.75
        Surface.Line BoxX + 2.4, BoxY + 5, BoxX + 4.2, BoxY + 6.9, mLook(6), 255, 1.2
        Surface.Line BoxX + 4.2, BoxY + 6.9, BoxX + 7.5, BoxY + 3, mLook(6), 255, 1.2
    Else
        Surface.RoundRect BoxX + 0.375, BoxY + 0.375, SIDE, SIDE, 1.5, OxThemeFaceColor(Core.Kind, Core.Pressed, Core.Enabled), 255, mLook(3), 255, 0.75
    End If
End Sub

Private Sub PaintOptionGlyph(ByVal Core As OxControlCore, ByVal Surface As OxSceneBuilder, _
        ByVal GlyphX As Single, ByVal GlyphY As Single, ByVal Checked As Boolean)
    Const SIDE As Single = 9
    Dim Color As Long
    Color = mLook(IIf(Core.Enabled And Checked, 5, 3))
    Surface.Ellipse GlyphX + 0.375, GlyphY + 0.375, SIDE, SIDE, OxThemeFaceColor(Core.Kind, Core.Pressed, Core.Enabled), 255, Color, 255, 0.75
    If Checked Then Surface.Ellipse GlyphX + 2.625, GlyphY + 2.625, 4.5, 4.5, Color, 255, Color, 255, 0
End Sub
