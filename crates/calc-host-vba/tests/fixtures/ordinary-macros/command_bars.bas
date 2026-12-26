Option Explicit
' The questions that Excel 16.0.20729 answered on 26 December 2026, for command_bars_answers.tsv. Left out since: sizes
' in pixels, Application.Caller in a menu's macro (dc-1r82v), ShortcutMenus, the workbook's path before a macro's name,
' the numbers in the names of menus' own bars, and whether the clipboard lets Paste be on.
Private Function Said() As String
    Said = Err.Number & " " & Replace(Replace(Err.Description, vbCr, " "), vbLf, " ") & "; "
    Err.Clear
End Function

' Takes away what the questions made.
Private Sub Clear()
    Dim n, i As Long, bar As Object
    On Error Resume Next
    For Each n In Array("Cell", "Row", "Worksheet Menu Bar", "Ply")
        Set bar = Application.CommandBars(n)
        For i = bar.Controls.Count To 1 Step -1
            If bar.Controls(i).Tag = "dnaq" Then bar.Controls(i).Delete
        Next
    Next
    Application.CommandBars("dnaq bar").Delete
    Application.CommandBars("dnaq other").Delete
End Sub

Private Function One(ByVal bar As String, Optional ByVal kind As Long = 1) As Object
    Set One = Application.CommandBars(bar).Controls.Add(Type:=kind, Temporary:=True)
    One.Tag = "dnaq"
End Function

' What a new button says of itself before anything is set.
Public Function NewButton() As String
    Dim c As Object, p, r As String
    Set c = Application.CommandBars("Cell").Controls.Add(Temporary:=True)
    On Error Resume Next
    For Each p In Array("Caption", "OnAction", "Tag", "TooltipText", "DescriptionText", "ShortcutText", "Parameter", "HelpFile", _
        "HelpContextId", "FaceId", "Style", "State", "Visible", "Enabled", "BeginGroup", "BuiltIn", "BuiltInFace", "ID", "Type", _
        "Index", "Priority", "IsPriorityDropped", "OLEUsage", "HyperlinkType", "InstanceId", "Left", "Top")
        r = "": r = TypeName(CallByName(c, p, VbGet)) & " " & CallByName(c, p, VbGet)
        NewButton = NewButton & p & "=" & r & IIf(Err.Number <> 0, " error " & Said(), "; ")
        Err.Clear
    Next
    NewButton = NewButton & "TypeName=" & TypeName(c) & "; Parent=" & TypeName(c.Parent) & " " & c.Parent.name & "; Application=" & TypeName(c.Application) & "; count " & Application.CommandBars("Cell").Controls.Count
    c.Tag = "dnaq"
End Function

Public Function NewPopup() As String
    Dim c As Object, d As Object
    Set c = One("Cell", 10)
    On Error Resume Next
    NewPopup = TypeName(c) & "; caption [" & c.Caption & "]; count " & c.Controls.Count & "; bar " & TypeName(c.CommandBar) & " [" & Left$(c.CommandBar.name, 13) & "] type " & c.CommandBar.Type & " position " & c.CommandBar.Position & "; "
    c.Caption = "&Tools of mine": NewPopup = NewPopup & "bar named [" & Left$(c.CommandBar.name, 13) & "]; "
    Set d = c.Controls.Add(1): NewPopup = NewPopup & "parent " & TypeName(d.Parent) & " [" & Left$(d.Parent.name, 13) & "]; ": Err.Clear
    c.OnAction = "Nothing1": NewPopup = NewPopup & "OnAction [" & c.OnAction & "] " & Said()
    c.FaceId = 5: NewPopup = NewPopup & "FaceId " & Said()
    c.State = -1: NewPopup = NewPopup & "State " & Said()
End Function

Public Function NewBar() As String
    Dim b As Object
    On Error Resume Next
    Set b = Application.CommandBars.Add("dnaq bar", 5, False, True): NewBar = "popup " & Said()
    NewBar = NewBar & b.name & " type " & b.Type & " position " & b.Position & " visible " & b.Visible & " enabled " & b.Enabled & " builtin " & b.BuiltIn & " local " & b.NameLocal & " protection " & b.Protection & "; " & Said()
    b.Visible = True: NewBar = NewBar & "visible " & b.Visible & " " & Said()
    Set b = Nothing: Set b = Application.CommandBars.Add("dnaq bar"): NewBar = NewBar & "same name " & (b Is Nothing) & " " & Said()
    Set b = Nothing: Set b = Application.CommandBars.Add("dnaq other", , , True): NewBar = NewBar & "plain type " & b.Type & " position " & b.Position & " visible " & b.Visible & " " & Said()
    b.name = "dnaq bar": NewBar = NewBar & "taken name [" & b.name & "] " & Said()
End Function

Public Function OtherTypes() As String
    Dim i As Long, c As Object
    On Error Resume Next
    For i = 0 To 22
        Set c = Nothing: Set c = Application.CommandBars("Cell").Controls.Add(i, , , , True)
        OtherTypes = OtherTypes & i & ":" & TypeName(c)
        If Not c Is Nothing Then Err.Clear: OtherTypes = OtherTypes & " type " & c.Type: c.Tag = "dnaq"
        OtherTypes = OtherTypes & " " & Said()
    Next
End Function

Public Function Places() As String
    Dim c As Object, n As Long
    On Error Resume Next
    n = Application.CommandBars("Cell").Controls.Count
    Set c = Application.CommandBars("Cell").Controls.Add(1, , , 1, True): c.Tag = "dnaq": Places = "at 1: " & c.Index & " " & Said()
    Set c = Application.CommandBars("Cell").Controls.Add(1, , , 4, True): c.Tag = "dnaq": Places = Places & "at 4: " & c.Index & " " & Said()
    Set c = Application.CommandBars("Cell").Controls.Add(1, , , n + 3, True): c.Tag = "dnaq": Places = Places & "just after: " & (c.Index - n) & " " & Said()
    Set c = Nothing: Set c = Application.CommandBars("Cell").Controls.Add(1, , , n + 50, True): c.Tag = "dnaq": Places = Places & "far after: " & (c.Index - n) & " " & Said()
    Set c = Nothing: Set c = Application.CommandBars("Cell").Controls.Add(1, , , 0, True): c.Tag = "dnaq": Places = Places & "at 0: " & c.Index & " " & Said()
    Set c = Nothing: Set c = Application.CommandBars("Cell").Controls.Add(1, , , -1, True): c.Tag = "dnaq": Places = Places & "at -1: " & c.Index & " " & Said()
    Set c = Nothing: Set c = Application.CommandBars("Cell").Controls.Add(1, , , "Copy", True): c.Tag = "dnaq": Places = Places & "at Copy: " & c.Index & " " & Said()
    Set c = One("Cell"): c.Move , 1: Places = Places & "moved: " & c.Index & " " & Said()
    Set c = c.Copy(, 1): c.Tag = "dnaq": Places = Places & "copied: " & TypeName(c) & " " & c.Index & " " & Said()
End Function

' Does BeginGroup of the control after a deleted one stay, and has the first control one?
Public Function Groups() As String
    Dim a As Object, b As Object
    Set a = One("Cell"): Set b = One("Cell")
    On Error Resume Next
    b.BeginGroup = True: a.Delete: Groups = "after " & b.BeginGroup & "; "
    b.Move , 1: Groups = Groups & "first " & b.BeginGroup & "; "
    b.BeginGroup = True: Groups = Groups & "first set " & b.BeginGroup & " " & Said()
End Function

Public Function States() As String
    Dim c As Object, v
    Set c = One("Cell")
    On Error Resume Next
    For Each v In Array(-1, 0, 2, 1, True, False, 5)
        c.State = v: States = States & v & ": " & c.State & " " & Said()
    Next
    For Each v In Array(0, 1, 2, 3, 7, 11, 14, 15, 16, -1)
        c.Style = v: States = States & "style " & v & ": " & c.Style & " " & Said()
    Next
    For Each v In Array(0, 1, 59, 5000, -1, 40000, 1000000)
        c.FaceId = v: States = States & "face " & v & ": " & c.FaceId & " " & Said()
    Next
End Function

Public Function Texts() As String
    Dim c As Object
    Set c = One("Cell")
    On Error Resume Next
    c.Caption = "&Save && go": Texts = "[" & c.Caption & "] tip [" & c.TooltipText & "] " & Said()
    c.TooltipText = "A tip": Texts = Texts & "[" & c.TooltipText & "] " & Said()
    c.Caption = "Other": Texts = Texts & "tip then [" & c.TooltipText & "] " & Said()
    c.Caption = String(300, "x"): Texts = Texts & "long " & Len(c.Caption) & " " & Said()
    c.Caption = 12: Texts = Texts & "number [" & c.Caption & "] " & Said()
    c.OnAction = "'Do it ""a""'": Texts = Texts & "[" & c.OnAction & "] " & Said()
    c.OnAction = "NoSuchMacro": Texts = Texts & "[" & c.OnAction & "] " & Said()
    c.Parameter = 5: Texts = Texts & "[" & c.Parameter & "] " & TypeName(c.Parameter) & " " & Said()
    c.Tag = 7: Texts = Texts & "[" & c.Tag & "] " & TypeName(c.Tag) & " " & Said()
    c.ShortcutText = "Ctrl+K": Texts = Texts & "[" & c.ShortcutText & "] " & Said()
    c.DescriptionText = "What": Texts = Texts & "[" & c.DescriptionText & "] " & Said()
    c.Tag = "dnaq"
End Function

Public Function FindThem() As String
    Dim p As Object, c As Object, f As Object
    Set p = One("Cell", 10): Set c = p.Controls.Add(1): c.Tag = "dnaq deep"
    On Error Resume Next
    Set f = Application.CommandBars.FindControl(, , "dnaq deep"): FindThem = "all: " & TypeName(f) & " " & Said()
    Set f = Nothing: Set f = Application.CommandBars("Cell").FindControl(, , "dnaq deep"): FindThem = FindThem & "bar: " & TypeName(f) & " " & Said()
    Set f = Nothing: Set f = Application.CommandBars("Cell").FindControl(, , "dnaq deep", , True): FindThem = FindThem & "within: " & TypeName(f) & " " & Said()
    Set f = Nothing: Set f = Application.CommandBars.FindControls(, , "dnaq"): FindThem = FindThem & "many: " & TypeName(f) & " " & f.Count & " " & Said()
    Set f = Nothing: Set f = Application.CommandBars.FindControls(, , "no such"): FindThem = FindThem & "none: " & TypeName(f) & " " & Said()
    Set f = Nothing: Set f = Application.CommandBars.FindControl(, 19): FindThem = FindThem & "19: " & f.Caption & " on " & f.Parent.name & " " & Said()
    Set f = Nothing: Set f = Application.CommandBars("Cell").FindControl(, 19): FindThem = FindThem & "19 of Cell: " & f.Caption & " " & f.Index & " " & Said()
    p.Visible = False
    Set f = Nothing: Set f = Application.CommandBars.FindControl(, , "dnaq deep", True): FindThem = FindThem & "visible only: " & TypeName(f) & " " & Said()
End Function

' Two bars are called Cell: which one does the name give, and do the others hear of a change?
Public Function SameNames() As String
    Dim i As Long, c As Object, n As String
    Set c = One("Cell"): c.Caption = "dnaq mine"
    On Error Resume Next
    For i = 1 To Application.CommandBars.Count
        n = Application.CommandBars(i).name
        If n = "Cell" Or n = "Row" Or n = "Column" Or n = "Ply" Then
            SameNames = SameNames & i & " " & n & " " & Application.CommandBars(i).Controls.Count & " " & (Application.CommandBars(i) Is Application.CommandBars(n)) & " " & Application.CommandBars(i).Index
            Err.Clear: SameNames = SameNames & " [" & Application.CommandBars(i).Controls("dnaq mine").Caption & "] " & Said()
        End If
    Next
End Function

Public Function ByName() As String
    Dim v, c As Object, d As Object
    Set d = One("Cell"): d.Caption = "&Mine..."
    On Error Resume Next
    For Each v In Array("Copy", "&Copy", "copy", "Cop&y", "Cut", "Cu&t", "Paste Special...", "Paste Special", "Mine...", "&Mine...", "mine...", "Mine", "M&ine...")
        Set c = Nothing: Set c = Application.CommandBars("Cell").Controls(v)
        ByName = ByName & "[" & v & "] " & c.Index & " " & c.Caption & " " & Said()
    Next
    For Each v In Array("cell", "CELL", "Cell ", "no such")
        Set c = Nothing: Set c = Application.CommandBars(v): ByName = ByName & "bar [" & v & "] " & c.name & " " & Said()
    Next
End Function

' A control of Excel's own on a menu where it isn't, and on a bar of our own.
Public Function BuiltIns() As String
    Dim c As Object, b As Object, v
    On Error Resume Next
    Set b = Application.CommandBars.Add("dnaq bar", 5, False, True)
    For Each v In Array(3, 19, 21, 22, 370, 855, 1, 0, 999999)
        Set c = Nothing: Set c = b.Controls.Add(1, v, , , True)
        BuiltIns = BuiltIns & v & ": " & TypeName(c)
        If Not c Is Nothing Then BuiltIns = BuiltIns & " [" & c.Caption & "] id " & c.ID & " builtin " & c.BuiltIn & " face " & c.FaceId & " action [" & c.OnAction & "]"
        BuiltIns = BuiltIns & " " & Said()
    Next
    Set c = b.Controls(1): c.Caption = "Renamed": BuiltIns = BuiltIns & "renamed [" & c.Caption & "] builtin " & c.BuiltIn & " " & Said()
    c.OnAction = "Mine": BuiltIns = BuiltIns & "given a macro [" & c.OnAction & "] " & c.BuiltIn & " " & Said()
    c.Reset: BuiltIns = BuiltIns & "reset [" & c.Caption & "] [" & c.OnAction & "] " & Said()
End Function

' A menu, and one of Excel's own entries, off and on again.
Public Function Turned() As String
    Dim b As Object, c As Object
    Set b = Application.CommandBars("Ply")
    On Error Resume Next
    b.Enabled = False: Turned = "off " & b.Enabled & " " & Said(): b.Enabled = True
    b.Visible = False: Turned = Turned & "visible off " & b.Visible & " " & Said()
    b.Visible = True: Turned = Turned & "visible on " & b.Visible & " " & Said()
    Set c = b.Controls(1)
    c.Enabled = False: Turned = Turned & "entry " & c.Caption & " off " & c.Enabled & " " & Said(): c.Enabled = True
    c.Visible = False: Turned = Turned & "hidden " & c.Visible & " count " & b.Controls.Count & " " & Said(): c.Visible = True
    b.Delete: Turned = Turned & "delete " & Said()
End Function

Public Function Errors() As String
    Dim c As Object, b As Object, v
    On Error Resume Next
    Set b = Application.CommandBars("Cell")
    Set c = b.Controls("no such entry"): Errors = "missing caption " & Said()
    Set c = b.Controls(500): Errors = Errors & "missing index " & Said()
    Set c = b.Controls(0): Errors = Errors & "index 0 " & Said()
    Set c = Application.CommandBars(100000): Errors = Errors & "missing bar " & Said()
    Set c = One("Cell"): c.Delete: c.Delete: Errors = Errors & "deleted twice " & Said()
    v = c.Caption: Errors = Errors & "caption of a deleted one " & Said()
    Set c = One("Cell"): c.Execute: Errors = Errors & "execute without a macro " & Said()
    c.OnAction = "Hello5": c.Execute: Errors = Errors & "execute " & ran & " control " & controlWas & " " & Said()
    c.Enabled = False: ran = 0: c.Execute: Errors = Errors & "execute while off " & ran & " " & Said()
    c.Enabled = True: c.Visible = False: ran = 0: c.Execute: Errors = Errors & "execute while hidden " & ran & " " & Said()
    Set v = Application.CommandBars.ActionControl: Errors = Errors & "action control outside " & (v Is Nothing) & " " & Said()
End Function
Private Property Get ran() As Long
    ran = Val(GetSetting5(0))
End Property
Private Property Let ran(ByVal n As Long)
    GetSetting5 0, CStr(n)
End Property
Private Property Get callerWas() As String
    callerWas = GetSetting5(1)
End Property
Private Property Get controlWas() As String
    controlWas = GetSetting5(2)
End Property
' Values that last between two calls through Application.Run.
Private Function GetSetting5(ByVal at As Long, Optional ByVal value As Variant) As String
    Static held(0 To 2) As String
    If Not IsMissing(value) Then held(at) = value
    GetSetting5 = held(at)
End Function
Public Sub Hello5()
    Dim v, i As Long
    ran = ran + 1
    On Error Resume Next
    v = Application.Caller
    If IsArray(v) Then
        For i = LBound(v) To UBound(v): GetSetting5 1, GetSetting5(1) & "|" & v(i): Next
        GetSetting5 1, LBound(v) & ".." & UBound(v) & GetSetting5(1)
    Else
        GetSetting5 1, TypeName(v)
    End If
    GetSetting5 2, TypeName(Application.CommandBars.ActionControl) & " " & Application.CommandBars.ActionControl.Tag
End Sub

Public Function Combo() As String
    Dim c As Object
    On Error Resume Next
    Set c = One("Worksheet Menu Bar", 4): Combo = TypeName(c) & " " & Said()
    c.AddItem "one": c.AddItem "two": c.AddItem "first", 1: Combo = Combo & "count " & c.ListCount & " index " & c.ListIndex & " text [" & c.Text & "] item [" & c.List(1) & "] " & Said()
    c.ListIndex = 2: Combo = Combo & "index " & c.ListIndex & " text [" & c.Text & "] " & Said()
    c.Text = "typed": Combo = Combo & "typed " & c.ListIndex & " [" & c.Text & "] " & Said()
    c.RemoveItem 1: Combo = Combo & "removed " & c.ListCount & " " & Said()
    c.Clear: Combo = Combo & "cleared " & c.ListCount & " [" & c.Text & "] " & Said()
    Combo = Combo & "lines " & c.DropDownLines & " width " & c.DropDownWidth & " head " & c.ListHeaderCount & " style " & c.Style & " " & Said()
    Set c = One("Worksheet Menu Bar", 3): c.AddItem "a": c.Text = "zz": Combo = Combo & "drop-down [" & c.Text & "] " & Said()
    Set c = One("Worksheet Menu Bar", 2): c.Text = "zz": Combo = Combo & "edit " & TypeName(c) & " [" & c.Text & "] " & Said()
End Function

Public Function MenuBar() As String
    Dim c As Object
    On Error Resume Next
    MenuBar = Application.CommandBars.ActiveMenuBar.name & " " & Application.CommandBars("Worksheet Menu Bar").Controls.Count & " "
    Set c = One("Worksheet Menu Bar", 10): c.Caption = "dnaq": MenuBar = MenuBar & "at " & c.Index & " " & Said()
    Set c = Application.CommandBars("Worksheet Menu Bar").Controls("Help"): MenuBar = MenuBar & "Help at " & c.Index & " id " & c.ID & " " & Said()
    Set c = Application.CommandBars("Worksheet Menu Bar").FindControl(, 30007): MenuBar = MenuBar & "Tools " & c.Caption & " holds " & c.Controls.Count & " " & Said()
    MenuBar = MenuBar & "MenuBars " & TypeName(Application.CommandBars("Tools")) & " " & Said()
End Function

' Which names of the shortcut menus exist.
Public Function ByContext() As String
    Dim v, b As Object
    On Error Resume Next
    For Each v In Array("Cell", "Row", "Column", "Ply", "List Range Popup", "PivotTable Context Menu", "Shapes", "Pictures Context Menu", "Button", _
        "Chart", "Plot Area", "Floor and Walls", "Series", "Trendline", "Axis", "Desktop", "Workbook tabs", "Document", "XLM Cell", "Formula Bar", _
        "Nondefault Drag and Drop", "AutoFill", "Query", "Query Layout", "XML Range Popup", "ActiveX Control", "OLE Object", "Excel Control", "Dialog", "Standard", "Formatting", "Toolbar List")
        Set b = Nothing: Set b = Application.CommandBars(v)
        ByContext = ByContext & "[" & v & "] " & b.Index & " " & b.Controls.Count & " " & Said()
    Next
End Function

' Does a control outlive the workbook whose macro made it?
Public Function Kept() As String
    Dim w As Workbook, c As Object
    Set w = Workbooks.Add(xlWBATWorksheet)
    Set c = One("Cell"): c.Caption = "dnaq kept"
    w.Close False
    On Error Resume Next
    Kept = TypeName(Application.CommandBars("Cell").Controls("dnaq kept")) & " " & Said()
End Function
