Attribute VB_Name = "NewControlQuestions"
Option Explicit
' Controls that code puts on a sheet: OLEObjects.Add (dc-m2mm5). ActiveX must be allowed for this run. Save a new macro
' workbook in a folder of its own, import this module, run AskNewControls. The answers go to new-control-questions.tsv
' beside the workbook. If a file controls-by-dnacalc.xlsm lies there, it is opened and looked at too, never saved.
' No window needs an answer. AskNewControlsLater runs by itself a second after the first has ended.
Public Kept As Long
Private Sub Say(ByVal what As String, ByVal answer As String)
 Print #8, what & vbTab & Replace(Replace(answer, vbLf, "|"), vbCr, "^")
End Sub

Private Function Caught() As String
 If Err.Number = 0 Then Caught = "done" Else Caught = "error " & Err.Number & " " & Err.Description
End Function

Private Sub Members(ByVal what As String, ByVal target As Object, ByVal names As String)
 Dim v, member
 On Error Resume Next
 For Each member In Split(names)
  Err.Clear: v = Empty: v = CallByName(target, member, VbGet)
  If Err.Number = 0 Then Say what & "." & member, TypeName(v) & " " & v Else Say what & "." & member, Caught()
 Next
End Sub

Private Sub Look(ByVal what As String, ByVal o As OLEObject)
 Dim inner As Object
 On Error Resume Next
 Members what, o, "Name progID OLEType Left Top Width Height Index Placement PrintObject AutoLoad LinkedCell ListFillRange Visible Enabled Locked ZOrder"
 Members what & ".ShapeRange", o.ShapeRange, "Name Type Count AlternativeText"
 Say what & " shape id block", (o.ShapeRange.ID \ 1024) & " and " & (o.ShapeRange.ID Mod 1024)
 Set inner = o.Object
 Members what & ".Object", inner, "Caption Value Text BackColor ForeColor BackStyle BorderStyle SpecialEffect TakeFocusOnClick Min Max GroupName WordWrap AutoSize"
 Members what & ".Object.Font", inner.Font, "Name Size Bold Weight Charset"
End Sub

Public Sub AskNewControls()
 Dim w As Worksheet, o As OLEObject, class, b As Workbook, s As String
 Open ThisWorkbook.Path & Application.PathSeparator & "new-control-questions.tsv" For Output As #8
 Say "version", Application.Version & "." & Application.Build & " " & Application.International(xlCountrySetting)
 Set w = ThisWorkbook.Worksheets(1)
 w.Activate: w.Range("C4").Select
 Kept = 5
 On Error Resume Next
 For Each class In Array("CheckBox", "ComboBox", "CommandButton", "Label", "ListBox", "OptionButton", "ScrollBar", "SpinButton", "TextBox", "ToggleButton", "Image", "Frame", "TabStrip", "MultiPage")
  ' Neither place nor size.
  Err.Clear: Set o = Nothing: Set o = w.OLEObjects.Add("Forms." & class & ".1")
  Say "add " & class, Caught()
  If Not o Is Nothing Then Look CStr(class), o
 Next
 Err.Clear: Set o = Nothing: Set o = w.OLEObjects.Add(ClassType:="Forms.CheckBox.1", Link:=False, DisplayAsIcon:=False, Left:=30.4, Top:=60.7, Width:=90.3, Height:=18.2)
 Say "add with a place", Caught(): Look "placed", o
 Err.Clear: o.Name = "Agreed": Say "name", Caught() & " " & o.Name & " " & o.Object.Name & " " & o.Object.Caption & " " & o.ShapeRange.Name
 Err.Clear: s = "": s = w.OLEObjects("Agreed").Name: Say "by its new name", Caught() & " " & s
 Err.Clear: s = "": s = CallByName(w, "Agreed", VbGet).Caption: Say "as a member of the sheet at once", Caught() & " " & s
 Err.Clear: o.Name = "Two words": Say "name of two words", Caught() & " " & o.Name & " " & o.Object.Name
 Err.Clear: o.Name = "CheckBox1": Say "name of another", Caught() & " " & o.Name
 Err.Clear: o.LinkedCell = "D5": o.Object.Value = True: Say "linked", Caught() & " " & w.Range("D5").Value
 Err.Clear: w.OLEObjects.Add "Forms.CheckBox", , , , , , , 200, 60: Say "class without its number", Caught()
 Err.Clear: w.OLEObjects.Add "forms.checkbox.1", , , , , , , 200, 80: Say "class in small letters", Caught()
 Err.Clear: w.OLEObjects.Add "Forms.Nothing.1": Say "class that isn't there", Caught()
 Err.Clear: w.OLEObjects.Add: Say "no class", Caught()
 Err.Clear: w.OLEObjects.Add "Forms.CheckBox.1", Left:=-5, Top:=10, Width:=0, Height:=-3: Say "place outside", Caught()
 Look "outside", w.OLEObjects(w.OLEObjects.Count)
 Err.Clear: Set o = w.Shapes.AddOLEObject(ClassType:="Forms.CheckBox.1", Left:=300, Top:=60, Width:=80, Height:=18).OLEFormat.Object
 Say "Shapes.AddOLEObject", Caught(): Look "by shapes", o
 Err.Clear: w.OLEObjects("CommandButton1").Delete: Say "delete", Caught()
 Err.Clear: Set o = w.OLEObjects.Add("Forms.CommandButton.1"): Say "the number after a deletion", Caught() & " " & o.Name
 ' Controls that code puts in a frame, without a size: what a form's Controls.Add does too.
 Dim box As Object, c As Object, k As Long
 For k = 0 To 1
  Err.Clear: Set box = Nothing: Set box = w.OLEObjects.Add("Forms.Frame.1", Left:=400, Top:=10 + 320 * k, Width:=300, Height:=300).Object
  Say "frame " & k, Caught()
  If k = 1 Then box.Font.Name = "Arial": box.Font.Size = 14
  For Each class In Array("CheckBox", "ComboBox", "CommandButton", "Label", "ListBox", "OptionButton", "ScrollBar", "SpinButton", "TextBox", "ToggleButton", "Image", "Frame", "TabStrip", "MultiPage")
   Err.Clear: Set c = Nothing: Set c = box.Controls.Add("Forms." & class & ".1")
   Say "in frame " & k & " " & class, Caught()
   If Not c Is Nothing Then Members "in frame " & k & " " & class, c, "Name Left Top Width Height Visible TabIndex TabStop Caption": Members "in frame " & k & " " & class & ".Font", c.Font, "Name Size"
  Next
 Next
 w.Protect
 Err.Clear: w.OLEObjects.Add "Forms.CheckBox.1": Say "on a protected sheet", Caught()
 w.Unprotect
 Say "count", w.OLEObjects.Count & " " & w.Shapes.Count
 Say "module variable at once", CStr(Kept)
 If Len(Dir(ThisWorkbook.Path & Application.PathSeparator & "controls-by-dnacalc.xlsm")) > 0 Then
  Err.Clear: Set b = Workbooks.Open(ThisWorkbook.Path & Application.PathSeparator & "controls-by-dnacalc.xlsm")
  Say "file of DNA Calc", Caught()
  For Each o In b.Worksheets(1).OLEObjects: Look "file " & o.Name, o: Next
  Say "file shapes", b.Worksheets(1).Shapes.Count & " " & TypeName(CallByName(b.Worksheets(1), "Agreed", VbGet))
  b.Close False
 End If
 Close #8
 Application.OnTime Now + TimeSerial(0, 0, 1), "AskNewControlsLater"
End Sub

Public Sub AskNewControlsLater()
 Dim w As Worksheet, s As String
 Set w = ThisWorkbook.Worksheets(1)
 Open ThisWorkbook.Path & Application.PathSeparator & "new-control-questions.tsv" For Append As #8
 On Error Resume Next
 Say "module variable later", CStr(Kept)
 Err.Clear: s = CallByName(w, "CheckBox1", VbGet).Caption: Say "as a member of the sheet later", Caught() & " " & s
 Say "end", "all asked"
 Close #8
End Sub
