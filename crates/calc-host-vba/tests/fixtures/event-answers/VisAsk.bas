Attribute VB_Name = "VisAsk"
Option Explicit
Private trail As String
Public Sub Note(ByVal what As String)
    trail = trail & what & ";"
End Sub
Public Function Said() As String
    Said = trail
End Function
Private Sub Poke()
    With ThisWorkbook.Worksheets(1).Range("A1")
        .Value2 = .Value2 + 1
    End With
End Sub
Public Function AskOne(ByVal question As String) As String
    trail = ""
    On Error GoTo Failed
    Select Case question
        Case "ObjectsKept": ObjectsKept
        Case "Pointers": Pointers
        Case "ChartSheets": ChartSheets
        Case "DictionaryKey": DictionaryKey
        Case "OrderBook": OrderBook
        Case "OrderApplication": OrderApplication
        Case "OrderOwnClass": OrderOwnClass
        Case "OrderInstances": OrderInstances
        Case "ClearOne": During "clear one"
        Case "ClearTwo": During "clear two"
        Case "ClearThree": During "clear three"
        Case "SetOne": During "set one"
        Case "SetThree": During "set three"
        Case "WatcherPage": Watcher True, False
        Case "WatcherBell": Watcher False, True
        Case "WatcherBoth": Watcher True, True
        Case "ByRefOrder": ByRefOrder
        Case "NamedIndex": NamedIndex
        Case "begin forms"
        Case Else: Note "no such question"
    End Select
    AskOne = trail
    Exit Function
Failed:
    AskOne = trail & "error " & Err.Number & " " & Err.Description
End Function
Private Sub ObjectsKept()
    Dim w As Worksheet
    Set w = ThisWorkbook.Worksheets(1)
    ThisWorkbook.Activate
    w.Activate
    Note "ActiveSheet " & (ActiveSheet Is w)
    Note "ActiveCell " & (ActiveCell Is ActiveCell)
    Note "Cells " & (w.Cells Is w.Cells)
    Note "PageSetup " & (w.PageSetup Is w.PageSetup)
    Note "WorksheetFunction " & (Application.WorksheetFunction Is Application.WorksheetFunction)
    Note "Names " & (ThisWorkbook.Names Is ThisWorkbook.Names)
    ThisWorkbook.Names.Add "VisName", "=1"
    Note "Name " & (ThisWorkbook.Names("VisName") Is ThisWorkbook.Names("VisName"))
    w.Shapes.AddShape 1, 100, 100, 40, 40
    Note "Shapes " & (w.Shapes Is w.Shapes)
    Note "Shape " & (w.Shapes(1) Is w.Shapes(1))
    w.ChartObjects.Add 200, 100, 100, 80
    Note "ChartObject " & (w.ChartObjects(1) Is w.ChartObjects(1))
    Note "Chart " & (w.ChartObjects(1).Chart Is w.ChartObjects(1).Chart)
    w.Range("H1").Value2 = "Head"
    w.ListObjects.Add 1, w.Range("H1:H3"), , 1
    Note "ListObject " & (w.ListObjects(1) Is w.ListObjects(1))
    Note "Window " & (ActiveWindow Is ActiveWindow)
End Sub
Private Sub Pointers()
    Dim w As Worksheet
    Set w = ThisWorkbook.Worksheets(1)
    Note "sheet " & (ObjPtr(ThisWorkbook.Worksheets(1)) = ObjPtr(w))
    Note "book " & (ObjPtr(Workbooks(ThisWorkbook.Name)) = ObjPtr(Workbooks(ThisWorkbook.Name)))
    Note "app " & (ObjPtr(ThisWorkbook.Application) = ObjPtr(w.Application))
End Sub
Private Sub ChartSheets()
    Dim c As Chart
    Set c = ThisWorkbook.Charts.Add
    Note "Charts " & (ThisWorkbook.Charts(1) Is ThisWorkbook.Charts(1))
    Note "Sheets " & (ThisWorkbook.Sheets(c.Name) Is ThisWorkbook.Charts(1))
    Note "added " & (c Is ThisWorkbook.Charts(1))
    Note "ActiveChart " & (ActiveChart Is c)
    Note "ActiveSheet " & (ActiveSheet Is c)
End Sub
Private Sub DictionaryKey()
    Dim d As Object, r As Range
    Set d = CreateObject("Scripting.Dictionary")
    Set r = ThisWorkbook.Worksheets(1).Range("A1")
    d.Add ThisWorkbook.Worksheets(1), "sheet"
    d.Add r, "range"
    Note "sheet " & d.Exists(ThisWorkbook.Worksheets(1))
    Note "codename " & d.Exists(ThisWorkbook.Sheets(1))
    Note "same variable " & d.Exists(r)
    Note "range again " & d.Exists(ThisWorkbook.Worksheets(1).Range("A1"))
End Sub
Private Sub OrderBook()
    Dim p As New VisPair
    Set p.BookOne = ThisWorkbook: Set p.BookTwo = ThisWorkbook
    Poke
    Note "|"
    Set p.BookOne = ThisWorkbook
    Poke
End Sub
Private Sub OrderApplication()
    Dim p As New VisPair
    Set p.AppOne = Application: Set p.AppTwo = Application
    Poke
    Note "|"
    Set p.AppOne = Application
    Poke
End Sub
Private Sub OrderOwnClass()
    Dim p As New VisPair, s As New VisSource
    Set p.BellOne = s: Set p.BellTwo = s
    s.Ring: Note "|"
    Set p.BellOne = s
    s.Ring
End Sub
Private Sub OrderInstances()
    Dim p As New VisPair, q As New VisPair
    Set p.BookOne = ThisWorkbook: Set q.BookTwo = ThisWorkbook
    Poke
    Note "|"
    Set p.BookOne = ThisWorkbook
    Poke
End Sub
Private Sub During(ByVal act As String)
    ' Three runs first, then Two, which does the act, then One.
    Dim t As New VisThree
    If act <> "set one" Then Set t.One = ThisWorkbook.Worksheets(1)
    Set t.Two = ThisWorkbook.Worksheets(1)
    If act <> "set three" Then Set t.Three = ThisWorkbook.Worksheets(1)
    t.Act = act
    Poke
    Note "|"
    Poke
End Sub
Private Sub Watcher(ByVal page As Boolean, ByVal bell As Boolean)
    Dim w As VisWatcher, s As New VisSource
    Set w = New VisWatcher
    If page Then Set w.Page = ThisWorkbook.Worksheets(1)
    If bell Then Set w.Bell = s
    Set w = Nothing
    Note "let go"
    Poke
    s.Ring
    Note "end"
End Sub
Private Sub ByRefOrder()
    Dim o As Object, typed As VisByRef, n As Long, v As Variant, i As Integer
    Set typed = New VisByRef
    Set o = typed
    n = 0: o.Loose n, n: Note "late variant " & n
    v = 0: o.Loose v, v: Note "late variant, Variant " & v
    i = 0: o.Both i, i: Note "late integer, Integer " & i & " error " & Err.Number
    i = 0: o.BackToFront i, i: Note "late integer reversed, Integer " & i & " error " & Err.Number
    i = 0: typed.Both i, i: Note "early integer, Integer " & i & " error " & Err.Number
    i = 0: typed.BackToFront i, i: Note "early integer reversed, Integer " & i & " error " & Err.Number
End Sub
Private Sub NamedIndex()
    Note "Worksheets " & Worksheets(Index:=1).Name
    Note "Item " & Worksheets.Item(Index:=1).Name
    Note "Cells " & Range("A1:B2").Cells(ColumnIndex:=2, RowIndex:=1).Address
    Note "Range " & Range(Cell2:="B2", Cell1:="A1").Address
End Sub
