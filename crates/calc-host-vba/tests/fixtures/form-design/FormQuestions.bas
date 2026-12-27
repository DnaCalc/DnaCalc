Option Explicit
' What a UserForm answers to the macros that build it, and the editor's windows (dc-oxh8w.41). Save a new macro workbook in a
' folder of its own, import this module and run AskForms. It needs "Trust access to the VBA project object model"; without it,
' it stops at once. The answers go to form-questions.tsv beside the workbook. It makes forms in this workbook and removes them,
' writes Asked.frm and Asked.frx beside it and deletes them again, and opens the editor's window for a moment.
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


Private Function Common() As String
 Common = "Name Left Top Width Height Visible Tag ControlTipText TabIndex TabStop Cancel Default ControlSource RowSource HelpContextID LayoutEffect"
 Common = Common & " Accelerator Alignment AutoSize AutoTab AutoWordSelect BackColor BackStyle BorderColor BorderStyle BoundColumn Caption ColumnCount"
 Common = Common & " ColumnHeads ColumnWidths Cycle Delay DragBehavior DropButtonStyle Enabled EnterFieldBehavior EnterKeyBehavior ForeColor GroupName"
 Common = Common & " HideSelection IMEMode IntegralHeight KeepScrollBarsVisible LargeChange ListRows ListStyle ListWidth Locked MatchEntry MatchRequired"
 Common = Common & " Max MaxLength Min MousePointer MultiLine MultiRow MultiSelect Orientation PasswordChar PictureAlignment PicturePosition PictureSizeMode"
 Common = Common & " PictureTiling ProportionalThumb ScrollBars ScrollHeight ScrollLeft ScrollTop ScrollWidth SelectionMargin ShowDropButtonWhen SmallChange"
 Common = Common & " SpecialEffect Style TabFixedHeight TabFixedWidth TabOrientation TakeFocusOnClick TextAlign TextColumn TripleState Value"
 Common = Common & " VerticalScrollBarSide WordWrap Zoom BoundValue CanPaste CanRedo CanUndo Font FontBold FontItalic FontName FontSize FontStrikethru"
 Common = Common & " FontUnderline FontWeight InsideHeight InsideWidth ListCount ListIndex MouseIcon Picture Text TextLength ActiveControl DesignMode"
End Function
Private Function Reason() As String
 Reason = "error " & Err.Number & " " & Replace(Replace(Err.Description, vbCr, " "), vbLf, " "): Err.Clear
End Function
' The names in a collection of controls, pages or tabs, in its order.
Private Sub Names(ByVal what As String, ByVal c As Object)
 Dim o As Object, r As String
 On Error Resume Next
 r = c.Count & ":"
 For Each o In c: r = r & " " & o.Name: Next
 If Err.Number <> 0 Then r = r & " " & Reason
 Note what, r
End Sub
Private Sub Listed(ByVal f As Object)
 Dim p As Object, r As String, i As Long
 Note "Properties", f.Properties.Count
 On Error Resume Next
 For i = 1 To f.Properties.Count
  Set p = f.Properties(i)
  r = p.NumIndices & " ": If Err.Number <> 0 Then r = Reason & " "
  r = r & Said(p.Value): If Err.Number <> 0 Then r = r & Reason
  Note i & " " & p.Name, r
 Next
 r = TypeName(f.Properties("Font").Object): If Err.Number <> 0 Then r = Reason
 Note "Font.Object", r
 r = TypeName(f.Properties("Font").Value): If Err.Number <> 0 Then r = Reason
 Note "Font.Value", r
 r = Said(f.Properties("Caption").Object): If Err.Number <> 0 Then r = Reason
 Note "Caption.Object", r
 r = Said(f.Properties("Caption").IndexedValue(1)): If Err.Number <> 0 Then r = Reason
 Note "Caption.IndexedValue", r
 r = Said(f.Properties("Nothing").Value): If Err.Number <> 0 Then r = Reason
 Note "no such property", r
End Sub
' Sets properties of the form through its Properties.
Private Sub Sets(ByVal f As Object, ByVal settings As String)
 Dim m, a, v, r As String
 For Each m In Split(settings, "|")
  a = Split(m, "="): v = a(1): r = ""
  If v = "True" Or v = "False" Then v = CBool(v) Else If IsNumeric(v) Then v = CDbl(v)
  On Error Resume Next
  f.Properties(a(0)).Value = v
  If Err.Number <> 0 Then r = Reason & " "
  r = r & Said(f.Properties(a(0)).Value): If Err.Number <> 0 Then r = r & Reason
  On Error GoTo 0
  Note CStr(m), r
 Next
End Sub
Private Function Added(ByVal c As Object, ByVal kind As String, Optional ByVal n As String) As Object
 On Error Resume Next
 If n = "" Then Set Added = c.Add("Forms." & kind & ".1") Else Set Added = c.Add("Forms." & kind & ".1", n)
 If Err.Number <> 0 Then Note "add " & kind & " " & n, Reason
End Function

Private Sub AskForm()
 Dim f As Object, r As Object, t As String
 story = "Form"
 For Each r In ThisWorkbook.VBProject.References: t = t & " " & r.Name: Next
 Note "references before", t
 Set f = ThisWorkbook.VBProject.VBComponents.Add(3)
 t = "": For Each r In ThisWorkbook.VBProject.References: t = t & " " & r.Name: Next
 Note "references after", t
 Gets f, "Name Type Saved HasOpenDesigner DesignerID Designer"
 Note "lines", f.CodeModule.CountOfLines
 Listed f
 story = "Designer"
 Gets f.Designer, Common & " Name Controls Parent DrawBuffer"
 story = "Set"
 Sets f, "Caption=Hello|Width=200|Height=100|BackColor=255|StartUpPosition=2|StartUpPosition=9|ShowModal=False|Tag=x|Width=-5|Width=wide|Zoom=50|Zoom=5|Enabled=False|MousePointer=2|MousePointer=55|ScrollBars=3|BorderStyle=1|SpecialEffect=2|Left=10|Top=10|HelpContextID=7|RightToLeft=True|DrawBuffer=40000|DrawBuffer=5|Name=Asked|Name=1x|Name=Asked"
 Gets f.Designer, "InsideWidth InsideHeight Caption Width Zoom"
 Gets f, "Name"
 ThisWorkbook.VBProject.VBComponents.Remove f
End Sub

Private Sub AskKinds()
 Dim f As Object, k, c As Object
 Set f = ThisWorkbook.VBProject.VBComponents.Add(3)
 For Each k In Array("Label", "TextBox", "ComboBox", "ListBox", "CheckBox", "OptionButton", "ToggleButton", "Frame", "CommandButton", "TabStrip", "MultiPage", "ScrollBar", "SpinButton", "Image")
  story = k
  Set c = Added(f.Designer.Controls, k)
  If Not c Is Nothing Then Note "type", TypeName(c): Gets c, Common & " Parent Object"
 Next
 story = "Added"
 Names "controls", f.Designer.Controls
 ThisWorkbook.VBProject.VBComponents.Remove f
End Sub

Private Sub AskChanges()
 Dim f As Object, d As Object, c As Object, h As Object, m As Object, s As Object, p As Object, n
 Set f = ThisWorkbook.VBProject.VBComponents.Add(3): Set d = f.Designer
 story = "Changes"
 Set c = Added(d.Controls, "TextBox", "Box")
 Puts c, "Left=5|Left=5.3|Left=-20|Left=x|Width=0|Width=-3|Width=100|Height=20|Text=abc|MaxLength=2|MaxLength=-1|Text=abcdef|MousePointer=55|BackColor=65535|BackColor=x|TabIndex=9|TabIndex=0|Visible=False|Enabled=False|MultiLine=True|ScrollBars=2|ScrollBars=8|PasswordChar=*|TextAlign=2|TextAlign=9|SpecialEffect=0|SpecialEffect=4|BorderStyle=1|Name=Box2|Name=1x|Name=|Name=Box|Tag=t|ControlTipText=tip|ControlSource=Sheet1!A1|ControlSource=nowhere|HelpContextID=3"
 Set c = Added(d.Controls, "CheckBox", "Tick")
 Puts c, "Value=True|Value=0|Value=5|Value=x|TripleState=True|Caption=On|Accelerator=O|Accelerator=On|Alignment=0|Alignment=3|AutoSize=True"
 Gets c, "Width Height Value"
 Set c = Added(d.Controls, "ScrollBar", "Bar")
 Puts c, "Min=10|Max=5|Value=7|Value=100|SmallChange=0|LargeChange=-1|Orientation=1|Orientation=5|Delay=0"
 Set c = Added(d.Controls, "ComboBox", "Combo")
 Puts c, "Style=2|Style=1|Style=0|ColumnCount=3|ColumnCount=-2|ColumnWidths=50;60|ColumnWidths=1 in;2 cm|ColumnWidths=x|ListRows=0|RowSource=Sheet1!A1:B3|Value=q|ListWidth=100|BoundColumn=2|TextColumn=7"
 Set c = Added(d.Controls, "CommandButton", "Push")
 Puts c, "Default=True|Cancel=True|Caption=Go & come|FontBold=True|FontName=Arial|FontSize=12|FontSize=0|FontName=No Such Font|WordWrap=True|AutoSize=True|PicturePosition=3|PicturePosition=99"
 Gets c.Font, "Name Size Bold Italic Underline Strikethrough Weight Charset"
 Note "font type", TypeName(c.Font)
 Calls c, "Move", 1, 2, 30
 Gets c, "Left Top Width Height"
 Calls c, "ZOrder", 1
 Names "back", d.Controls
 Calls c, "ZOrder", 0
 Names "front", d.Controls
 Calls c, "SetFocus"
 story = "Inside"
 Set h = Added(d.Controls, "Frame", "Holder"): Set c = Added(h.Controls, "OptionButton", "Inner")
 Set c = Added(d.Controls, "Label", "Outer")
 Set c = Added(h.Controls, "OptionButton")
 Names "all", d.Controls
 Names "frame", h.Controls
 Note "parents", Said(c.Parent) & " " & Said(h.Parent)
 Gets h, "InsideWidth InsideHeight"
 story = "Pages"
 Set m = Added(d.Controls, "MultiPage", "Many")
 Names "pages", m.Pages
 Calls m.Pages, "Add"
 Calls m.Pages, "Add", "Extra", "Third", 0
 Calls m.Pages, "Add", "Extra"
 Names "pages more", m.Pages
 Gets m, "Value SelectedItem"
 Set p = m.Pages(0)
 Gets p, "Name Caption Index Accelerator ControlTipText Visible Enabled Tag Parent InsideWidth InsideHeight Controls"
 Puts p, "Caption=First|Visible=False|Enabled=False|Accelerator=F|Index=1"
 Set c = Added(p.Controls, "TextBox", "OnPage")
 Names "all with pages", d.Controls
 Calls m.Pages, "Remove", 0
 Calls m.Pages, "Remove", "Nothing"
 Names "pages less", m.Pages
 Puts m, "Value=1|Value=9|Style=1|MultiRow=True|TabOrientation=2"
 story = "Tabs"
 Set s = Added(d.Controls, "TabStrip", "Strip")
 Names "tabs", s.Tabs
 Calls s.Tabs, "Add"
 Calls s.Tabs, "Add", "Own", "Last"
 Names "tabs more", s.Tabs
 Gets s.Tabs(0), "Name Caption Index Accelerator ControlTipText Visible Enabled Tag"
 Puts s.Tabs(0), "Caption=One|Visible=False|Name=Uno"
 Calls s.Tabs, "Item", 9
 Calls s.Tabs, "Remove", 1
 Names "tabs less", s.Tabs
 story = "Errors"
 Calls d.Controls, "Item", 99
 Calls d.Controls, "Item", -1
 Calls d.Controls, "Item", "Nothing"
 Calls d.Controls, "Remove", "Nothing"
 Calls d.Controls, "Add", "Forms.Nothing.1"
 Calls d.Controls, "Add", "Forms.Label.1", "Outer"
 Calls d.Controls, "Add", "Forms.Label.1", "1x"
 Calls d.Controls, "Add", "Forms.Label.1", "Unseen", False
 For Each n In Array("Unseen", "Outer", "Holder", "OnPage")
  Calls d.Controls, "Remove", n
 Next
 Names "left over", d.Controls
 Calls d.Controls, "Clear"
 Names "cleared", d.Controls
 ThisWorkbook.VBProject.VBComponents.Remove f
End Sub

Private Function Text(ByVal path As String) As String
 Dim n As Long
 n = FreeFile: Open path For Input As #n: Text = Input(LOF(n), #n): Close #n
 Text = Replace(Replace(Text, vbCrLf, "\n"), vbTab, "\t")
End Function
Private Sub AskFiles()
 Dim f As Object, path As String
 story = "Files": path = ThisWorkbook.path & Application.PathSeparator & "Asked.frm"
 Set f = ThisWorkbook.VBProject.VBComponents.Add(3)
 Sets f, "Name=Asked|Caption=A ""quoted"" one|Width=200|Height=100|StartUpPosition=2|ShowModal=False|Tag=x"
 Added(f.Designer.Controls, "CommandButton", "Fine").Caption = "OK"
 f.CodeModule.AddFromString "Private Sub Fine_Click()" & vbCrLf & "End Sub"
 Calls f, "Export", path
 Note "frm", Text(path)
 ThisWorkbook.VBProject.VBComponents.Remove f
 Set f = ThisWorkbook.VBProject.VBComponents.Import(path)
 Note "came back", f.Name & " " & f.Type & " " & f.CodeModule.CountOfLines & " " & f.Designer.Controls.Count & " " & f.Properties("Caption") & " " & f.Properties("Width")
 On Error Resume Next
 Note "twice", ThisWorkbook.VBProject.VBComponents.Import(path).Name
 If Err.Number <> 0 Then Note "twice", Reason Else ThisWorkbook.VBProject.VBComponents.Remove ThisWorkbook.VBProject.VBComponents("Asked1")
 Kill path: Kill Left(path, Len(path) - 1) & "x"
 Err.Clear
 ThisWorkbook.VBProject.VBComponents.Remove f
End Sub

' A form that the running macro has just made.
Private Sub AskUse()
 Dim f As Object, w As Object, n As String
 story = "Use"
 Set f = ThisWorkbook.VBProject.VBComponents.Add(3): n = f.Name
 f.Properties("Caption") = "Temporary"
 Added(f.Designer.Controls, "CommandButton", "Start").Caption = "Go"
 f.CodeModule.AddFromString "Public Seen As Long" & vbCrLf & "Private Sub UserForm_Initialize()" & vbCrLf & "Seen = 7" & vbCrLf & "End Sub"
 On Error Resume Next
 Note "before", VBA.UserForms.Count
 Set w = VBA.UserForms.Add(n)
 If Err.Number <> 0 Then Note "add", Reason
 Note "type", TypeName(w): If Err.Number <> 0 Then Note "type", Reason
 Gets w, "Name Caption Seen Visible"
 Names "controls", w.Controls
 Note "loaded", VBA.UserForms.Count
 f.Properties("Caption") = "Changed while loaded": If Err.Number <> 0 Then Note "change", Reason
 Note "designer while loaded", Said(f.Designer): If Err.Number <> 0 Then Note "designer while loaded", Reason
 Unload w: If Err.Number <> 0 Then Note "unload", Reason
 Note "unloaded", VBA.UserForms.Count
 Set w = VBA.UserForms.Add("Nothing"): If Err.Number <> 0 Then Note "no such form", Reason
 ThisWorkbook.VBProject.VBComponents.Remove f: If Err.Number <> 0 Then Note "remove", Reason
End Sub

Private Sub AskEditor()
 Dim v As Object, m As Object, f As Object, w As Object, shown As Boolean
 Set v = Application.VBE: story = "Windows": shown = v.MainWindow.Visible
 Set m = ThisWorkbook.VBProject.VBComponents.Add(1): m.CodeModule.AddFromString "Sub A()" & vbCrLf & vbCrLf & vbCrLf & "End Sub"
 Set f = ThisWorkbook.VBProject.VBComponents.Add(3)
 Gets v, "ActiveCodePane SelectedVBComponent ActiveWindow Version"
 Gets m, "HasOpenDesigner Designer DesignerWindow"
 Calls m, "DesignerWindow"
 Gets f, "HasOpenDesigner"
 Set w = f.DesignerWindow
 Gets w, "Caption Type Visible WindowState"
 Gets f, "HasOpenDesigner"
 Calls f, "Activate"
 Gets f, "HasOpenDesigner"
 Gets v, "ActiveCodePane SelectedVBComponent ActiveWindow"
 Calls w, "Close"
 Gets f, "HasOpenDesigner"
 Calls m.CodeModule.CodePane, "Show"
 Gets v, "ActiveCodePane SelectedVBComponent ActiveWindow"
 Note "pane", v.ActiveCodePane.CodeModule.Name
 Gets m.CodeModule.CodePane, "TopLine CountOfVisibleLines CodePaneView"
 Puts m.CodeModule.CodePane, "TopLine=3|TopLine=0|TopLine=500"
 Set w = m.CodeModule.CodePane.Window
 Gets w, "Caption Type Visible WindowState LinkedWindowFrame"
 Puts w, "WindowState=0|Left=5|Top=6|Width=300|Height=200|WindowState=2|WindowState=7|Visible=False"
 Gets w.LinkedWindows, "Count Parent"
 Calls w, "Close"
 Gets v, "ActiveCodePane"
 Gets v.MainWindow, "Caption Type LinkedWindowFrame"
 Gets v.Events, "ReferencesEvents CommandBarEvents"
 Note "events", TypeName(v.Events) & " " & TypeName(v.Events.ReferencesEvents(ThisWorkbook.VBProject))
 On Error Resume Next
 Set v.ActiveVBProject = ThisWorkbook.VBProject
 Note "active project", IIf(Err.Number = 0, "set", "error " & Err.Number): Err.Clear
 Note "build file", ThisWorkbook.VBProject.BuildFileName
 ThisWorkbook.VBProject.BuildFileName = "Other.dll"
 Note "build file put", IIf(Err.Number = 0, ThisWorkbook.VBProject.BuildFileName, Reason): Err.Clear
 Calls ThisWorkbook.VBProject, "SaveAs", ThisWorkbook.path & Application.PathSeparator & "alone.vba"
 Calls ThisWorkbook.VBProject, "MakeCompiledFile"
 Calls v.VBProjects, "Add", 101
 Calls v.VBProjects, "Open", ThisWorkbook.path & Application.PathSeparator & "alone.vba"
 Calls v.VBProjects, "Remove", ThisWorkbook.VBProject
 v.MainWindow.Visible = shown
 ThisWorkbook.VBProject.VBComponents.Remove f
 ThisWorkbook.VBProject.VBComponents.Remove m
End Sub

Public Sub AskForms()
 Dim i As Long
 On Error Resume Next
 i = ThisWorkbook.VBProject.VBComponents.Count
 If Err.Number <> 0 Then Debug.Print "No access: " & Err.Description: Exit Sub
 Open ThisWorkbook.path & Application.PathSeparator & "form-questions.tsv" For Output As #8
 For i = 1 To 6
  Err.Clear
  Select Case i
   Case 1: AskForm
   Case 2: AskKinds
   Case 3: AskChanges
   Case 4: AskFiles
   Case 5: AskUse
   Case 6: AskEditor
  End Select
  If Err.Number <> 0 Then Note "stopped", "error " & Err.Number & " " & Err.Description
 Next
 Close #8
End Sub
