Attribute VB_Name = "RibbonCommandQuestions"
Option Explicit
' The ribbon's commands by code: CommandBars.ExecuteMso and what CommandBars tells of a command (dc-3zb90). Save a new
' macro workbook in a folder of its own, import this module, run AskRibbonCommands. The answers go to
' ribbon-command-questions.tsv beside the workbook. The ribbon is collapsed and shown again. No window needs an answer.
Private Sub Say(ByVal what As String, ByVal answer As String)
 Print #8, what & vbTab & Replace(Replace(answer, vbLf, "|"), vbCr, "^")
End Sub

Private Function Caught() As String
 If Err.Number = 0 Then Caught = "done" Else Caught = "error " & Err.Number & " " & Err.Description
End Function

Private Sub Tell(ByVal id As String)
 Dim v, member
 On Error Resume Next
 For Each member In Array("GetLabelMso", "GetEnabledMso", "GetVisibleMso", "GetPressedMso")
  Err.Clear: v = Empty: v = CallByName(Application.CommandBars, member, VbMethod, id)
  If Err.Number = 0 Then Say member & " " & id, TypeName(v) & " " & v Else Say member & " " & id, Caught()
 Next
 Err.Clear: Set v = Application.CommandBars.GetImageMso(id, 16, 16)
 If Err.Number = 0 Then Say "GetImageMso " & id, TypeName(v) & " " & v.Type Else Say "GetImageMso " & id, Caught()
End Sub

Private Function Look(ByVal w As Worksheet) As String
 Look = Selection.Address(False, False) & " bold " & w.Range("A1").Font.Bold & " mode " & Application.CutCopyMode & " C1 " & w.Range("C1").Formula & " used " & w.UsedRange.Address(False, False)
End Function

Private Sub Run(ByVal w As Worksheet, ByVal id As String)
 On Error Resume Next
 Err.Clear: Application.CommandBars.ExecuteMso id
 Dim how As String: how = Caught()
 Say "run " & id, how & ", at once: " & Look(w)
 DoEvents
 Say "run " & id & " later", Look(w)
End Sub

Private Sub Bar(ByVal what As String)
 Dim b As Object, member, v
 On Error Resume Next
 Set b = Application.CommandBars("Ribbon")
 For Each member In Split("Name NameLocal Type Position Visible Enabled BuiltIn Left Top Width Height RowIndex Protection")
  Err.Clear: v = Empty: v = CallByName(b, member, VbGet)
  If Err.Number = 0 Then Say "bar " & what & " " & member, TypeName(v) & " " & v Else Say "bar " & what & " " & member, "error " & Err.Number & " " & Err.Description
 Next
 Err.Clear: v = Empty: v = Application.CommandBars.GetPressedMso("HideRibbon"): Say "bar " & what & " HideRibbon", v & " " & Err.Number
 Err.Clear: v = Empty: v = Application.CommandBars.GetPressedMso("MinimizeRibbon"): Say "bar " & what & " MinimizeRibbon", v & " " & Err.Number
 Err.Clear: v = Empty: v = Application.ExecuteExcel4Macro("GET.TOOLBAR(7,""Ribbon"")"): Say "bar " & what & " GET.TOOLBAR", v & " " & Err.Number
End Sub

Public Sub AskRibbonCommands()
 Dim b As Workbook, w As Worksheet, id, bars As Object
 Open ThisWorkbook.Path & Application.PathSeparator & "ribbon-command-questions.tsv" For Output As #8
 Say "version", Application.Version & "." & Application.Build & " " & Application.International(xlCountrySetting)
 Set b = Workbooks.Add(xlWBATWorksheet): Set w = b.Worksheets(1)
 On Error Resume Next
 w.Range("A1").Formula = "=1+1": w.Range("A2").Value = 5: w.Range("A1").Select
 For Each id In Array("Bold", "Copy", "Cut", "Paste", "PasteValues", "Undo", "Redo", "MinimizeRibbon", "FileSave", "FormatCellsDialog", _
   "TabHome", "GroupFont", "FontSize", "ViewFreezePanesGallery", "GridlinesExcel", "PivotTableRefresh", "PictureCorrectionsDialog", "NoSuchCommand", "", "bold")
  Tell CStr(id)
 Next
 Run w, "Bold": Say "pressed Bold", CStr(Application.CommandBars.GetPressedMso("Bold"))
 Run w, "Bold"
 Run w, "Copy": w.Range("C1").Select: Run w, "PasteValues"
 Application.CutCopyMode = False: Run w, "PasteValues"
 w.Range("A1").Select: Run w, "Copy": w.Range("C1").Select: Run w, "Paste"
 Application.CutCopyMode = False
 Run w, "GridlinesExcel": Say "gridlines", CStr(ActiveWindow.DisplayGridlines)
 Run w, "GridlinesExcel": Say "gridlines", CStr(ActiveWindow.DisplayGridlines)
 Run w, "NoSuchCommand": Run w, "TabHome": Run w, "PivotTableRefresh"
 w.Range("A2").Select: Run w, "SortDescendingExcel"
 Bar "at first"
 Run w, "MinimizeRibbon": Bar "collapsed"
 Run w, "MinimizeRibbon": Bar "back"
 Run w, "HideRibbon": Bar "hidden by command"
 Run w, "HideRibbon": Bar "shown by command"
 Application.ExecuteExcel4Macro "SHOW.TOOLBAR(""Ribbon"",False)": Bar "hidden by SHOW.TOOLBAR"
 Run w, "HideRibbon": Bar "then the command"
 Application.ExecuteExcel4Macro "SHOW.TOOLBAR(""Ribbon"",True)": Bar "shown by SHOW.TOOLBAR"
 Say "ribbon height", CStr(Application.CommandBars("Ribbon").Height > 100) & " " & Application.CommandBars("Ribbon").Visible
 Run w, "MinimizeRibbon"
 Say "ribbon", CStr(Application.CommandBars.GetPressedMso("MinimizeRibbon")) & " " & (Application.CommandBars("Ribbon").Height > 100)
 Run w, "MinimizeRibbon"
 Say "ribbon", CStr(Application.CommandBars.GetPressedMso("MinimizeRibbon")) & " " & (Application.CommandBars("Ribbon").Height > 100)
 b.Close False
 Say "end", "": Close #8
End Sub
