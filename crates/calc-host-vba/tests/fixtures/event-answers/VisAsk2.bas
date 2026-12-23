Attribute VB_Name = "VisAsk2"
Option Explicit
Private trail2 As String
Private Sub Note2(ByVal what As String)
    trail2 = trail2 & what & ";"
End Sub
Public Function AskMore(ByVal question As String) As String
    trail2 = ""
    On Error GoTo Failed
    Select Case question
        Case "DictionaryText": DictionaryText
        Case "MoreObjects": MoreObjects
        Case "CommentObject": CommentObject
        Case "CollectionItems": CollectionItems
    End Select
    AskMore = trail2
    Exit Function
Failed:
    AskMore = trail2 & "error " & Err.Number & " " & Err.Description
End Function
Private Sub DictionaryText()
    Dim d As Object, w As Worksheet, r As Range
    Set w = ThisWorkbook.Worksheets(1)
    w.Range("K1").Value2 = "same"
    w.Range("K2").Value2 = "same"
    Set d = CreateObject("Scripting.Dictionary")
    Set r = w.Range("K1")
    d.Add r, "range"
    Note2 "same variable " & d.Exists(r)
    Note2 "range again " & d.Exists(w.Range("K1"))
    Note2 "other cell with the text " & d.Exists(w.Range("K2"))
    Note2 "the text " & d.Exists("same")
    d.Add "same", "text"
    Note2 "count " & d.Count
End Sub
Private Sub MoreObjects()
    Dim w As Worksheet, t As ListObject, c As Chart
    Set w = ThisWorkbook.Worksheets(1)
    w.Range("M1").Value2 = "Head": w.Range("M2").Value2 = 1: w.Range("M3").Value2 = 2
    Set t = w.ListObjects.Add(1, w.Range("M1:M3"), , 1)
    Note2 "ListObjects " & (w.ListObjects Is w.ListObjects)
    Note2 "ListColumns " & (t.ListColumns Is t.ListColumns)
    Note2 "ListColumn " & (t.ListColumns(1) Is t.ListColumns(1))
    Note2 "ListRow " & (t.ListRows(1) Is t.ListRows(1))
    Note2 "Style " & (ThisWorkbook.Styles("Normal") Is ThisWorkbook.Styles("Normal"))
    Set c = w.ChartObjects.Add(300, 100, 100, 80).Chart
    c.SetSourceData w.Range("M1:M3")
    Note2 "Series " & (c.SeriesCollection(1) Is c.SeriesCollection(1))
    Note2 "Axis " & (c.Axes(1) Is c.Axes(1))
    Note2 "ChartArea " & (c.ChartArea Is c.ChartArea)
    Note2 "ChartObjects " & (w.ChartObjects Is w.ChartObjects)
    Note2 "Shape of a chart " & (w.Shapes(w.Shapes.Count) Is w.Shapes(w.Shapes.Count))
    Note2 "Interior " & (w.Range("M1").Interior Is w.Range("M1").Interior)
End Sub
Private Sub CommentObject()
    Dim w As Worksheet
    Set w = ThisWorkbook.Worksheets(1)
    w.Range("M2").AddComment "note"
    Note2 "Comment " & (w.Range("M2").Comment Is w.Range("M2").Comment)
End Sub
Private Sub CollectionItems()
    Dim c As New Collection, a(1) As Object, w As Object, found As Long
    c.Add ThisWorkbook.Worksheets(1)
    Set a(0) = ThisWorkbook
    Note2 "collection " & (c(1) Is ThisWorkbook.Worksheets(1))
    Note2 "array " & (a(0) Is Workbooks(ThisWorkbook.Name))
    For Each w In ThisWorkbook.Worksheets
        If w Is ThisWorkbook.Worksheets(1) Then found = found + 1
    Next
    Note2 "for each " & found
End Sub
