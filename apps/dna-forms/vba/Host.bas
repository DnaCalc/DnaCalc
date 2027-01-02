Option Explicit
' The forms of DNA Calc's own windows, built by the host from their descriptions. Each procedure acts on
' the form that Begin or Use chose last. Sizes are in points.
Private Type Board
    Form As MSForms.UserForm
    Reducer As MSForms.OxReducer
    Watches As Collection
End Type
Private mBoards() As Board
Private mCount As Long
Private mForm As MSForms.UserForm
Private mReducer As MSForms.OxReducer
Private mWatches As Collection
Private mChanges As String
' The host sets a value: that is no change by the person.
Private mSetting As Boolean

Public Sub Use(ByVal Id As Long)
    Set mForm = mBoards(Id).Form
    Set mReducer = mBoards(Id).Reducer
    Set mWatches = mBoards(Id).Watches
    mChanges = ""
End Sub

Public Sub Forget(ByVal Id As Long)
    ' The form, its controls and what watches them hold each other.
    Dim Watcher As Watch
    If mBoards(Id).Form Is Nothing Then Exit Sub
    For Each Watcher In mBoards(Id).Watches
        Watcher.LetGo
    Next Watcher
    mBoards(Id).Reducer.Dissolve
    mBoards(Id).Form.Dissolve
    Set mBoards(Id).Form = Nothing
    Set mBoards(Id).Reducer = Nothing
    Set mBoards(Id).Watches = Nothing
    Set mForm = Nothing
    Set mReducer = Nothing
    Set mWatches = Nothing
End Sub

Public Sub Note(ByVal Name As String, ByVal What As String, ByVal Value As String)
    If mSetting Then Exit Sub
    ' A line of the list is one change, so a line end in a text travels as a mark.
    Value = Replace(Replace(Value, vbCrLf, vbLf), vbLf, Chr$(1))
    mChanges = mChanges & Name & vbTab & What & vbTab & Value & vbLf
End Sub

Public Sub Begin(ByVal Id As Long, ByVal Title As String, ByVal Width As Double, ByVal Height As Double, ByVal Ground As Long)
    If Id >= mCount Then
        mCount = Id + 8
        ReDim Preserve mBoards(0 To mCount - 1)
    End If
    ' A form built again takes the place of the one before, which goes as one that is closed.
    Forget Id
    Set mForm = New MSForms.UserForm
    Set mWatches = New Collection
    Set mBoards(Id).Form = mForm
    Set mBoards(Id).Watches = mWatches
    Set mReducer = New MSForms.OxReducer
    Set mBoards(Id).Reducer = mReducer
    mChanges = ""
    mSetting = True
    mForm.Name = "Form"
    mForm.Caption = Title
    Resize Width, Height
    mForm.BackColor = Ground
End Sub

' Adds a control. Extra says what is special about it, by kind.
Public Sub Add(ByVal Kind As String, ByVal Name As String, ByVal Caption As String, _
        ByVal Accelerator As String, ByVal Underlined As Long, ByVal Extra As String, _
        ByVal L As Double, ByVal T As Double, ByVal W As Double, ByVal H As Double, _
        ByVal FontName As String, ByVal FontSize As Double, ByVal Bold As Boolean, ByVal CloseText As Boolean)
    Dim Made As MSForms.IOxControl, Watcher As New Watch, Glyph As String
    Dim Label As MSForms.Label, Box As MSForms.TextBox, Check As MSForms.CheckBox, Choice As MSForms.OptionButton
    Dim Button As MSForms.CommandButton, Toggle As MSForms.ToggleButton, List As MSForms.ListBox
    Dim Drop As MSForms.ComboBox, Arrows As MSForms.SpinButton, Strip As MSForms.TabStrip, Group As MSForms.Frame
    Dim Own As Object, Palette As CalcFormsExtra.ColorPalette, Words() As String
    Dim Part As CalcFormsExtra.RibbonGroup, Face As CalcFormsExtra.RibbonButton
    Dim Menu As CalcFormsExtra.MenuList, Pictures As CalcFormsExtra.Gallery, Tree As CalcFormsExtra.TreeList
    Dim Sheets As CalcFormsExtra.SheetTabs, Slide As CalcFormsExtra.Slider, Cells As RefEdit.RefEdit
    Glyph = Kind
    If Kind = "Drop" Then Glyph = "ComboBox"
    If Kind = "ColorPalette" Then
        Set Palette = New CalcFormsExtra.ColorPalette
        mForm.Controls.AddControl Palette, Name
        Set Made = Palette
    ElseIf Kind = "RibbonButton" Then
        Set Face = New CalcFormsExtra.RibbonButton
        mForm.Controls.AddControl Face, Name
        Set Made = Face
    ElseIf Kind = "RibbonGroup" Then
        Set Part = New CalcFormsExtra.RibbonGroup
        mForm.Controls.AddControl Part, Name
        Set Made = Part
    ElseIf Kind = "MenuList" Then
        Set Menu = New CalcFormsExtra.MenuList
        mForm.Controls.AddControl Menu, Name
        Set Made = Menu
    ElseIf Kind = "Gallery" Then
        Set Pictures = New CalcFormsExtra.Gallery
        mForm.Controls.AddControl Pictures, Name
        Set Made = Pictures
    ElseIf Kind = "TreeList" Then
        Set Tree = New CalcFormsExtra.TreeList
        mForm.Controls.AddControl Tree, Name
        Set Made = Tree
    ElseIf Kind = "SheetTabs" Then
        Set Sheets = New CalcFormsExtra.SheetTabs
        mForm.Controls.AddControl Sheets, Name
        Set Made = Sheets
    ElseIf Kind = "Slider" Then
        Set Slide = New CalcFormsExtra.Slider
        mForm.Controls.AddControl Slide, Name
        Set Made = Slide
    ElseIf Kind = "RefEdit" Then
        Set Cells = New RefEdit.RefEdit
        Cells.KeepsWidth = True
        mForm.Controls.AddControl Cells, Name
        Set Made = Cells
    Else
        Set Made = mForm.Controls.Add("Forms." & Glyph & ".1", Name)
    End If
    If Kind = "ListBox" Then
        ' Before all else: a list of whole rows gives up its height at every change of its look.
        Set List = Made
        List.IntegralHeight = False
        ' A row that is cut off can be scrolled to, however high the list is.
        List.LastRowWhole = True
    End If
    If Kind <> "SpinButton" Then
        Set Own = Made
        Own.Font.Name = FontName
        Own.Font.Size = FontSize
        Own.Font.Bold = Bold
    End If
    If Underlined > 0 Then Made.Core.AcceleratorAt = Underlined
    If CloseText Then Made.Core.DialogText = True
    Select Case Kind
        Case "Label"
            Set Label = Made
            Label.WordWrap = (InStr(Extra, "wrap") > 0)
            Label.Caption = Caption
            Label.Accelerator = Accelerator
            ' As in the dialogs of Windows, one that reaches over another covers it.
            Label.BackStyle = IIf(CloseText, 1, 0)
        Case "TextBox"
            Set Box = Made
            Box.MultiLine = (InStr(Extra, "lines") > 0)
            Box.EnterKeyBehavior = (InStr(Extra, "lines") > 0)
            If InStr(Extra, "secret") > 0 Then Box.PasswordChar = "*"
            Box.Locked = (InStr(Extra, "locked") > 0)
            If InStr(Extra, "most=") > 0 Then Box.MaxLength = Val(Mid$(Extra, InStr(Extra, "most=") + 5))
            Box.SelectionMargin = Not CloseText
            Watcher.OnText Box
        Case "RefEdit"
            Cells.Folded = (Extra = "folded")
            Cells.SelectionMargin = Not CloseText
            Watcher.OnReference Cells
        Case "CheckBox"
            Set Check = Made
            Check.WordWrap = Not CloseText
            Check.Caption = Caption
            Check.Accelerator = Accelerator
            Watcher.OnCheck Check
        Case "OptionButton"
            Set Choice = Made
            Choice.WordWrap = Not CloseText
            Choice.Caption = Caption
            Choice.Accelerator = Accelerator
            Choice.GroupName = Extra
            Watcher.OnOption Choice
        Case "CommandButton"
            Set Button = Made
            Button.Caption = Caption
            Button.Accelerator = Accelerator
            Button.Default = (InStr(Extra, "default") > 0)
            Button.Cancel = (InStr(Extra, "cancel") > 0)
            Watcher.OnButton Button
        Case "ToggleButton"
            Set Toggle = Made
            Toggle.Caption = Caption
            Toggle.Accelerator = Accelerator
            Watcher.OnToggle Toggle
        Case "ListBox"
            Set List = Made
            If CloseText Then Made.Core.RowTextInset = 0.75
            If InStr(Extra, "many") > 0 Then List.MultiSelect = fmMultiSelectMulti
            If InStr(Extra, "extended") > 0 Then List.MultiSelect = fmMultiSelectExtended
            If InStr(Extra, "marks") > 0 Then List.ListStyle = 1
            If InStr(Extra, "columns=") > 0 Then
                Dim Widths As String
                Widths = Mid$(Extra, InStr(Extra, "columns=") + 8)
                List.ColumnCount = UBound(Split(Widths, ";")) + 1
                List.ColumnWidths = Widths
            End If
            Watcher.OnList List
        Case "Drop"
            Set Drop = Made
            Drop.Style = 2
            Drop.ListRows = 12
            Watcher.OnDrop Drop
        Case "ComboBox"
            Set Drop = Made
            Drop.ListRows = 12
            Watcher.OnDrop Drop
        Case "SpinButton"
            Set Arrows = Made
            Arrows.TabStop = False
            Watcher.OnArrows Arrows
        Case "TabStrip"
            Set Strip = Made
            Watcher.OnStrip Strip
        Case "ColorPalette"
            Words = Split(Extra, vbTab)
            Palette.Columns = CLng(Words(0))
            Palette.AutomaticCaption = Words(1)
            Palette.AutomaticColor = CLng(Words(2))
            Palette.NoColorCaption = Words(3)
            Palette.MoreCaption = Words(4)
            Palette.DropDown = (Words(5) = "true")
            Watcher.OnPalette Palette
        Case "RibbonButton"
            Face.Large = (InStr(Extra, "large") > 0)
            Face.Arrow = Val(Extra)
            Face.Caption = Caption
            Watcher.OnFace Face
        Case "RibbonGroup"
            Part.Caption = Caption
        Case "Frame"
            Set Group = Made
            Group.Caption = Caption
        Case "MenuList"
            Watcher.OnMenu Menu
        Case "Gallery"
            Words = Split(Extra, ",")
            Pictures.Columns = CLng(Words(0))
            Pictures.ItemWidth = Val(Words(1))
            Pictures.ItemHeight = Val(Words(2))
            Pictures.Captions = CLng(Words(3))
            Watcher.OnGallery Pictures
        Case "TreeList"
            Tree.CheckBoxes = (Extra = "checks")
            Watcher.OnTree Tree
        Case "SheetTabs"
            Watcher.OnSheets Sheets
        Case "Slider"
            Words = Split(Extra, ",")
            Slide.SetRange Val(Words(0)), Val(Words(2))
            Slide.Middle = Val(Words(1))
            Watcher.OnSlider Slide
    End Select
    Place Name, L, T, W, H
    mWatches.Add Watcher
End Sub

Public Sub Place(ByVal Name As String, ByVal L As Double, ByVal T As Double, ByVal W As Double, ByVal H As Double)
    ' By the control's own properties: some kinds keep more than the place, as a list does of its rows.
    Dim X As Object
    Set X = mForm.ControlByName(Name)
    X.Left = L
    X.Top = T
    X.Width = W
    X.Height = H
End Sub

Public Sub Resize(ByVal Width As Double, ByVal Height As Double)
    ' MSForms counts the window's borders and caption bar, which these forms don't have.
    mForm.Width = Width + 12
    mForm.Height = Height + 29.25
End Sub

' The widths of a list's columns, between semicolons.
Public Sub SetColumns(ByVal Name As String, ByVal Widths As String)
    Dim List As MSForms.ListBox
    Set List = mForm.ControlByName(Name)
    List.ColumnWidths = Widths
End Sub

Public Sub SetCaption(ByVal Name As String, ByVal Caption As String)
    Dim X As MSForms.IOxControl, Face As CalcFormsExtra.RibbonButton
    Set X = mForm.ControlByName(Name)
    If TypeOf X Is CalcFormsExtra.RibbonButton Then
        Set Face = X
        Face.Caption = Caption
    Else
        X.Core.DisplayText = Caption
    End If
End Sub

Public Sub SetFace(ByVal Name As String, ByVal Large As Boolean, ByVal Arrow As Long)
    Dim Face As CalcFormsExtra.RibbonButton
    Set Face = mForm.ControlByName(Name)
    Face.Large = Large
    Face.Arrow = Arrow
End Sub

Public Sub SetFolded(ByVal Name As String, ByVal Folded As Boolean)
    Dim Cells As RefEdit.RefEdit
    Set Cells = mForm.ControlByName(Name)
    Cells.Folded = Folded
End Sub

Public Sub SetPicture(ByVal Name As String, ByVal Picture As String)
    mForm.ControlByName(Name).Core.SetPicture Picture
End Sub

Public Sub SetEnabled(ByVal Name As String, ByVal Value As Boolean)
    mForm.ControlByName(Name).Core.Enabled = Value
End Sub

Public Sub SetVisible(ByVal Name As String, ByVal Value As Boolean)
    mForm.ControlByName(Name).Core.Visible = Value
End Sub

' The rows of a list, a drop-down or a tab strip: one to a line, columns between tabs.
Public Sub SetItems(ByVal Name As String, ByVal Items As String)
    Dim X As MSForms.IOxControl, List As MSForms.ListBox, Drop As MSForms.ComboBox, Strip As MSForms.TabStrip
    Dim Rows() As String, Cells() As String, R As Long, C As Long, Palette As CalcFormsExtra.ColorPalette
    Dim Grid() As Variant
    Set X = mForm.ControlByName(Name)
    mSetting = True
    If TypeOf X Is CalcFormsExtra.ColorPalette Then
        Set Palette = X
        Palette.Colors = Items
        mSetting = False
        Exit Sub
    End If
    Rows = Split(Items, vbLf)
    Select Case X.Core.Kind
        Case oxControlListBox
            Set List = X
            List.Clear
            If UBound(Rows) >= 0 Then
                ' All at once: a list measures itself again for every row that AddItem adds.
                ReDim Grid(0 To UBound(Rows), 0 To List.ColumnCount - 1)
                For R = 0 To UBound(Rows)
                    Cells = Split(Rows(R), vbTab)
                    For C = 0 To List.ColumnCount - 1
                        If C <= UBound(Cells) Then Grid(R, C) = Cells(C) Else Grid(R, C) = ""
                    Next C
                Next R
                List.List = Grid
            End If
        Case oxControlComboBox
            Set Drop = X
            Drop.Clear
            If UBound(Rows) >= 0 Then
                ReDim Grid(0 To UBound(Rows), 0 To 0)
                For R = 0 To UBound(Rows)
                    Grid(R, 0) = Rows(R)
                Next R
                Drop.List = Grid
            End If
        Case oxControlTabStrip
            Set Strip = X
            Strip.Tabs.Clear
            For R = 0 To UBound(Rows)
                Strip.Tabs.Add "Tab" & CStr(R), Rows(R)
            Next R
    End Select
    mSetting = False
End Sub

Public Sub SetValue(ByVal Name As String, ByVal Value As String)
    Dim X As MSForms.IOxControl, Box As MSForms.TextBox, Check As MSForms.CheckBox, Choice As MSForms.OptionButton
    Dim Toggle As MSForms.ToggleButton, List As MSForms.ListBox, Drop As MSForms.ComboBox, Strip As MSForms.TabStrip
    Dim R As Long, Wanted As Boolean, Palette As CalcFormsExtra.ColorPalette
    Dim Face As CalcFormsExtra.RibbonButton, Words() As String, Cells As RefEdit.RefEdit
    Set X = mForm.ControlByName(Name)
    mSetting = True
    If TypeOf X Is CalcFormsExtra.ColorPalette Then
        Set Palette = X
        Palette.Value = CLng(Value)
        mSetting = False
        Exit Sub
    End If
    If TypeOf X Is CalcFormsExtra.RibbonButton Then
        Set Face = X
        Words = Split(Value, ",")
        Face.Value = (Words(0) = "1")
        Face.MenuOpen = (Words(1) = "1")
        Face.MarkColor = CLng(Words(2))
        mSetting = False
        Exit Sub
    End If
    Select Case X.Core.Kind
        Case oxControlTextBox
            Set Box = X
            Box.Text = Value
        Case oxControlOtherField
            Set Cells = X
            Cells.Text = Value
        Case oxControlCheckBox
            Set Check = X
            If Len(Value) = 0 Then Check.TripleState = True
            If Len(Value) = 0 Then Check.Value = Null Else Check.Value = (Value = "1")
        Case oxControlOptionButton
            Set Choice = X
            Choice.Value = (Value = "1")
        Case oxControlToggleButton
            Set Toggle = X
            Toggle.Value = (Value = "1")
        Case oxControlListBox
            Set List = X
            If List.MultiSelect = fmMultiSelectSingle Then
                List.ListIndex = CLng(Value)
            Else
                For R = 0 To List.ListCount - 1
                    Wanted = InStr("," & Value & ",", "," & CStr(R) & ",") > 0
                    If List.Selected(R) <> Wanted Then List.Selected(R) = Wanted
                Next R
            End If
        Case oxControlComboBox
            Set Drop = X
            If Drop.Style = 2 Then Drop.ListIndex = CLng(Value) Else Drop.Text = Value
        Case oxControlTabStrip
            Set Strip = X
            Strip.Value = CLng(Value)
    End Select
    mSetting = False
End Sub

' The person's turn of the mouse wheel over a control.
Public Sub Scroll(ByVal Name As String, ByVal Rows As Long)
    Dim X As MSForms.IOxControl, List As MSForms.ListBox, Top As Long
    Set X = mForm.ControlByName(Name)
    If TypeOf X Is CalcFormsExtra.MenuList Then
        Dim Menu As CalcFormsExtra.MenuList
        Set Menu = X
        Menu.ScrollTop = Menu.ScrollTop + Rows * 16.5
        mForm.Render 96, 96
        Exit Sub
    ElseIf TypeOf X Is CalcFormsExtra.Gallery Then
        Dim Pictures As CalcFormsExtra.Gallery
        Set Pictures = X
        Pictures.ScrollTop = Pictures.ScrollTop + Rows * 16.5
        mForm.Render 96, 96
        Exit Sub
    ElseIf TypeOf X Is CalcFormsExtra.TreeList Then
        Dim Tree As CalcFormsExtra.TreeList
        Set Tree = X
        Tree.ScrollTop = Tree.ScrollTop + Rows * Tree.RowHeight
        mForm.Render 96, 96
        Exit Sub
    ElseIf TypeOf X Is CalcFormsExtra.SheetTabs Then
        Dim Sheets As CalcFormsExtra.SheetTabs
        Set Sheets = X
        Sheets.ScrollLeft = Sheets.ScrollLeft + Rows * 15
        mForm.Render 96, 96
        Exit Sub
    End If
    If X.Core.Kind <> oxControlListBox Then Exit Sub
    Set List = X
    Top = List.TopIndex + Rows
    If Top < 0 Then Top = 0
    If Top >= List.ListCount Then Top = List.ListCount - 1
    If Top < 0 Then Exit Sub
    List.TopIndex = Top
    mForm.Render 96, 96
End Sub

Public Sub Show()
    mReducer.Init mForm
    mSetting = False
    mReducer.Dispatch "show", 0, 0, 0, 0
    mForm.Render 96, 96
End Sub

' Gives a control the focus. In a text field Length letters from Start are then chosen, or all for -1.
Public Sub Focus(ByVal Name As String, ByVal Start As Long, ByVal Length As Long)
    Dim X As MSForms.IOxControl, Box As MSForms.TextBox, Drop As MSForms.ComboBox, Cells As RefEdit.RefEdit
    If Length < 0 And mReducer.FocusName = Name Then Exit Sub
    mReducer.EnterControl Name
    If mReducer.FocusName <> Name Then Exit Sub
    Set X = mForm.ControlByName(Name)
    Select Case X.Core.Kind
        Case oxControlTextBox
            Set Box = X
            If Length < 0 And Box.MultiLine Then Start = Len(Box.Text)
            If Length < 0 Then If Box.MultiLine Then Length = 0 Else Length = Len(Box.Text)
            Box.SelStart = Start
            Box.SelLength = Length
        Case oxControlOtherField
            Set Cells = X
            If Length < 0 Then Length = Len(Cells.Text)
            Cells.SelStart = Start
            Cells.SelLength = Length
        Case oxControlComboBox
            Set Drop = X
            If Drop.Style = 2 Then Exit Sub
            If Length < 0 Then Length = Len(Drop.Text)
            Drop.SelStart = Start
            Drop.SelLength = Length
        Case Else
            Exit Sub
    End Select
    mForm.Render 96, 96
End Sub

' No control has the focus until one gets it again.
Public Sub Leave()
    mReducer.CloseFocus True
    mForm.Render 96, 96
End Sub

Public Sub Mouse(ByVal Kind As String, ByVal X As Long, ByVal Y As Long, ByVal Button As Integer, ByVal Shift As Integer)
    mReducer.Dispatch Kind, X, Y, Button, Shift
End Sub

Public Sub Key(ByVal Kind As String, ByVal Code As Integer, ByVal Shift As Integer)
    mReducer.DispatchKey Kind, Code, Shift
End Sub

Public Sub Char(ByVal Text As String)
    mReducer.DispatchChar Text
End Sub

Public Sub Clipboard(ByVal Text As String)
    mReducer.SetClipboardText Text
End Sub

Public Function Copied() As String
    Copied = mReducer.TakeCopied
End Function

Public Function Focused() As String
    Focused = mReducer.FocusName
End Function

' Whether the control with the focus has its list open. Enter and Escape are then the list's.
Public Function ListOpen() As String
    Dim X As Object, List As MSForms.IOxDropDown, Palette As CalcFormsExtra.ColorPalette
    If Len(mReducer.FocusName) = 0 Then Exit Function
    Set X = mForm.Controls(mReducer.FocusName)
    If TypeOf X Is CalcFormsExtra.ColorPalette Then
        Set Palette = X
        If Palette.DropDownOpen Then ListOpen = "1"
        Exit Function
    End If
    If Not TypeOf X Is MSForms.IOxDropDown Then Exit Function
    Set List = X
    If List.DropDownOpen Then ListOpen = "1"
End Function

Public Function TakeChanges() As String
    TakeChanges = mChanges
    mChanges = ""
End Function

Public Sub Render()
    mForm.Render 96, 96
End Sub

' Draws the form if it has changed, and gives the number of its last drawing.
Public Function Drawn() As String
    mForm.Render 96, 96
    Drawn = mForm.LastSceneToken
End Function

' Draw the whole form next time, also when nothing in it has changed.
Public Sub Repaint()
    mForm.Repaint
End Sub

Public Function Described() As String
    Described = mReducer.AccessibilitySnapshot
End Function

Public Sub Look(ByVal Colors As String)
    OxUseLook Colors
End Sub

' The milliseconds after which a press that is held acts again, 0 for never.
Public Function RepeatDelay() As Long
    RepeatDelay = mReducer.RepeatDelay
End Function

' --- Menus ---
' One line for each row: "-" is a line, "h" with a caption is a heading, and "r" is a row with its key,
' caption, shortcut and letters for what it is: d off, c checked, s with a submenu, o whose submenu is open,
' and its picture.
Public Sub SetMenu(ByVal Name As String, ByVal Items As String)
    Dim Menu As CalcFormsExtra.MenuList, Rows() As String, Cells() As String, R As Long, Marked As Long, Top As Single
    Set Menu = mForm.ControlByName(Name)
    mSetting = True
    Marked = Menu.ListIndex
    Top = Menu.ScrollTop
    Menu.Clear
    Rows = Split(Items, vbLf)
    For R = 0 To UBound(Rows)
        Cells = Split(Rows(R), vbTab)
        Select Case Cells(0)
            Case "-"
                Menu.AddLine
            Case "h"
                Menu.AddHeading Cells(1)
            Case "r"
                Menu.AddRow Cells(1), Cells(2), Cells(3), Cells(5)
                If InStr(Cells(4), "d") > 0 Then Menu.RowEnabled(R) = False
                If InStr(Cells(4), "c") > 0 Then Menu.RowChecked(R) = True
                If InStr(Cells(4), "s") > 0 Then Menu.HasSubmenu(R) = True
                If InStr(Cells(4), "o") > 0 Then Menu.SubmenuRow = R
        End Select
    Next R
    If Marked >= 0 And Marked < Menu.RowCount Then Menu.ListIndex = Marked
    Menu.ScrollTop = Top
    mSetting = False
End Sub

Public Sub OpenSubmenu(ByVal Name As String, ByVal Row As Long)
    Dim Menu As CalcFormsExtra.MenuList
    Set Menu = mForm.ControlByName(Name)
    Menu.SubmenuRow = Row
End Sub

Public Sub MarkRow(ByVal Name As String, ByVal Row As Long)
    Dim X As Object
    Set X = mForm.ControlByName(Name)
    mSetting = True
    If TypeOf X Is CalcFormsExtra.SheetTabs Then X.InView = Row Else X.ListIndex = Row
    mSetting = False
End Sub

' What stands in a gallery, as for SetMenu: "p" is a picture, with its key, caption, letters for what it is (c the
' one in use now), its picture and its tip.
Public Sub SetGallery(ByVal Name As String, ByVal Items As String)
    Dim Pictures As CalcFormsExtra.Gallery, Rows() As String, Cells() As String, R As Long, Marked As Long
    Set Pictures = mForm.ControlByName(Name)
    mSetting = True
    Marked = Pictures.ListIndex
    Pictures.Clear
    Rows = Split(Items, vbLf)
    For R = 0 To UBound(Rows)
        Cells = Split(Rows(R), vbTab)
        Select Case Cells(0)
            Case "-"
                Pictures.AddLine
            Case "h"
                Pictures.AddHeading Cells(1)
            Case "r"
                If Len(Cells(4)) > 0 Then Pictures.AddRow Cells(1), Cells(2), Cells(4) Else Pictures.AddRow Cells(1), Cells(2)
            Case "p"
                If Len(Cells(4)) > 0 Then
                    Pictures.AddItem Cells(1), Cells(2), Cells(4), Cells(5)
                Else
                    Pictures.AddItem Cells(1), Cells(2), , Cells(5)
                End If
                If Cells(3) = "c" Then Pictures.Current = R
        End Select
    Next R
    If Marked >= 0 And Marked <= UBound(Rows) Then
        If Left$(Rows(Marked), 1) = "p" Or Left$(Rows(Marked), 1) = "r" Then Pictures.ListIndex = Marked
    End If
    mSetting = False
End Sub

' The rows of a tree, one to a line: level, text, the text at the right, and letters for what it is: d off,
' o with its rows closed, c checked, p some of the rows below checked, m with rows that are still to come. List has
' the rows after them that no closed row hides, one to a line as TreeList.AddList takes them. Row is the marked one.
Public Sub SetTree(ByVal Name As String, ByVal Items As String, ByVal List As String, ByVal Row As Long)
    Dim Tree As CalcFormsExtra.TreeList, Rows() As String, Cells() As String, R As Long, Top As Single
    Set Tree = mForm.ControlByName(Name)
    mSetting = True
    Top = Tree.ScrollTop
    Tree.Clear
    Rows = Split(Items, vbLf)
    For R = 0 To UBound(Rows)
        Cells = Split(Rows(R), vbTab)
        Tree.AddItem Cells(1), CLng(Cells(0)), Cells(2)
        If InStr(Cells(3), "d") > 0 Then Tree.ItemEnabled(R) = False
        If InStr(Cells(3), "c") > 0 Then Tree.Checked(R) = True
        If InStr(Cells(3), "p") > 0 Then Tree.Checked(R) = Null
    Next R
    Tree.AddList List
    If Row >= 0 Then Tree.ListIndex = Row
    For R = 0 To UBound(Rows)
        If InStr(Mid$(Rows(R), InStrRev(Rows(R), vbTab)), "o") > 0 Then Tree.Expanded(R) = False
    Next R
    Tree.ScrollTop = Top
    mSetting = False
End Sub

' The rows of a tree whose check or opening changed, one to a line: the row, and the letters o, c and p as in SetTree.
Public Sub ChangeTree(ByVal Name As String, ByVal Items As String)
    Dim Tree As CalcFormsExtra.TreeList, Rows() As String, Cells() As String, R As Long, Row As Long
    Set Tree = mForm.ControlByName(Name)
    mSetting = True
    Rows = Split(Items, vbLf)
    For R = 0 To UBound(Rows)
        Cells = Split(Rows(R), vbTab)
        Row = CLng(Cells(0))
        If InStr(Cells(1), "p") > 0 Then Tree.Checked(Row) = Null Else Tree.Checked(Row) = (InStr(Cells(1), "c") > 0)
        If Tree.Expanded(Row) = (InStr(Cells(1), "o") > 0) Then Tree.Expanded(Row) = Not Tree.Expanded(Row)
    Next R
    mSetting = False
End Sub

' How high a row of a list is, in hundredths of a point, and the first row in view.
Public Function ListPlace(ByVal Name As String) As String
    Dim X As MSForms.IOxControl, List As MSForms.ListBox
    Set X = mForm.ControlByName(Name)
    Set List = X
    ListPlace = CStr(CLng(List.RowHeight * 100)) & "," & CStr(List.TopIndex)
End Function

' The marked row, how far the rows are scrolled and the size that they want, in hundredths of a point.
Public Function MenuState(ByVal Name As String) As String
    Dim X As Object, Wide As Single
    Set X = mForm.ControlByName(Name)
    If Not TypeOf X Is CalcFormsExtra.TreeList Then Wide = X.BestWidth
    MenuState = CStr(X.ListIndex) & "," & CStr(CLng(X.ScrollTop * 100)) & "," & _
        CStr(CLng(Wide * 100)) & "," & CStr(CLng(X.BestHeight * 100))
End Function

' The tabs of the sheets, one to a line: key, caption, color or -1, letters for what it is (l light text, s in the
' group, r in a picked reference, d off, v without its text), and its marks as text and color in turn. NewButton: 0
' none, 1 off, 2 on. Seek brings the active tab into view.
Public Sub SetSheets(ByVal Name As String, ByVal Items As String, ByVal Active As Long, ByVal NewButton As Long, _
        ByVal Moves As Boolean, ByVal Seek As Boolean)
    Dim Sheets As CalcFormsExtra.SheetTabs, Rows() As String, Cells() As String, R As Long, M As Long
    Set Sheets = mForm.ControlByName(Name)
    mSetting = True
    Sheets.Clear
    If Len(Items) > 0 Then
        Rows = Split(Items, vbLf)
        For R = 0 To UBound(Rows)
            Cells = Split(Rows(R), vbTab)
            Sheets.AddTab Cells(0), Cells(1), CLng(Cells(2))
            If InStr(Cells(3), "l") > 0 Then Sheets.TabLightText(R) = True
            If InStr(Cells(3), "s") > 0 Then Sheets.TabSelected(R) = True
            If InStr(Cells(3), "r") > 0 Then Sheets.TabInSpan(R) = True
            If InStr(Cells(3), "d") > 0 Then Sheets.TabEnabled(R) = False
            If InStr(Cells(3), "v") > 0 Then Sheets.TabVacant(R) = True
            For M = 4 To UBound(Cells) - 1 Step 2
                Sheets.AddMark R, Cells(M), CLng(Cells(M + 1))
            Next M
        Next R
    End If
    Sheets.Active = Active
    Sheets.ShowNew = (NewButton > 0)
    Sheets.NewEnabled = (NewButton = 2)
    Sheets.CanMove = Moves
    If Seek And Active >= 0 Then Sheets.InView = Active
    mSetting = False
End Sub

' How far the tabs are scrolled, then each one's left edge and width, in hundredths of a point. They count once the
' form is drawn.
Public Function SheetPlaces(ByVal Name As String) As String
    Dim Sheets As CalcFormsExtra.SheetTabs, R As Long
    Set Sheets = mForm.ControlByName(Name)
    SheetPlaces = CStr(CLng(Sheets.ScrollLeft * 100))
    For R = 0 To Sheets.TabCount - 1
        SheetPlaces = SheetPlaces & "," & CStr(CLng(Sheets.TabLeft(R) * 100)) & "," & CStr(CLng(Sheets.TabWidth(R) * 100))
    Next R
End Function

Public Sub SetNumber(ByVal Name As String, ByVal Value As Double)
    Dim Slide As CalcFormsExtra.Slider
    Set Slide = mForm.ControlByName(Name)
    mSetting = True
    Slide.Value = Value
    mSetting = False
End Sub
