 Dim w As Workbook, code As String, q As String, refs As Object
 q = Chr(34)
 Set w = Workbooks.Add
 Set refs = w.VBProject.References
 On Error Resume Next
 refs.AddFromGuid "{2DF8D04C-5BFA-101B-BDE5-00AA0044DE52}", 2, 0
 refs.AddFromGuid "{0002E157-0000-0000-C000-000000000046}", 5, 3
 On Error GoTo 0
 With w.VBProject.VBComponents.Add(2)
  .Name = "Ear"
  code = "Public WithEvents Button As Office.CommandBarButton" & vbLf & "Public WithEvents Box As Office.CommandBarComboBox" & vbLf
  code = code & "Public WithEvents Entry As VBIDE.CommandBarEvents" & vbLf & "Public WithEvents Refs As VBIDE.ReferencesEvents" & vbLf
  code = code & "Public Refuse As Boolean" & vbLf
  code = code & "Private Sub Button_Click(ByVal Ctrl As Office.CommandBarButton, CancelDefault As Boolean)" & vbLf
  code = code & " Heard = Heard & ""button:"" & Ctrl.Caption & "" "" & CancelDefault & "" """ & vbLf & " If Refuse Then CancelDefault = True" & vbLf & "End Sub" & vbLf
  code = code & "Private Sub Box_Change(ByVal Ctrl As Office.CommandBarComboBox)" & vbLf & " Heard = Heard & ""box:"" & Ctrl.Text & "" """ & vbLf & "End Sub" & vbLf
  code = code & "Private Sub Entry_Click(ByVal CommandBarControl As Object, handled As Boolean, CancelDefault As Boolean)" & vbLf
  code = code & " Heard = Heard & ""entry:"" & CommandBarControl.Caption & "" "" & handled & "" "" & CancelDefault & "" """ & vbLf & " handled = True" & vbLf & "End Sub" & vbLf
  code = code & "Private Sub Refs_ItemAdded(ByVal Reference As VBIDE.Reference)" & vbLf & " Heard = Heard & ""added:"" & Reference.Name & "" """ & vbLf & "End Sub" & vbLf
  code = code & "Private Sub Refs_ItemRemoved(ByVal Reference As VBIDE.Reference)" & vbLf & " Heard = Heard & ""removed:"" & Reference.Name & "" """ & vbLf & "End Sub" & vbLf
  .CodeModule.AddFromString code
 End With
 With w.VBProject.VBComponents.Add(1)
  .Name = "Main"
  code = "Public Heard As String" & vbLf & "Public Ran As Long" & vbLf & "Public Sub Pressed()" & vbLf & " Heard = Heard & ""macro """ & vbLf & "End Sub" & vbLf
  code = code & "Public Function Bars(ByVal Other As Object) As String" & vbLf
  code = code & " Dim e As New Ear, f As New Ear, bar As Object, one As Object, two As Object, three As Object" & vbLf
  code = code & " Set bar = Application.CommandBars.Add(""Ears"", 1, False, True)" & vbLf
  code = code & " Set one = bar.Controls.Add(1): one.Caption = ""One""" & vbLf
  code = code & " Set two = bar.Controls.Add(1): two.Caption = ""Two""" & vbLf
  code = code & " Set three = bar.Controls.Add(1): three.Caption = ""Three""" & vbLf
  code = code & " Set e.Button = one" & vbLf & " one.Execute" & vbLf & " Heard = Heard & ""| """ & vbLf
  code = code & " one.Tag = ""T"": three.Tag = ""T"": three.Execute" & vbLf & " Heard = Heard & ""| """ & vbLf
  code = code & " one.OnAction = ""Main.Pressed"": one.Execute" & vbLf & " Heard = Heard & ""| """ & vbLf
  code = code & " e.Refuse = True: one.Execute" & vbLf & " Heard = Heard & ""| """ & vbLf
  code = code & " Application.EnableEvents = False: one.Execute: Application.EnableEvents = True" & vbLf & " Heard = Heard & ""| """ & vbLf
  code = code & " Set f.Entry = Application.VBE.Events.CommandBarEvents(two)" & vbLf & " two.Execute" & vbLf & " Heard = Heard & ""| """ & vbLf
  code = code & " Set e.Button = Nothing: one.Execute" & vbLf & " Heard = Heard & ""| """ & vbLf
  code = code & " Set e.Refs = Application.VBE.Events.ReferencesEvents(Other)" & vbLf
  code = code & " Other.References.AddFromGuid ""{420B2830-E718-11CF-893D-00A0C9054228}"", 1, 0" & vbLf
  code = code & " Other.References.Remove Other.References(""Scripting"")" & vbLf
  code = code & " bar.Delete" & vbLf & " Bars = Heard" & vbLf & "End Function" & vbLf
  .CodeModule.AddFromString code
 End With
 r = Application.Run("'" & w.Name & "'!Main.Bars", Workbooks.Add.VBProject)
