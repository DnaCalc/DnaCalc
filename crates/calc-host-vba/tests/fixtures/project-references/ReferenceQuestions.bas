Option Explicit
' References between VBA projects, and the events of toolbar buttons and references. Save a new macro workbook in a folder of its
' own, import this module and run AskReferences. It needs "Trust access to the VBA project object model"; without it, it stops at
' once. The answers go to reference-questions.tsv beside the workbook. It makes workbooks and a toolbar and removes them, and
' writes Tools.xlam and User.xlsm beside it and deletes them again. Nothing else on the computer changes.
Private Sub Note(ByVal what As String, ByVal answer As String)
 Print #8, what & vbTab & Replace(Replace(answer, vbLf, "\n"), vbCr, "\r")
End Sub
Private Sub Reads(ByVal what As String, ByVal project As Object)
 Dim m, r As String
 For Each m In Split("Name Type IsBroken BuiltIn Description Guid Major Minor")
  r = "": On Error Resume Next
  r = CStr(CallByName(project.References("Tools"), m, VbGet))
  If Err.Number <> 0 Then r = "error " & Err.Number & " " & Err.Description: Err.Clear
  On Error GoTo 0
  Note what & ": " & m, r
 Next
End Sub
Private Function IsOpen(ByVal name As String) As Boolean
 Dim w As Object
 On Error Resume Next
 Set w = Application.Workbooks(name)
 IsOpen = Not w Is Nothing
End Function
Public Sub AskReferences()
 Dim w As Workbook, other As Workbook, tools As Workbook, folder As String, code As String, m, n As Long
 n = ThisWorkbook.VBProject.References.Count
 folder = ThisWorkbook.Path & Application.PathSeparator
 Open folder & "reference-questions.tsv" For Output As #8
 Set w = Workbooks.Add: Set other = Workbooks.Add
 On Error Resume Next
 w.VBProject.References.AddFromGuid "{2DF8D04C-5BFA-101B-BDE5-00AA0044DE52}", 2, 0
 Err.Clear
 w.VBProject.References.AddFromGuid "{0002E157-0000-0000-C000-000000000046}", 5, 3
 On Error GoTo 0
 code = ""
 code = code & "Public WithEvents Button As Office.CommandBarButton" & vbCrLf
 code = code & "Public WithEvents Box As Office.CommandBarComboBox" & vbCrLf
 code = code & "Public WithEvents Entry As VBIDE.CommandBarEvents" & vbCrLf
 code = code & "Public WithEvents Refs As VBIDE.ReferencesEvents" & vbCrLf
 code = code & "Public Refuse As Boolean" & vbCrLf
 code = code & "Public Take As Boolean" & vbCrLf
 code = code & "Public Project As Object" & vbCrLf
 code = code & "Private Sub Button_Click(ByVal Ctrl As Office.CommandBarButton, CancelDefault As Boolean)" & vbCrLf
 code = code & " Heard = Heard & ""button:"" & Ctrl.Caption & "" "" & CancelDefault & "" """ & vbCrLf
 code = code & " If Refuse Then CancelDefault = True" & vbCrLf
 code = code & "End Sub" & vbCrLf
 code = code & "Private Sub Box_Change(ByVal Ctrl As Office.CommandBarComboBox)" & vbCrLf
 code = code & " Heard = Heard & ""box:"" & Ctrl.Text & "" """ & vbCrLf
 code = code & "End Sub" & vbCrLf
 code = code & "Private Sub Entry_Click(ByVal CommandBarControl As Object, handled As Boolean, CancelDefault As Boolean)" & vbCrLf
 code = code & " Heard = Heard & ""entry:"" & CommandBarControl.Caption & "" "" & handled & "" "" & CancelDefault & "" """ & vbCrLf
 code = code & " If Take Then handled = True" & vbCrLf
 code = code & " If Refuse Then CancelDefault = True" & vbCrLf
 code = code & "End Sub" & vbCrLf
 code = code & "Private Sub Refs_ItemAdded(ByVal Reference As VBIDE.Reference)" & vbCrLf
 code = code & " Heard = Heard & ""added:"" & Reference.Name & "" of "" & Project.References.Count & "" """ & vbCrLf
 code = code & "End Sub" & vbCrLf
 code = code & "Private Sub Refs_ItemRemoved(ByVal Reference As VBIDE.Reference)" & vbCrLf
 code = code & " On Error Resume Next" & vbCrLf
 code = code & " Heard = Heard & ""removed: of "" & Project.References.Count & "" """ & vbCrLf
 code = code & " Heard = Heard & Reference.Name & "" """ & vbCrLf
 code = code & " If Err.Number <> 0 Then Heard = Heard & ""error "" & Err.Number & "" """ & vbCrLf
 code = code & "End Sub" & vbCrLf
 With w.VBProject.VBComponents.Add(2): .Name = "Ear": .CodeModule.AddFromString code: End With
 code = ""
 code = code & "Public Heard As String" & vbCrLf
 code = code & "Private e As Ear, f As Ear, bar As Object, one As Object, two As Object, three As Object, box As Object" & vbCrLf
 code = code & "Public Sub Pressed()" & vbCrLf
 code = code & " Heard = Heard & ""macro """ & vbCrLf
 code = code & "End Sub" & vbCrLf
 code = code & "Public Function Does(ByVal What As String, ByVal Other As Object) As String" & vbCrLf
 code = code & " Heard = """"" & vbCrLf
 code = code & " On Error GoTo Failed" & vbCrLf
 code = code & " Select Case What" & vbCrLf
 code = code & " Case ""a button alone""" & vbCrLf
 code = code & "  Set e = New Ear: Set f = New Ear" & vbCrLf
 code = code & "  Set bar = Application.CommandBars.Add(""Ears"", 1, False, True)" & vbCrLf
 code = code & "  Set one = bar.Controls.Add(1): one.Caption = ""One""" & vbCrLf
 code = code & "  Set two = bar.Controls.Add(1): two.Caption = ""Two""" & vbCrLf
 code = code & "  Set three = bar.Controls.Add(1): three.Caption = ""Three""" & vbCrLf
 code = code & "  Set box = bar.Controls.Add(4): box.Caption = ""Box"": box.AddItem ""a"": box.AddItem ""b""" & vbCrLf
 code = code & "  Heard = one.Enabled & "" "" & one.Id & "" """ & vbCrLf
 code = code & "  Set e.Button = one: one.Execute" & vbCrLf
 code = code & " Case ""another button, both without a tag"": two.Execute" & vbCrLf
 code = code & " Case ""another button with the same tag"": one.Tag = ""T"": three.Tag = ""T"": three.Execute" & vbCrLf
 code = code & " Case ""another button with another tag"": two.Tag = ""U"": two.Execute" & vbCrLf
 code = code & " Case ""a button with a macro"": one.OnAction = ""'"" & ThisWorkbook.Name & ""'!Main.Pressed"": one.Execute" & vbCrLf
 code = code & " Case ""CancelDefault"": e.Refuse = True: one.Execute: e.Refuse = False" & vbCrLf
 code = code & " Case ""two listeners"": Set f.Button = one: one.Execute: Set f.Button = Nothing" & vbCrLf
 code = code & " Case ""EnableEvents is False"": Application.EnableEvents = False: one.Execute: Application.EnableEvents = True" & vbCrLf
 code = code & " Case ""nobody listens"": Set e.Button = Nothing: one.Execute" & vbCrLf
 code = code & " Case ""CommandBarEvents"": two.OnAction = ""'"" & ThisWorkbook.Name & ""'!Main.Pressed"": Set f.Entry = Application.VBE.Events.CommandBarEvents(two): two.Execute" & vbCrLf
 code = code & " Case ""CommandBarEvents, handled"": f.Take = True: two.Execute: f.Take = False" & vbCrLf
 code = code & " Case ""CommandBarEvents, CancelDefault"": f.Refuse = True: two.Execute: f.Refuse = False" & vbCrLf
 code = code & " Case ""both kinds"": Set e.Button = two: two.Execute: Set e.Button = Nothing" & vbCrLf
 code = code & " Case ""both kinds, CancelDefault"": Set e.Button = two: e.Refuse = True: two.Execute: e.Refuse = False: Set e.Button = Nothing" & vbCrLf
 code = code & " Case ""a combo box, ListIndex"": Set e.Box = box: box.ListIndex = 2" & vbCrLf
 code = code & " Case ""a combo box, Text"": box.Text = ""c""" & vbCrLf
 code = code & " Case ""a combo box, Execute"": box.Execute" & vbCrLf
 code = code & " Case ""a reference added"": Set e.Project = Other: Set e.Refs = Application.VBE.Events.ReferencesEvents(Other): Other.References.AddFromGuid ""{420B2830-E718-11CF-893D-00A0C9054228}"", 1, 0" & vbCrLf
 code = code & " Case ""a reference removed"": Other.References.Remove Other.References(""Scripting"")" & vbCrLf
 code = code & " Case ""the end"": Set e = Nothing: Set f = Nothing: bar.Delete" & vbCrLf
 code = code & " End Select" & vbCrLf
 code = code & " Does = Heard" & vbCrLf
 code = code & " Exit Function" & vbCrLf
 code = code & "Failed:" & vbCrLf
 code = code & " Does = Heard & ""error "" & Err.Number & "" "" & Err.Description" & vbCrLf
 code = code & " Application.EnableEvents = True" & vbCrLf
 code = code & "End Function" & vbCrLf
 With w.VBProject.VBComponents.Add(1): .Name = "Main": .CodeModule.AddFromString code: End With
 For Each m In Split("a button alone|another button, both without a tag|another button with the same tag|another button with another tag|a button with a macro|CancelDefault|two listeners|EnableEvents is False|nobody listens|CommandBarEvents|CommandBarEvents, handled|CommandBarEvents, CancelDefault|both kinds|both kinds, CancelDefault|a combo box, ListIndex|a combo box, Text|a combo box, Execute|a reference added|a reference removed|the end", "|")
  Note m, Application.Run("'" & w.Name & "'!Main.Does", m, other.VBProject)
 Next
 w.Close False
 Set tools = other
 tools.VBProject.Name = "Tools"
 code = ""
 code = code & "Option Explicit" & vbCrLf
 code = code & "Option Base 1" & vbCrLf
 code = code & "Private Const Least As Long = 3" & vbCrLf
 code = code & "Public Const Most As Long = Least * 10" & vbCrLf
 code = code & "Public Enum Shade" & vbCrLf
 code = code & "    Dark = 5" & vbCrLf
 code = code & "    Light" & vbCrLf
 code = code & "End Enum" & vbCrLf
 code = code & "Public Type Pair" & vbCrLf
 code = code & "    A As Long" & vbCrLf
 code = code & "    B(2) As String" & vbCrLf
 code = code & "End Type" & vbCrLf
 code = code & "Public Total As Long" & vbCrLf
 code = code & "Public Anything As Variant" & vbCrLf
 code = code & "Public Holder As Collection" & vbCrLf
 code = code & "Private Calls As Long" & vbCrLf
 code = code & "Public Function Twice(ByVal N As Long) As Long" & vbCrLf
 code = code & "    Calls = Calls + 1" & vbCrLf
 code = code & "    Twice = N * 2" & vbCrLf
 code = code & "End Function" & vbCrLf
 code = code & "Public Sub Grow(N As Long, Optional ByVal By As Long = Least, Optional Text As String = ""a, b"")" & vbCrLf
 code = code & "    N = N + By" & vbCrLf
 code = code & "    Text = Text & ""!""" & vbCrLf
 code = code & "End Sub" & vbCrLf
 code = code & "Public Function Join3(ParamArray Parts()) As String" & vbCrLf
 code = code & "    Dim P As Variant" & vbCrLf
 code = code & "    For Each P In Parts" & vbCrLf
 code = code & "        Join3 = Join3 & P & "";""" & vbCrLf
 code = code & "    Next P" & vbCrLf
 code = code & "    Join3 = Join3 & UBound(Parts)" & vbCrLf
 code = code & "End Function" & vbCrLf
 code = code & "Public Property Get Called() As Long" & vbCrLf
 code = code & "    Called = Calls" & vbCrLf
 code = code & "End Property" & vbCrLf
 code = code & "Public Property Let Called(ByVal N As Long)" & vbCrLf
 code = code & "    Calls = N" & vbCrLf
 code = code & "End Property" & vbCrLf
 code = code & "Public Function Make(ByVal Name As String) As Thing" & vbCrLf
 code = code & "    Set Make = New Thing" & vbCrLf
 code = code & "    Make.Name = Name" & vbCrLf
 code = code & "End Function" & vbCrLf
 code = code & "Public Function NameOf(T As Thing) As String" & vbCrLf
 code = code & "    NameOf = ""the "" & T.Name" & vbCrLf
 code = code & "End Function" & vbCrLf
 code = code & "Public Sub Fill(A() As Double, R As Range, V As Variant)" & vbCrLf
 code = code & "    A(2) = 7.5" & vbCrLf
 code = code & "    Set R = R.Offset(1, 1)" & vbCrLf
 code = code & "    Set V = R" & vbCrLf
 code = code & "End Sub" & vbCrLf
 code = code & "Public Function Half(ByVal N As Double) As Double" & vbCrLf
 code = code & "    If N < 0 Then Err.Raise 5, , ""no half""" & vbCrLf
 code = code & "    Half = N / 2" & vbCrLf
 code = code & "End Function" & vbCrLf
 code = code & "Public Function First(P As Pair) As Long" & vbCrLf
 code = code & "    First = P.A" & vbCrLf
 code = code & "    P.A = P.A + 1" & vbCrLf
 code = code & "End Function" & vbCrLf
 With tools.VBProject.VBComponents.Add(1): .Name = "Kit": .CodeModule.AddFromString code: End With
 With tools.VBProject.VBComponents.Add(2): .Name = "Thing": .CodeModule.AddFromString "Public Name As String": .Properties("Instancing") = 2: End With
 tools.SaveAs folder & "Tools.xlam", 55
 tools.Close False
 Set w = Workbooks.Add
 code = ""
 code = code & "Option Explicit" & vbCrLf
 code = code & "Public Function Does(ByVal What As String) As String" & vbCrLf
 code = code & "    Dim N As Long, S As String, T As Thing, U As Tools.Thing, A() As Double, R As Range, V As Variant, P As Tools.Pair" & vbCrLf
 code = code & "    On Error GoTo Failed" & vbCrLf
 code = code & "    Select Case What" & vbCrLf
 code = code & "    Case ""qualified names"": S = Twice(4) & "" "" & Tools.Twice(5) & "" "" & Kit.Twice(6) & "" "" & Tools.Kit.Twice(7)" & vbCrLf
 code = code & "    Case ""arguments by reference"": N = 1: Grow N: S = N & "" "": Grow N, 10, S: Grow N:=N, Text:=S: S = S & "" "" & N" & vbCrLf
 code = code & "    Case ""ParamArray"": S = Join3() & "" "" & Join3(""a"", 2, Empty, 4.5)" & vbCrLf
 code = code & "    Case ""a property"": Called = 40: Twice 1: S = CStr(Called)" & vbCrLf
 code = code & "    Case ""an object of its class"": Set T = Make(""lamp""): Set U = T: U.Name = U.Name & ""s"": S = NameOf(T) & "" "" & TypeName(T)" & vbCrLf
 code = code & "    Case ""an array and a range"": ReDim A(1 To 3): Set R = ThisWorkbook.Worksheets(1).Range(""B2""): Fill A, R, V: S = A(2) & "" "" & R.Address & "" "" & V.Address" & vbCrLf
 code = code & "    Case ""constants"": S = Most & "" "" & Light & "" "" & Shade.Dark" & vbCrLf
 code = code & "    Case ""a type"": P.A = 3: P.B(2) = ""two"": S = P.A & P.B(2)" & vbCrLf
 code = code & "    Case ""a type as an argument"": P.A = 3: N = First(P): S = N & "" "" & P.A" & vbCrLf
 code = code & "    Case ""variables"": Total = 6: Total = Total + 1: Anything = ""any"": Set Holder = New Collection: Holder.Add 9: S = Total & "" "" & Anything & "" "" & Kit.Holder(1)" & vbCrLf
 code = code & "    Case ""an error"": S = CStr(Half(-1))" & vbCrLf
 code = code & "    End Select" & vbCrLf
 code = code & "    Does = S" & vbCrLf
 code = code & "    Exit Function" & vbCrLf
 code = code & "Failed:" & vbCrLf
 code = code & "    Does = ""error "" & Err.Number & "" "" & Err.Source & "" "" & Err.Description" & vbCrLf
 code = code & "End Function" & vbCrLf
 With w.VBProject.VBComponents.Add(1): .Name = "User": .CodeModule.AddFromString code: End With
 Note "the add-in is open before", IsOpen("Tools.xlam")
 w.VBProject.References.AddFromFile folder & "Tools.xlam"
 Note "the add-in is open after AddFromFile", IsOpen("Tools.xlam")
 Reads "new", w.VBProject
 For Each m In Split("qualified names|arguments by reference|ParamArray|a property|an object of its class|an array and a range|constants|a type|a type as an argument|variables|an error", "|")
  Note m, Application.Run("'" & w.Name & "'!User.Does", m)
 Next
 On Error Resume Next
 w.VBProject.References.AddFromFile folder & "Tools.xlam"
 Note "AddFromFile again", Err.Number & " " & Err.Description: Err.Clear
 w.VBProject.References.AddFromFile folder & "Nothing.xlam"
 Note "AddFromFile of no file", Err.Number & " " & Err.Description: Err.Clear
 Workbooks("Tools.xlam").Close False
 Note "closing the add-in in use", Err.Number & " " & Err.Description & " open " & IsOpen("Tools.xlam"): Err.Clear
 w.SaveAs folder & "User.xlsm", 52
 w.Close False
 Workbooks("Tools.xlam").Close False
 Note "closing the add-in afterwards", Err.Number & " " & Err.Description & " open " & IsOpen("Tools.xlam"): Err.Clear
 On Error GoTo 0
 Set w = Workbooks.Open(folder & "User.xlsm")
 Note "the add-in is open after its user opens", IsOpen("Tools.xlam")
 Reads "opened", w.VBProject
 Note "a call after opening", Application.Run("User.xlsm!User.Does", "qualified names")
 Note "the add-in is open after a call", IsOpen("Tools.xlam")
 w.VBProject.References.Remove w.VBProject.References("Tools")
 Note "the add-in is open after Remove", IsOpen("Tools.xlam")
 w.Close False
 On Error Resume Next
 Workbooks("Tools.xlam").Close False
 Kill folder & "Tools.xlam": Kill folder & "User.xlsm"
 Close #8
End Sub
