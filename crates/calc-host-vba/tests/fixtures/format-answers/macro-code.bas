Option Explicit
' What the objects of the Visual Basic editor answer to macros (dc-oxh8w.41). Save a new macro workbook in a folder of its
' own, import this module and run AskVbide. The answers go to vbide-questions.tsv beside the workbook. With "Trust access to
' the VBA project object model" off it writes the errors that macros then get and stops there; do not change that setting for it.
' It makes one workbook, closes it without saving, and exports three modules to this folder and deletes them again.
Private story As String

Private Function Said(ByVal v As Variant) As String
 Dim i As Long, r As String
 If IsObject(v) Then
  Said = TypeName(v)
  If Not v Is Nothing Then
   On Error Resume Next
   r = v.Address(0, 0): If Err.Number <> 0 Then Err.Clear: r = v.Name
   If Err.Number <> 0 Then Err.Clear: r = "count " & v.Count
   If Err.Number = 0 Then Said = Said & " " & r
  End If
 ElseIf IsError(v) Then
  Said = CStr(v)
 ElseIf IsArray(v) Then
  Said = TypeName(v) & " " & LBound(v) & "-" & UBound(v)
 Else
  Said = TypeName(v) & " " & Replace(Replace(CStr(v), vbLf, "\n"), vbCr, "\r")
 End If
End Function
Private Sub Note(ByVal what As String, ByVal answer As String)
 Print #8, story & vbTab & what & vbTab & answer
End Sub
' The value of each member, or the error it gives.
Private Sub Gets(ByVal o As Object, ByVal members As String)
 Dim m, r As String
 For Each m In Split(members)
  r = "": On Error Resume Next
  r = Said(CallByName(o, m, VbGet))
  If Err.Number <> 0 Then r = "error " & Err.Number & " " & Replace(Err.Description, vbLf, " "): Err.Clear
  On Error GoTo 0
  Note CStr(m), r
 Next
End Sub
' Sets each member and reads it again: "Name=value|Name=value".
Private Sub Puts(ByVal o As Object, ByVal settings As String)
 Dim m, a, v, r As String
 For Each m In Split(settings, "|")
  a = Split(m, "="): v = a(1): r = ""
  If v = "True" Or v = "False" Then v = CBool(v) Else If IsNumeric(v) Then v = CLng(v)
  On Error Resume Next
  CallByName o, a(0), VbLet, v
  If Err.Number <> 0 Then r = "error " & Err.Number & " " & Replace(Err.Description, vbLf, " ") & " ": Err.Clear
  r = r & Said(CallByName(o, a(0), VbGet))
  If Err.Number <> 0 Then r = r & "error " & Err.Number: Err.Clear
  On Error GoTo 0
  Note CStr(m), r
 Next
End Sub
' Calls one method: its answer or its error.
Private Sub Calls(ByVal o As Object, ByVal member As String, ParamArray a() As Variant)
 Dim r As String, what As String, i As Long
 what = member & "("
 For i = 0 To UBound(a): what = what & IIf(i > 0, ", ", "") & Replace(Said(a(i)), vbTab, " "): Next
 On Error Resume Next
 Select Case UBound(a)
  Case -1: r = Said(CallByName(o, member, VbMethod))
  Case 0: r = Said(CallByName(o, member, VbMethod, a(0)))
  Case 1: r = Said(CallByName(o, member, VbMethod, a(0), a(1)))
  Case Else: r = Said(CallByName(o, member, VbMethod, a(0), a(1), a(2)))
 End Select
 If Err.Number <> 0 Then r = "error " & Err.Number & " " & Replace(Err.Description, vbLf, " "): Err.Clear
 Note what & ")", r
End Sub

Private Sub Code(ByVal what As String, ByVal m As Object)
 Dim r As String
 On Error Resume Next
 r = m.CountOfLines & " " & m.CountOfDeclarationLines
 If m.CountOfLines > 0 Then r = r & " " & Replace(Replace(m.Lines(1, m.CountOfLines), vbCrLf, "\n"), vbTab, "\t")
 If Err.Number <> 0 Then r = r & " error " & Err.Number & " " & Err.Description
 Note what, r
End Sub
Private Sub Procs(ByVal m As Object)
 Dim i As Long, k As Long, r As String, n
 On Error Resume Next
 For i = 1 To m.CountOfLines
  k = -1: r = m.ProcOfLine(i, k): If Err.Number <> 0 Then r = "error " & Err.Number: Err.Clear
  Note "line " & i, r & " " & k
 Next
 For Each n In Array("First", "Second", "Prop", "Missing", "first")
  For k = 0 To 3
   r = m.ProcStartLine(n, k) & " " & m.ProcBodyLine(n, k) & " " & m.ProcCountLines(n, k)
   If Err.Number <> 0 Then r = "error " & Err.Number & " " & Err.Description: Err.Clear
   Note n & " " & k, r
  Next
 Next
End Sub
Private Sub Finds(ByVal m As Object, ByVal t As String, ByVal a As Long, ByVal b As Long, ByVal c As Long, ByVal d As Long, ByVal w As Boolean, ByVal u As Boolean, ByVal p As Boolean)
 Dim r As String, q As String
 q = "Find " & t & " " & a & " " & b & " " & c & " " & d & " " & w & u & p
 On Error Resume Next
 r = m.Find(t, a, b, c, d, w, u, p)
 If Err.Number <> 0 Then r = "error " & Err.Number & " " & Err.Description
 Note q, r & " " & a & " " & b & " " & c & " " & d
End Sub
' The properties of the workbook and its sheets that DNA Calc answers and that are no objects.
Private Function Asked() As String
 Asked = Asked & " Creator ActiveChart Author AutoUpdateFrequency ChangeHistoryDuration CodeName _CodeName Colors CommandBars ConflictResolution CreateBackup Date1904 FileFormat FullName HasMailer HasPassword IsAddin"
 Asked = Asked & " Keywords MultiUserEditing Name Path PersonalViewListSettings PersonalViewPrintSettings PrecisionAsDisplayed ProtectStructure ProtectWindows ReadOnly _ReadOnlyRecommended RevisionNumber Saved"
 Asked = Asked & " SaveLinkValues Subject Title WriteReserved HighlightChangesOnScreen KeepChangeHistory ListChangesOnNewSheet IsInplace EnvelopeVisible CalculationVersion VBASigned ShowPivotTableFieldList UpdateLinks"
 Asked = Asked & " EnableAutoRecover RemovePersonalInformation FullNameURLEncoded Password WritePassword PasswordEncryptionProvider PasswordEncryptionAlgorithm PasswordEncryptionKeyLength"
 Asked = Asked & " PasswordEncryptionFileProperties ReadOnlyRecommended InactiveListBorderVisible DisplayInkComments CheckCompatibility HasVBProject Final Excel8CompatibilityMode ConnectionsDisabled"
 Asked = Asked & " ShowPivotChartActiveFields EncryptionProvider DoNotPromptForConvert ForceFullCalculation ActiveSlicer AccuracyVersion CaseSensitive UseWholeCellCriteria UseWildcards ChartDataPointTrack WorkIdentity"
 Asked = Asked & " AutoSaveOn CompatibilityVersion Index Next Previous ProtectContents ProtectDrawingObjects ProtectionMode ProtectScenarios Visible TransitionExpEval AutoFilterMode EnableCalculation CircularReference"
 Asked = Asked & " EnableAutoFilter EnableSelection EnableOutlining EnablePivotTable FilterMode OnCalculate Range ScrollArea StandardHeight StandardWidth TransitionFormEntry Type DisplayPageBreaks _AutoFilter"
 Asked = Asked & " EnableFormatConditionsCalculation AutoFilter"
 Asked = Asked & " "
End Function
Private Sub Props(ByVal c As Object)
 Dim p As Object, r As String
 On Error Resume Next
 Note "properties", c.Properties.Count
 For Each p In c.Properties
  If InStr(Asked, " " & p.Name & " ") = 0 And c.Type = 100 Then GoTo Another
  r = "": r = Said(p.Value): If Err.Number <> 0 Then r = "error " & Err.Number: Err.Clear
  Note "property " & p.Name, r & " " & p.NumIndices
Another:
 Next
End Sub

Public Sub AskVbide()
 Dim b As Workbook, v As Object, c As Object, m As Object, t, k, i As Long, f As String, r As String
 If ThisWorkbook.Path = "" Then Err.Raise 5, , "Save this workbook in a folder of its own first."
 Application.DisplayAlerts = False: On Error Resume Next
 f = ThisWorkbook.Path & Application.PathSeparator
 Open f & "vbide-questions.tsv" For Output As #8
 story = "story": Note "what", "Excel " & Application.Version & "." & Application.Build & " " & Application.International(1)
 Set b = Workbooks.Add
 story = "Access"
 Gets b, "VBProject HasVBProject": Gets Application, "VBE"
 Set v = b.VBProject
 If v Is Nothing Then Note "stopped", "no access": Close #8: b.Close False: Exit Sub

 story = "Project"
 Gets v, "Name Protection Type Mode Saved Description HelpFile HelpContextID FileName BuildFileName VBE Collection References VBComponents": Puts v, "Name=Budget|Name=1x|Name=|Description=Words|HelpContextID=5"
 Gets v.VBComponents, "Count Parent VBE"
 For Each c In v.VBComponents: Note "component", c.Name & " " & c.Type & " " & c.Saved & " " & c.HasOpenDesigner & " " & TypeName(c.Designer) & " " & c.DesignerID: Code "code of " & c.Name, c.CodeModule: Next
 Gets v.VBComponents(1), "Name Type Collection CodeModule Properties VBE Saved": Calls v.VBComponents, "Item", "sheet1": Calls v.VBComponents, "Item", "None": Calls v.VBComponents, "Item", 0: Calls v.VBComponents, "Item", 99
 Props v.VBComponents(1): Props v.VBComponents(2)
 For Each c In v.References: Note "reference", c.Name & " " & c.Guid & " " & c.Major & "." & c.Minor & " " & c.BuiltIn & " " & c.IsBroken & " " & c.Type & " " & c.Description: Next

 story = "Add"
 For Each t In Array(1, 2, 1, 2, 11, 100, 4): Err.Clear: Set c = Nothing: Set c = v.VBComponents.Add(t): Note "Add " & t, Err.Number & " " & Err.Description: Note "is", c.Name & " " & c.Type: Code "code", c.CodeModule: Next
 Err.Clear: Note "count", v.VBComponents.Count: Set c = v.VBComponents(v.VBComponents.Count): Note "last", c.Name
 Set c = v.VBComponents("Module1"): Puts c, "Name=Work|Name=work|Name=Module2|Name=Class1|Name=1a|Name=a b|Name=Budget|Name=Sheet1|Name=Sub|Name=|Name=Work": Props c
 Props v.VBComponents("Class1"): Puts v.VBComponents("Sheet1"), "Name=Data": Note "code name", b.Worksheets(1).CodeName & " " & b.Worksheets(1).Name
 v.VBComponents("Data").Properties("Name").Value = "Tab one": Note "sheet name", b.Worksheets(1).Name & " " & Err.Number: Err.Clear
 v.VBComponents("Data").Properties("_CodeName").Value = "Facts": Note "code name again", b.Worksheets(1).CodeName & " " & Err.Number: Err.Clear
 For Each t In Array("Class1", "Facts", "ThisWorkbook"): Err.Clear: v.VBComponents.Remove v.VBComponents(t): Note "Remove " & t, Err.Number & " " & Err.Description: Note "left", v.VBComponents.Count: Next
 Calls v.VBComponents, "AddCustom", "None.None": Calls v.VBComponents("Work"), "Activate"

 story = "Code": Set m = v.VBComponents("Work").CodeModule
 Gets m, "Name CodePane CountOfLines CountOfDeclarationLines Parent VBE": Calls m, "DeleteLines", 1, 50: Code "emptied", m
 Calls m, "AddFromString", "Sub First()" & vbLf & "x=1" & vbLf & "End Sub": Code "first", m
 Calls m, "AddFromString", "dim q as long" & vbCrLf & "sub second(BYVAL a as INTEGER)" & vbCrLf & "  if a>1 then msgbox""hi""" & vbCrLf & "end sub": Code "second", m
 Calls m, "AddFromString", "": Code "empty text", m
 Calls m, "InsertLines", 1, "' top": Code "top", m: Calls m, "InsertLines", 0, "' zero": Code "zero", m: Calls m, "InsertLines", 500, "' far": Code "far", m: Calls m, "InsertLines", 2, "' two" & vbCrLf & "' three": Code "two", m
 Calls m, "ReplaceLine", 1, "' first" & vbCrLf & "' and more": Code "replaced", m: Calls m, "ReplaceLine", 500, "' far": Calls m, "ReplaceLine", 0, "' far": Code "after", m
 Calls m, "Lines", 1, 2: Calls m, "Lines", 1, 0: Calls m, "Lines", 0, 1: Calls m, "Lines", 500, 1: Calls m, "Lines", 2, 500: Calls m, "Lines", 1, -1
 Calls m, "DeleteLines", 1: Code "deleted", m: Calls m, "DeleteLines", 500: Calls m, "DeleteLines", 1, 0: Calls m, "DeleteLines", 0, 1: Calls m, "DeleteLines", 1, 500: Code "all gone", m
 Calls m, "DeleteLines", 1: Calls m, "AddFromFile", f & "none.txt": 
 Calls m, "InsertLines", 1, "for i=1TO 3:  cells( i,1 ).value=i :next": Calls m, "InsertLines", 2, "PUBLIC CONST abc$=""x""": Calls m, "InsertLines", 3, "    a = b _" & vbCrLf & "  + c": Code "spacing", m: Calls m, "DeleteLines", 1, 9

 story = "Procedures"
 m.AddFromString "Option Explicit" & vbCrLf & "Private n As Long" & vbCrLf & vbCrLf & "' about First" & vbCrLf & "Sub First()" & vbCrLf & " n = 1" & vbCrLf & "End Sub" & vbCrLf & vbCrLf & "' about Second" & vbCrLf & "Public Function Second(ByVal a As Long) As Long" & vbCrLf & " Second = a" & vbCrLf & "End Function" & vbCrLf & "Property Get Prop() As Long" & vbCrLf & " Prop = n" & vbCrLf & "End Property" & vbCrLf & "Property Let Prop(ByVal v As Long)" & vbCrLf & " n = v" & vbCrLf & "End Property" & vbCrLf & "' at the end"
 Code "all", m: Procs m
 Finds m, "second", 1, 1, -1, -1, False, False, False: Finds m, "second", 1, 1, -1, -1, False, True, False: Finds m, "Sec", 1, 1, -1, -1, True, False, False: Finds m, "Sec*a", 1, 1, -1, -1, False, False, True: Finds m, "End", 8, 1, 12, 5, False, False, False: Finds m, "nothing here", 1, 1, 5, 5, False, False, False: Finds m, "n", 6, 1, 6, 2, True, False, False: Finds m, "n", 99, 1, 100, 2, True, False, False

 story = "Events": Set m = v.VBComponents("ThisWorkbook").CodeModule
 Calls m, "CreateEventProc", "Open", "Workbook": Code "open", m: Calls m, "CreateEventProc", "Open", "Workbook": Calls m, "CreateEventProc", "BeforeClose", "Workbook": Code "two", m: Calls m, "CreateEventProc", "None", "Workbook": Calls m, "CreateEventProc", "Click", "None"
 Set m = v.VBComponents("Facts").CodeModule: Calls m, "CreateEventProc", "Change", "Worksheet": Code "sheet", m: Note "changed", b.Saved & " " & v.Saved

 story = "Files"
 For Each t In Array("Work", "Class2", "Facts")
  Err.Clear: v.VBComponents(t).Export f & "try-" & t & ".txt": Note "Export " & t, Err.Number & " " & Err.Description
  r = "": Open f & "try-" & t & ".txt" For Input As #9: r = Input(LOF(9), 9): Close #9: Note "text " & t, Replace(r, vbCrLf, "\n")
  Err.Clear: Set c = Nothing: Set c = v.VBComponents.Import(f & "try-" & t & ".txt"): Note "Import " & t, Err.Number & " " & Err.Description: Note "is", c.Name & " " & c.Type: Code "imported", c.CodeModule: Kill f & "try-" & t & ".txt"
 Next
 Calls v.VBComponents, "Import", f & "none.bas"
 Open f & "try-plain.txt" For Output As #9: Print #9, "Sub Plain()": Print #9, "End Sub": Close #9
 Err.Clear: Set c = Nothing: Set c = v.VBComponents.Import(f & "try-plain.txt"): Note "Import plain", Err.Number & " " & Err.Description: Note "is", c.Name & " " & c.Type: Calls m, "AddFromFile", f & "try-plain.txt": Code "from file", m: Kill f & "try-plain.txt"

 story = "Run"
 v.VBComponents("Work").CodeModule.AddFromString "Function Seven(): Seven = 7: End Function": r = Application.Run("'" & b.Name & "'!Seven"): Note "Seven", r & " " & Err.Number & " " & Err.Description: Err.Clear
 v.VBComponents.Add(1).CodeModule.AddFromString "Function Eight(): Eight = 8: End Function": r = Application.Run("'" & b.Name & "'!Eight"): Note "Eight", r & " " & Err.Number & " " & Err.Description: Err.Clear

 story = "References"
 Err.Clear: Set c = v.References.AddFromGuid("{420B2830-E718-11CF-893D-00A0C9054228}", 1, 0): Note "AddFromGuid", Err.Number & " " & Err.Description: Note "is", c.Name & " " & c.Major & "." & c.Minor & " " & c.BuiltIn & " " & v.References.Count
 Err.Clear: Set c = v.References.AddFromGuid("{420B2830-E718-11CF-893D-00A0C9054228}", 1, 0): Note "again", Err.Number & " " & Err.Description
 Err.Clear: v.References.Remove v.References("Scripting"): Note "Remove", Err.Number & " " & Err.Description: Note "left", v.References.Count
 Err.Clear: v.References.Remove v.References("VBA"): Note "Remove VBA", Err.Number & " " & Err.Description
 Calls v.References, "AddFromFile", f & "none.dll": Calls v.References, "Item", "None"

 story = "Editor"
 Gets v.VBE, "Version ActiveVBProject VBProjects CodePanes Windows CommandBars MainWindow SelectedVBComponent ActiveWindow ActiveCodePane Addins": Gets v.VBE.VBProjects, "Count": Gets v.VBE.MainWindow, "Visible Caption Type"
 Close #8
 b.Close False
End Sub
