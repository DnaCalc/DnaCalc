Option Explicit

Public Sub RecordedFontTheme()
    Range("A1:E1").Select
    With Selection.Font
        .ThemeColor = xlThemeColorAccent1
        .TintAndShade = -0.25
        .Bold = True
    End With
    Observe 2, 1, Selection.Font.Color
    Observe 2, 2, Selection.Font.ThemeColor
    Observe 2, 3, Selection.Font.TintAndShade
End Sub

Public Sub RecordedSolidThemeFill()
    Range("A2:E2").Select
    With Selection.Interior
        .Pattern = xlSolid
        .PatternColorIndex = xlAutomatic
        .ThemeColor = xlThemeColorAccent2
        .TintAndShade = 0.4
        .PatternTintAndShade = 0
    End With
    Observe 3, 1, Selection.Interior.Color
    Observe 3, 2, Selection.Interior.ThemeColor
End Sub

Public Sub ColorIndexAndAutomatic()
    With Range("A2")
        .Font.ColorIndex = 3
        .Interior.ColorIndex = 6
        Observe 4, 1, .Font.Color
        Observe 4, 2, .Interior.Color
        .Font.ColorIndex = xlAutomatic
        Observe 4, 3, .Font.ColorIndex
    End With
End Sub

Public Sub ExplicitFontAndFill()
    With Range("A3")
        .Font.Color = RGB(33, 72, 131)
        .Interior.Color = RGB(243, 230, 182)
        Observe 5, 1, .Font.Color
        Observe 5, 2, .Interior.Color
        Observe 5, 3, .Interior.Pattern
    End With
End Sub

Public Sub FontAttributes()
    With Range("A2:A4").Font
        .Name = "Arial"
        .Size = 14
        .Italic = True
        .Underline = xlUnderlineStyleSingle
        .Strikethrough = True
        Observe 6, 1, .Name
        Observe 6, 2, .Size
        Observe 6, 3, .Underline
    End With
End Sub

Public Sub EdgeBorder()
    Range("A1:E1").Select
    With Selection.Borders(xlEdgeBottom)
        .LineStyle = xlContinuous
        .Color = RGB(26, 78, 127)
        .Weight = xlMedium
        Observe 7, 1, .Weight
        Observe 7, 2, .Color
    End With
End Sub

Public Sub GridAndDiagonal()
    With Range("B2:C4").Borders
        .LineStyle = xlContinuous
        .Weight = xlThin
    End With
    Range("B2").Borders(xlDiagonalDown).LineStyle = xlDash
    Observe 8, 1, Range("B2:C4").Borders(xlInsideHorizontal).LineStyle
    Observe 8, 2, Range("B2").Borders(xlDiagonalDown).LineStyle
End Sub

Public Sub BorderAroundTable()
    Range("A1:E6").BorderAround Weight:=xlThick, Color:=RGB(65, 85, 105)
    Observe 9, 1, Range("A1:E6").Borders(xlEdgeRight).Weight
    Observe 9, 2, Range("A1:E6").Borders(xlEdgeRight).Color
End Sub

Public Sub NumericDisplay()
    With Range("C2")
        .NumberFormat = "0.0000"
        Observe 10, 1, .NumberFormat
        Observe 10, 2, .Text
        Observe 10, 3, .Value2
    End With
End Sub

Public Sub TextNumberFormat()
    Range("G2").NumberFormat = "@"
    Range("G2").Value2 = "0017"
    Observe 11, 1, TypeName(Range("G2").Value2)
    Observe 11, 2, Range("G2").Text
End Sub

Public Sub AlignmentAndWrap()
    With Range("A2:E2")
        .HorizontalAlignment = xlCenter
        .VerticalAlignment = xlCenter
        .WrapText = True
        Observe 12, 1, .HorizontalAlignment
        Observe 12, 2, .WrapText
    End With
End Sub

Public Sub SizeAndHide()
    Columns("A:B").ColumnWidth = 19.25
    Rows(2).RowHeight = 24
    Rows(4).Hidden = True
    Observe 13, 1, Columns("A").ColumnWidth
    Observe 13, 2, Rows(2).RowHeight
    Observe 13, 3, Rows(4).Hidden
End Sub

Public Sub FitColumn()
    Range("G2").Value2 = "Quarterly allocation subtotal"
    Columns("G").AutoFit
    Observe 14, 1, Columns("G").ColumnWidth
End Sub

Public Sub ClearFormatsOnly()
    Range("A2:B2").Interior.Color = RGB(170, 190, 210)
    Range("B2").NumberFormat = "0.00"
    Range("A2:B2").ClearFormats
    Observe 15, 1, Range("A2").Value2
    Observe 15, 2, Range("B2").NumberFormat
    Observe 15, 3, Range("B2").Interior.ColorIndex
End Sub

Public Sub RecordedFontLightDark()
    Range("A2").Select
    With Selection.Font
        .ThemeColor = xlThemeColorDark1
        .TintAndShade = 0
    End With
    Range("A3").Select
    With Selection.Font
        .ThemeColor = xlThemeColorLight1
        .TintAndShade = 0
    End With
    Observe 16, 1, Range("A2").Font.Color
    Observe 16, 2, Range("A3").Font.Color
End Sub
