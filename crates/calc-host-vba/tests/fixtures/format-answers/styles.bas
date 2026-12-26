Option Explicit
' What happens to cells when a cell style is changed, and what a style says of itself (dc-3zb90, dc-lj4j5).
' Save a new macro workbook in a folder of its own, import this module and run AskStyles. Each question has a workbook
' of its own and catches its own error. The answers go to style-questions.tsv beside the workbook, which also gets
' files named dna_ that can be deleted afterwards.
Private w As Worksheet, b As Workbook, r As String

Public Sub AskStyles()
 Dim one, a
 If ThisWorkbook.Path = "" Then Err.Raise 5, , "Save this workbook in a folder of its own first."
 Open ThisWorkbook.Path & "\style-questions.tsv" For Output As #6
 For Each one In Array("NormalFont", "NormalName", "NormalBold", "NormalOther", "NormalSaved", "InUse", "InUseParts", "InUseOwn", "UsedOften", "Includes", "IncludesOff", "ApplyParts", "StyleBorders", "StyleBordersCells", "StyleFacts", "FactsNormal", "BuiltIns", "BuiltInChanged", "DeleteUsed", "DeleteBuiltIn", "DeleteNormal", "Based", "BasedInclude", "Twice", "OtherSheets", "RowsColumns", "Interiors", "FontMembers", "Undone", "SheetSaved", "Protected")
  Set b = Workbooks.Add(xlWBATWorksheet): Set w = b.Worksheets(1): w.Name = "Data": r = ""
  a = Application.Run("'" & ThisWorkbook.Name & "'!Q_" & one)
  Print #6, one & vbTab & a
  Application.DisplayAlerts = False
  On Error Resume Next: b.Close False: On Error GoTo 0
  Application.DisplayAlerts = True
 Next
 Close #6
End Sub

Private Function Look(ByVal at As String) As String
 With w.Range(at)
  Look = at & "=" & .Style.Name & "," & .Font.Name & "," & .Font.Size & "," & IIf(.Font.Bold, "b", "") & IIf(.Font.Italic, "i", "") & "," & Hex(.Font.Color) & "," & IIf(.Interior.Pattern = xlNone, "none", Hex(.Interior.Color)) & "," & .NumberFormat & "," & .HorizontalAlignment & "," & IIf(.WrapText, "w", "") & "," & .Borders(xlEdgeBottom).LineStyle & "/" & .Borders(xlEdgeLeft).LineStyle & "," & IIf(.Locked, "", "open") & "; "
 End With
End Function
Private Function Looks(ParamArray at()) As String
 Dim one: For Each one In at: Looks = Looks & Look(CStr(one)): Next
End Function
Private Sub Cells5()
 w.Range("A1:F1").Value = 12.5: w.Range("B1").Font.Bold = True: w.Range("C1").Font.Size = 14: w.Range("D1").NumberFormat = "0.00": w.Range("E1").Interior.Color = 65535: w.Range("F1").Font.Name = "Courier New"
End Sub
Private Function Failed() As String
 Failed = r & " then error " & Err.Number & " " & Err.Description
End Function

Public Function Q_NormalFont() As String
 On Error GoTo No
 Cells5: r = w.StandardWidth & " " & w.StandardHeight & " " & w.Rows(1).RowHeight & " " & w.Columns(8).Width & " | "
 b.Styles("Normal").Font.Size = 9: r = r & Looks("A1", "B1", "C1", "D1", "E1", "F1", "H9") & w.StandardWidth & " " & w.StandardHeight & " " & w.Rows(1).RowHeight & " " & w.Rows(9).RowHeight & " " & w.Columns(8).Width & " " & w.Columns(8).ColumnWidth
 b.Styles("Normal").Font.Size = 20: r = r & " | " & Look("A1") & w.StandardWidth & " " & w.StandardHeight & " " & w.Rows(9).RowHeight & " " & w.Columns(8).Width & " " & w.Columns(8).ColumnWidth
 Q_NormalFont = r: Exit Function
No: Q_NormalFont = Failed()
End Function
Public Function Q_NormalName() As String
 On Error GoTo No
 Cells5: b.Styles("Normal").Font.Name = "Arial": r = Looks("A1", "B1", "C1", "D1", "F1"): b.Styles("Normal").Font.Size = 10: r = r & "| " & Looks("A1", "B1", "C1", "D1", "F1") & w.StandardWidth & " " & w.StandardHeight & " " & w.Columns(8).Width
 Q_NormalName = r: Exit Function
No: Q_NormalName = Failed()
End Function
Public Function Q_NormalBold() As String
 On Error GoTo No
 Cells5: b.Styles("Normal").Font.Bold = True: b.Styles("Normal").Font.Color = 255: r = Looks("A1", "B1", "C1", "D1", "F1"): b.Styles("Normal").Font.Bold = False: r = r & "| " & Looks("A1", "B1", "C1")
 Q_NormalBold = r: Exit Function
No: Q_NormalBold = Failed()
End Function
Public Function Q_NormalOther() As String
 On Error GoTo No
 Cells5: With b.Styles("Normal"): .NumberFormat = "0.0": .HorizontalAlignment = xlCenter: .WrapText = True: .Interior.Color = 13434879: .Locked = False: End With
 r = Looks("A1", "B1", "C1", "D1", "E1", "H9")
 Q_NormalOther = r: Exit Function
No: Q_NormalOther = Failed()
End Function
Public Function Q_NormalSaved() As String
 On Error GoTo No
 Dim p As String: p = ThisWorkbook.Path & "\dna_normal.xlsx": Cells5: w.Columns(2).ColumnWidth = 20: b.Styles("Normal").Font.Name = "Arial": b.Styles("Normal").Font.Size = 10
 Application.DisplayAlerts = False: b.SaveAs p, 51: b.Close False: Set b = Workbooks.Open(p): Set w = b.Worksheets(1)
 Q_NormalSaved = Looks("A1", "B1", "C1", "F1") & w.StandardWidth & " " & w.StandardHeight & " " & w.Columns(1).Width & " " & w.Columns(2).Width & " " & w.Columns(2).ColumnWidth: Exit Function
No: Q_NormalSaved = Failed()
End Function
Private Function Mine() As Style
 Set Mine = b.Styles.Add("Mine")
End Function
Public Function Q_InUse() As String
 On Error GoTo No
 Dim s As Style: Set s = Mine: w.Range("A1:C1").Value = 12.5: w.Range("A1:C1").Style = "Mine": w.Range("B1").Font.Bold = True: w.Range("C1").Interior.Color = 255
 s.Font.Size = 16: s.Font.Color = 32768: s.Interior.Color = 65535: s.NumberFormat = "0.000": r = Looks("A1", "B1", "C1", "D1") & w.Rows(1).RowHeight
 Q_InUse = r: Exit Function
No: Q_InUse = Failed()
End Function
Public Function Q_InUseParts() As String
 On Error GoTo No
 Dim s As Style: Set s = Mine: w.Range("A1:C1").Value = 12.5: w.Range("A1:C1").Style = "Mine": w.Range("B1").WrapText = True: w.Range("C1").Borders(xlEdgeLeft).LineStyle = xlContinuous
 s.HorizontalAlignment = xlRight: s.Borders(xlBottom).LineStyle = xlContinuous: s.Locked = False: r = Looks("A1", "B1", "C1")
 Q_InUseParts = r: Exit Function
No: Q_InUseParts = Failed()
End Function
Public Function Q_InUseOwn() As String
 On Error GoTo No
 Dim s As Style: Set s = Mine: w.Range("A1").Style = "Mine": w.Range("A1").Font.Bold = True: w.Range("A1").Font.Bold = False: s.Font.Size = 16: r = Look("A1")
 w.Range("B1").Style = "Mine": w.Range("B1").Font.Size = 16: s.Font.Size = 8: r = r & Look("B1"): w.Range("A1:B1").Style = "Mine": r = r & Looks("A1", "B1")
 Q_InUseOwn = r: Exit Function
No: Q_InUseOwn = Failed()
End Function
Public Function Q_UsedOften() As String
 On Error GoTo No
 w.Range("A1").Style = "Good": w.Range("B1").Style = "Good": w.Range("B1").Font.Italic = True: b.Styles("Good").Font.Name = "Arial": b.Styles("Good").Interior.Color = 255: r = Looks("A1", "B1")
 Q_UsedOften = r: Exit Function
No: Q_UsedOften = Failed()
End Function
Private Function Parts(ByVal s As Style) As String
 Parts = s.IncludeNumber & s.IncludeFont & s.IncludeAlignment & s.IncludeBorder & s.IncludePatterns & s.IncludeProtection & " "
End Function
Public Function Q_Includes() As String
 On Error GoTo No
 Dim one: For Each one In Array("Normal", "Good", "Comma", "Percent", "Heading 1", "Total", "Input", "Title", "20% - Accent1", "Hyperlink"): r = r & one & " ": On Error Resume Next: r = r & Parts(b.Styles(one)): On Error GoTo No: Next
 r = r & "| new " & Parts(Mine)
 Q_Includes = r: Exit Function
No: Q_Includes = Failed()
End Function
Public Function Q_IncludesOff() As String
 On Error GoTo No
 Dim s As Style: Set s = Mine: w.Range("A1").Style = "Mine": s.Font.Size = 16: s.Interior.Color = 255: s.IncludeFont = False: r = Parts(s) & Look("A1") & s.Font.Size
 s.IncludePatterns = False: r = r & " | " & Parts(s) & Look("A1"): s.Font.Size = 20: r = r & " | " & Parts(s) & Look("A1"): s.IncludeFont = True: r = r & " | " & Parts(s) & Look("A1")
 Q_IncludesOff = r: Exit Function
No: Q_IncludesOff = Failed()
End Function
Public Function Q_ApplyParts() As String
 On Error GoTo No
 Dim s As Style: Set s = Mine: s.IncludeFont = False: s.IncludeNumber = False: s.Interior.Color = 255: Cells5: w.Range("A1:F1").Style = "Mine": r = Looks("A1", "B1", "C1", "D1", "E1")
 w.Range("A1:F1").Style = "Good": r = r & "| " & Looks("B1", "C1", "D1", "E1"): w.Range("A1:F1").Style = "Comma": r = r & "| " & Looks("B1", "C1", "D1", "E1"): w.Range("A1:F1").Style = "Normal": r = r & "| " & Looks("B1", "D1", "E1")
 Q_ApplyParts = r: Exit Function
No: Q_ApplyParts = Failed()
End Function
Public Function Q_StyleBorders() As String
 On Error GoTo No
 Dim s As Style, one: Set s = Mine: r = s.Borders.Count & " " & s.Borders.LineStyle & " " & TypeName(s.Borders.Color)
 For Each one In Array(xlLeft, xlRight, xlTop, xlBottom, xlDiagonalDown, xlDiagonalUp, xlEdgeLeft, xlEdgeTop, xlEdgeBottom, xlEdgeRight, xlInsideVertical, 1, 2, 3, 4)
  On Error Resume Next: Err.Clear: s.Borders(one).LineStyle = xlContinuous: r = r & " " & one & ":" & Err.Number: Err.Clear: r = r & "," & s.Borders(one).LineStyle & "," & s.Borders(one).Weight & "," & s.Borders(one).ColorIndex: s.Borders(one).LineStyle = xlNone: On Error GoTo No
 Next
 s.Borders.LineStyle = xlContinuous: s.Borders.Weight = xlThin: r = r & " | " & s.Borders(xlTop).LineStyle & " " & s.Borders(xlDiagonalUp).LineStyle: s.Borders(xlTop).Color = 255: s.Borders(xlTop).Weight = xlThick: r = r & " " & s.Borders(xlTop).Color & " " & s.Borders(xlTop).Weight & " " & s.Borders(xlTop).LineStyle
 Q_StyleBorders = r: Exit Function
No: Q_StyleBorders = Failed()
End Function
Public Function Q_StyleBordersCells() As String
 On Error GoTo No
 Dim s As Style: Set s = Mine: w.Range("B2:C3").Style = "Mine": s.Borders(xlBottom).LineStyle = xlDouble: s.Borders(xlLeft).LineStyle = xlContinuous: r = Looks("B2", "C3")
 w.Range("B2").Borders(xlEdgeTop).LineStyle = xlContinuous: s.Borders(xlBottom).LineStyle = xlNone: r = r & "| " & Looks("B2", "C3")
 Q_StyleBordersCells = r: Exit Function
No: Q_StyleBordersCells = Failed()
End Function
Public Function Q_StyleFacts() As String
 On Error GoTo No
 Dim s As Style, one: Set s = Mine
 For Each one In Array("AddIndent", "BuiltIn", "FormulaHidden", "HorizontalAlignment", "IndentLevel", "Locked", "MergeCells", "Name", "NameLocal", "NumberFormat", "NumberFormatLocal", "Orientation", "ReadingOrder", "ShrinkToFit", "Value", "VerticalAlignment", "WrapText"): On Error Resume Next: Err.Clear: r = r & one & "=" & CallByName(s, one, VbGet): If Err.Number <> 0 Then r = r & "error " & Err.Number
 r = r & " ": On Error GoTo No: Next
 For Each one In Array("AddIndent", True, "MergeCells", True, "ReadingOrder", xlRTL, "ReadingOrder", 9, "NumberFormatLocal", "0.00", "Name", "Other", "Orientation", 45)
  If VarType(one) = vbString And Left(one, 1) Like "[A-Z]" And one <> "Other" Then
   r = r & "| " & one
  Else
   On Error Resume Next: Err.Clear: CallByName s, Split(Mid(r, InStrRev(r, "| ") + 2) & " ", " ")(0), VbLet, one: r = r & " set " & one & ":" & Err.Number: On Error GoTo No
  End If
 Next
 r = r & " -> " & s.AddIndent & " " & s.MergeCells & " " & s.ReadingOrder & " " & s.NumberFormat & " " & s.Name & " " & s.Orientation
 Q_StyleFacts = r: Exit Function
No: Q_StyleFacts = Failed()
End Function
Public Function Q_FactsNormal() As String
 On Error GoTo No
 With b.Styles("Normal"): r = .BuiltIn & " " & .Font.Name & " " & .Font.Size & " " & .Font.Color & " " & .Font.ColorIndex & " " & .Font.ThemeColor & " " & .Font.Bold & " " & .Font.Underline & " " & .Interior.Pattern & " " & .Interior.Color & " " & .Interior.ColorIndex & " " & .Borders.LineStyle & " " & .NumberFormat & " " & .HorizontalAlignment & " " & .VerticalAlignment & " " & .Locked: End With
 r = r & " | " & b.Styles.Count & " " & b.Styles(1).Name & " " & b.Styles(2).Name & " " & b.Styles(b.Styles.Count).Name
 Q_FactsNormal = r: Exit Function
No: Q_FactsNormal = Failed()
End Function
Public Function Q_BuiltIns() As String
 On Error GoTo No
 Dim s As Style: For Each s In b.Styles: r = r & s.Name & "," & s.BuiltIn & "," & s.Font.Name & "," & s.Font.Size & "," & Hex(s.Font.Color) & "," & s.Interior.Pattern & "," & Hex(s.Interior.Color) & "," & s.NumberFormat & "; ": Next
 Q_BuiltIns = r: Exit Function
No: Q_BuiltIns = Failed()
End Function
Public Function Q_BuiltInChanged() As String
 On Error GoTo No
 Dim s As Style: Set s = b.Styles("Comma"): w.Range("A1").Value = 1234.5: w.Range("A1").Style = "Comma": s.NumberFormat = "#,##0": r = Look("A1") & w.Range("A1").Text & " " & s.BuiltIn & " " & Parts(s): s.Font.Bold = True: r = r & Look("A1") & Parts(s)
 Q_BuiltInChanged = r: Exit Function
No: Q_BuiltInChanged = Failed()
End Function
Public Function Q_DeleteUsed() As String
 On Error GoTo No
 Dim s As Style: Set s = Mine: s.Interior.Color = 255: s.Font.Size = 16: w.Range("A1:B1").Style = "Mine": w.Range("B1").Font.Bold = True: s.Delete: r = Looks("A1", "B1") & b.Styles.Count
 On Error Resume Next: r = r & " " & s.Name: r = r & " " & Err.Number
 Q_DeleteUsed = r: Exit Function
No: Q_DeleteUsed = Failed()
End Function
Public Function Q_DeleteBuiltIn() As String
 On Error GoTo No
 w.Range("A1").Style = "Good": b.Styles("Good").Delete: r = Look("A1") & b.Styles.Count: On Error Resume Next: r = r & " " & b.Styles("Good").Name: r = r & " " & Err.Number: Err.Clear: w.Range("A1").Style = "Good": r = r & " " & Err.Number
 Q_DeleteBuiltIn = r: Exit Function
No: Q_DeleteBuiltIn = Failed()
End Function
Public Function Q_DeleteNormal() As String
 On Error GoTo No
 r = "x": b.Styles("Normal").Delete: r = r & b.Styles.Count
 Q_DeleteNormal = r: Exit Function
No: Q_DeleteNormal = Failed()
End Function
Public Function Q_Based() As String
 On Error GoTo No
 Dim s As Style: w.Range("A1").Font.Bold = True: w.Range("A1").Interior.Color = 255: w.Range("A1").Borders(xlEdgeBottom).LineStyle = xlContinuous: Set s = b.Styles.Add("Two", w.Range("A1")): r = s.Font.Bold & " " & s.Interior.Color & " " & s.Borders(xlBottom).LineStyle & " " & Parts(s) & w.Range("A1").Style.Name
 w.Range("C1").Style = s: r = r & " | " & Look("C1")
 Q_Based = r: Exit Function
No: Q_Based = Failed()
End Function
Public Function Q_BasedInclude() As String
 On Error GoTo No
 Dim s As Style: w.Range("A1").Style = "Comma": Set s = b.Styles.Add("Three", w.Range("A1")): r = Parts(s) & s.NumberFormat: s.IncludeNumber = False: s.IncludeNumber = True: r = r & " " & Parts(s) & s.NumberFormat
 Q_BasedInclude = r: Exit Function
No: Q_BasedInclude = Failed()
End Function
Public Function Q_Twice() As String
 On Error GoTo No
 Call Mine: On Error Resume Next: b.Styles.Add "mine": r = Err.Number & " " & Err.Description: Err.Clear: b.Styles.Add "": r = r & " | " & Err.Number: Err.Clear: b.Styles.Add "Good": r = r & " | " & Err.Number
 Q_Twice = r: Exit Function
No: Q_Twice = Failed()
End Function
Public Function Q_OtherSheets() As String
 On Error GoTo No
 Dim s As Style, x As Worksheet: Set s = Mine: Set x = b.Worksheets.Add(After:=w): x.Range("A1").Style = "Mine": x.Range("B1").Value = 1: s.Font.Size = 16: b.Styles("Normal").Font.Italic = True: Set w = x: r = Looks("A1", "B1")
 Q_OtherSheets = r: Exit Function
No: Q_OtherSheets = Failed()
End Function
Public Function Q_RowsColumns() As String
 On Error GoTo No
 Dim s As Style: Set s = Mine: w.Columns(2).Style = "Mine": w.Rows(5).Font.Bold = True: w.Columns(4).NumberFormat = "0.00": s.Font.Size = 16: b.Styles("Normal").Font.Name = "Arial": r = Looks("B9", "A5", "B5", "D9", "D5")
 Q_RowsColumns = r: Exit Function
No: Q_RowsColumns = Failed()
End Function
Public Function Q_Interiors() As String
 On Error GoTo No
 Dim s As Style: Set s = Mine: w.Range("A1").Style = "Mine": s.Interior.ThemeColor = 5: s.Interior.TintAndShade = 0.4: r = Hex(w.Range("A1").Interior.Color) & " " & w.Range("A1").Interior.ThemeColor: s.Interior.Pattern = xlGray50: s.Interior.PatternColor = 255: r = r & " " & w.Range("A1").Interior.Pattern & " " & w.Range("A1").Interior.PatternColor: s.Interior.ColorIndex = xlNone: r = r & " " & w.Range("A1").Interior.Pattern & " " & Parts(s)
 Q_Interiors = r: Exit Function
No: Q_Interiors = Failed()
End Function
Public Function Q_FontMembers() As String
 On Error GoTo No
 Dim s As Style: Set s = Mine: w.Range("A1").Style = "Mine": With s.Font: .Underline = xlUnderlineStyleSingle: .Strikethrough = True: .ThemeColor = 5: .TintAndShade = -0.25: .FontStyle = "Bold Italic": End With
 With w.Range("A1").Font: r = .Underline & " " & .Strikethrough & " " & .ThemeColor & " " & Format(.TintAndShade, "0.00") & " " & .FontStyle & " " & Hex(.Color): End With
 s.Font.ThemeFont = xlThemeFontMajor: r = r & " " & w.Range("A1").Font.Name & " " & w.Range("A1").Font.ThemeFont: s.Font.Name = "Arial": r = r & " " & w.Range("A1").Font.ThemeFont
 Q_FontMembers = r: Exit Function
No: Q_FontMembers = Failed()
End Function
Public Function Q_Undone() As String
 On Error GoTo No
 Dim s As Style: Set s = Mine: w.Range("A1").Style = "Mine": w.Range("A1").Font.Bold = True: w.Range("A1").ClearFormats: r = Look("A1"): w.Range("A1").Style = "Mine": s.Font.Size = 16: w.Range("A1").Copy: w.Range("B1").PasteSpecial xlPasteFormats: Application.CutCopyMode = False: s.Font.Size = 9: r = r & Looks("A1", "B1")
 Q_Undone = r: Exit Function
No: Q_Undone = Failed()
End Function
Public Function Q_SheetSaved() As String
 On Error GoTo No
 Dim p As String, x As Worksheet: p = ThisWorkbook.Path & "\dna_sheet": w.Range("A1").Value = "first": Set x = b.Worksheets.Add(After:=w): x.Name = "Second": x.Range("A1").Value = "second": w.Activate: Application.DisplayAlerts = False
 x.SaveAs p & ".csv", xlCSV: r = b.Name & " " & ActiveSheet.Name & " " & b.Worksheets(1).Name & "," & b.Worksheets(2).Name & " ": Dim t As String: Open p & ".csv" For Input As #5: Line Input #5, t: Close #5: r = r & t
 w.SaveAs p & ".xlsx", 51: r = r & " " & b.Name & " " & ActiveSheet.Name & " " & b.FileFormat
 Q_SheetSaved = r: Exit Function
No: Q_SheetSaved = Failed()
End Function
Public Function Q_Protected() As String
 On Error GoTo No
 Dim s As Style: Set s = Mine: w.Range("A1").Style = "Mine": w.Protect: s.Font.Size = 16: r = Look("A1")
 Q_Protected = r: Exit Function
No: Q_Protected = Failed()
End Function
