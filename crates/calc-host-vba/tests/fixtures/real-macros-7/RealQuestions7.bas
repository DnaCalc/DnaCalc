Attribute VB_Name = "RealQuestions7"
Option Explicit
' Copies out of merged areas, pastes on a protected sheet, page breaks of selected sheets, styles by name.
' Run AskReal7 in a new macro-enabled workbook that is saved in a folder; the answers go to real-macros-7.tsv beside it.
' Nothing is printed, no window needs an answer. The workbook can be thrown away afterwards.
Private Doing As String
Private Found As String

Private Function Seen(ByVal R As Range) As String
    Dim C As Range, M As String
    For Each C In R.Cells
        M = "-"
        If C.MergeCells Then M = C.MergeArea.Address(False, False)
        Seen = Seen & C.Address(False, False) & "=" & C.Formula & ";" & C.Interior.ColorIndex & ";" & C.Font.Bold & ";" & C.Locked & ";" & M & " | "
    Next
End Function

Private Sub Ready(ByVal S As Worksheet)
    S.Unprotect
    S.Cells.UnMerge
    S.Cells.Clear
    S.Cells.FormatConditions.Delete
    S.Range("B2").Value = "Joined"
    S.Range("B2:C3").Merge
    S.Range("B2").Interior.ColorIndex = 6
    S.Range("E2").Value = 7
    S.Range("E2").Font.Bold = True
    S.Range("E2").Interior.ColorIndex = 4
    S.Range("E2").FormatConditions.Add xlCellValue, xlGreater, "5"
    S.Range("H1:H12").Locked = False
End Sub

Private Sub Guard(ByVal S As Worksheet)
    S.Protect
End Sub

Private Sub Act(ByVal S As Worksheet, ByVal T As Worksheet, ByVal I As Long)
    Select Case I
    Case 1: Doing = "copy the first cell of a merged area": S.Range("B2").Copy S.Range("J2"): Found = Seen(S.Range("J2:K3"))
    Case 2: Doing = "copy another cell of it": S.Range("C3").Copy S.Range("J2"): Found = Seen(S.Range("J2:K3"))
    Case 3: Doing = "copy a part of it": S.Range("B2:C2").Copy S.Range("J2"): Found = Seen(S.Range("J2:K3"))
    Case 4: Doing = "copy more than a part": S.Range("A2:B2").Copy S.Range("J2"): Found = Seen(S.Range("J2:L3"))
    Case 5: Doing = "copy the first cell, paste values": S.Range("B2").Copy: S.Range("J2").PasteSpecial xlPasteValues: Found = Seen(S.Range("J2:K3"))
    Case 6: Doing = "copy the first cell, paste formats": S.Range("B2").Copy: S.Range("J2").PasteSpecial xlPasteFormats: Found = Seen(S.Range("J2:K3"))
    Case 7: Doing = "copy the first cell, paste formulas": S.Range("B2").Copy: S.Range("J2").PasteSpecial xlPasteFormulas: Found = Seen(S.Range("J2:K3"))
    Case 8: Doing = "copy the first cell, Paste": S.Range("B2").Copy: S.Range("J2").Select: S.Paste: Found = Seen(S.Range("J2:K3")) & Selection.Address
    Case 9: Doing = "copy into the first cell of a merged area": S.Range("E2").Copy S.Range("B2"): Found = Seen(S.Range("B2:C3"))
    Case 10: Doing = "copy into another cell of it": S.Range("E2").Copy S.Range("C3"): Found = Seen(S.Range("B2:C3"))
    Case 11: Doing = "values into the first cell of it": S.Range("E2").Copy: S.Range("B2").PasteSpecial xlPasteValues: Found = Seen(S.Range("B2:C3"))
    Case 12: Doing = "values into another cell of it": S.Range("E2").Copy: S.Range("C3").PasteSpecial xlPasteValues: Found = Seen(S.Range("B2:C3"))
    Case 13: Doing = "cut the first cell of a merged area": S.Range("B2").Cut S.Range("J2"): Found = Seen(S.Range("B2:C3")) & Seen(S.Range("J2:K3"))
    Case 14: Doing = "first cell onto several cells": S.Range("B2").Copy S.Range("J2:M5"): Found = Seen(S.Range("J2:M5"))
    Case 15: Doing = "protected: copy into an unlocked cell": Guard S: S.Range("E2").Copy S.Range("H2"): Found = Seen(S.Range("H2")) & S.Range("H2").FormatConditions.Count
    Case 16: Doing = "protected: PasteSpecial all": Guard S: S.Range("E2").Copy: S.Range("H2").PasteSpecial xlPasteAll: Found = Seen(S.Range("H2")) & S.Range("H2").FormatConditions.Count
    Case 17: Doing = "protected: PasteSpecial formats": Guard S: S.Range("E2").Copy: S.Range("H2").PasteSpecial xlPasteFormats: Found = Seen(S.Range("H2")) & S.Range("H2").FormatConditions.Count
    Case 18: Doing = "protected: PasteSpecial values": Guard S: S.Range("E2").Copy: S.Range("H2").PasteSpecial xlPasteValues: Found = Seen(S.Range("H2")) & S.Range("H2").FormatConditions.Count
    Case 19: Doing = "protected: PasteSpecial rules merged": Guard S: S.Range("E2").Copy: S.Range("H2").PasteSpecial xlPasteAllMergingConditionalFormats: Found = Seen(S.Range("H2")) & S.Range("H2").FormatConditions.Count
    Case 20: Doing = "protected: PasteSpecial validation": Guard S: S.Range("E2").Copy: S.Range("H2").PasteSpecial xlPasteValidation: Found = Seen(S.Range("H2"))
    Case 21: Doing = "protected: from another sheet": T.Range("E2").Interior.ColorIndex = 3: Guard S: T.Range("E2").Copy S.Range("H2"): Found = Seen(S.Range("H2"))
    Case 22: Doing = "protected: into a locked cell": Guard S: S.Range("E2").Copy S.Range("G2"): Found = Seen(S.Range("G2"))
    Case 23: Doing = "protected: locked and unlocked cells": Guard S: S.Range("E2:F2").Copy S.Range("G2"): Found = Seen(S.Range("G2:H2"))
    Case 24: Doing = "protected: AutoFill": Guard S: S.Range("H2").Value = 1: S.Range("H2").AutoFill S.Range("H2:H5"), xlFillSeries: Found = Seen(S.Range("H2:H5"))
    Case 25: Doing = "protected: FillDown": Guard S: S.Range("H2").Value = 1: S.Range("H2:H4").FillDown: Found = Seen(S.Range("H2:H4"))
    Case 26: Doing = "protected: clear an unlocked cell": Guard S: S.Range("H2").Clear: Found = Seen(S.Range("H2"))
    Case 27: Doing = "protected: ClearFormats": Guard S: S.Range("H2").ClearFormats: Found = Seen(S.Range("H2"))
    Case 28: Doing = "protected, formatting allowed: formats": S.Protect AllowFormattingCells:=True: S.Range("E2").Copy: S.Range("H2").PasteSpecial xlPasteFormats: Found = Seen(S.Range("H2")) & S.Range("H2").FormatConditions.Count
    Case 29: Doing = "protected for people only: copy": S.Protect UserInterfaceOnly:=True: S.Range("E2").Copy S.Range("G2"): Found = Seen(S.Range("G2")) & S.Range("G2").FormatConditions.Count
    Case 30: Doing = "page breaks of one selected sheet": S.Select: ActiveWindow.SelectedSheets.HPageBreaks.Add Before:=S.Range("A9"): Found = Breaks(S, T)
    Case 31: Doing = "vertical": ActiveWindow.SelectedSheets.VPageBreaks.Add Before:=S.Range("F1"): Found = Breaks(S, T)
    Case 32: Doing = "of two selected sheets": ThisWorkbook.Worksheets(Array(S.Name, T.Name)).Select: ActiveWindow.SelectedSheets.HPageBreaks.Add Before:=ActiveSheet.Range("A20"): Found = Breaks(S, T)
    Case 33: Doing = "count of two selected sheets": Found = ActiveWindow.SelectedSheets.HPageBreaks.Count
    Case 34: Doing = "add with a cell of the other sheet": ActiveWindow.SelectedSheets.HPageBreaks.Add Before:=T.Range("A30"): Found = Breaks(S, T)
    Case 35: Doing = "parent of the breaks": Found = TypeName(ActiveWindow.SelectedSheets.HPageBreaks.Parent)
    Case 36: Doing = "Worksheets.HPageBreaks": S.Select: Found = ThisWorkbook.Worksheets.HPageBreaks.Count
    Case 37: Doing = "Sheets(Array).HPageBreaks": Found = ThisWorkbook.Sheets(Array(S.Name, T.Name)).HPageBreaks.Count
    Case 38: Doing = "ResetAllPageBreaks": S.ResetAllPageBreaks: Found = Breaks(S, T)
    Case 39: Doing = "style by a German name": Found = ThisWorkbook.Styles("Standard").Name
    Case 40: Doing = "Style put by a German name": S.Range("J1").Style = "Standard": Found = S.Range("J1").Style.Name
    Case 41: Doing = "style in other letters": Found = ThisWorkbook.Styles("NORMAL").Name & "," & ThisWorkbook.Styles("percent").NameLocal
    Case 42: Doing = "add a style of a built-in name": Found = ThisWorkbook.Styles.Add("Input").BuiltIn
    Case 43: Doing = "add a style of a German name": Found = ThisWorkbook.Styles.Add("Eingabe").BuiltIn
    Case 44: Doing = "name put of a built-in style": Found = ThisWorkbook.Styles("Percent").Value & "," & ThisWorkbook.Styles("Percent").BuiltIn
    Case 45: Doing = "the Ribbon bar": Found = Ribbon()
    Case 46: Doing = "the Ribbon bar after MinimizeRibbon": CommandBars.ExecuteMso "MinimizeRibbon": DoEvents: Found = Ribbon()
    Case 47: Doing = "the Ribbon bar after it again": CommandBars.ExecuteMso "MinimizeRibbon": DoEvents: Found = Ribbon()
    Case 48: Doing = "a second control of the Ribbon bar": Found = CommandBars("Ribbon").Controls(2).Caption
    End Select
End Sub

Private Function Ribbon() As String
    Dim C As Object
    Ribbon = "bar " & CommandBars("Ribbon").Height & "x" & CommandBars("Ribbon").Width & " controls " & CommandBars("Ribbon").Controls.Count
    On Error Resume Next
    Ribbon = Ribbon & " pressed " & CommandBars.GetPressedMso("MinimizeRibbon")
    For Each C In CommandBars("Ribbon").Controls
        Ribbon = Ribbon & " | " & TypeName(C)
        Ribbon = Ribbon & " id " & C.ID
        Ribbon = Ribbon & " type " & C.Type
        Ribbon = Ribbon & " caption " & C.Caption
        Ribbon = Ribbon & " size " & C.Height & "x" & C.Width
        Ribbon = Ribbon & " visible " & C.Visible & " enabled " & C.Enabled & " builtin " & C.BuiltIn
    Next
End Function

Private Function Breaks(ByVal S As Worksheet, ByVal T As Worksheet) As String
    Dim I As Long
    Breaks = "first:"
    For I = 1 To S.HPageBreaks.Count: Breaks = Breaks & " " & S.HPageBreaks(I).Location.Address(False, False): Next
    For I = 1 To S.VPageBreaks.Count: Breaks = Breaks & " " & S.VPageBreaks(I).Location.Address(False, False): Next
    Breaks = Breaks & " second:"
    For I = 1 To T.HPageBreaks.Count: Breaks = Breaks & " " & T.HPageBreaks(I).Location.Address(False, False): Next
End Function

Public Sub AskReal7()
    Dim S As Worksheet, T As Worksheet, I As Long, Told As String
    Application.DisplayAlerts = False
    Set S = ThisWorkbook.Worksheets.Add
    S.Name = "Asked"
    Set T = ThisWorkbook.Worksheets.Add(After:=S)
    T.Name = "Second"
    T.Range("A1:J60").Value = 1
    S.Activate
    Open ThisWorkbook.Path & Application.PathSeparator & "real-macros-7.tsv" For Output As #9
    Print #9, "version" & vbTab & Application.Version & " " & Application.Build
    Print #9, "action" & vbTab & "error" & vbTab & "found"
    For I = 1 To 48
        If I < 30 Then Ready S
        If I = 30 Then Ready S: S.Range("A1:J60").Value = 1
        Told = "": Found = ""
        On Error Resume Next
        Act S, T, I
        If Err.Number <> 0 Then Told = Err.Number & " " & Err.Description: Err.Clear
        Application.CutCopyMode = False
        On Error GoTo 0
        If Told <> "" And I < 30 Then Found = "after the error: " & Seen(S.Range("B2:C3")) & Seen(S.Range("G2:H2")) & Seen(S.Range("J2:K3"))
        Print #9, I & " " & Doing & vbTab & Told & vbTab & Found
    Next
    Close #9
    S.Unprotect
    Application.DisplayAlerts = True
End Sub
